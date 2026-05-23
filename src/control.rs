use std::time::{Duration, Instant};

use crate::audio::{
    AudioOpenOutcome, AudioPlaybackVerificationStatus, AudioSessionHandle, open_audio_session,
};
use crate::diagnostics::{PrototypeError, diagnostic_for_issue};
use crate::domain::{
    CompatibilityIssue, ConnectionAttempt, DeviceSummary, DiagnosticEntry, ProbeReport,
    RetryDecision, RetryPolicy, SessionState,
};
use crate::probe::{discover_startup_candidates, finalize_probe_report, run_compatibility_probe, run_startup_probe};
use crate::recent::RecentDevice;
use crate::session::PrototypeSession;
use tracing::{info, warn};

pub trait ProbeGateway {
    fn run_compatibility_probe(&self) -> Result<ProbeReport, PrototypeError>;
    fn discover_candidate_devices(&self) -> Result<Vec<DeviceSummary>, PrototypeError>;
    fn run_startup_probe(&self) -> Result<(ProbeReport, Vec<DeviceSummary>), PrototypeError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsProbeGateway;

impl ProbeGateway for WindowsProbeGateway {
    fn run_compatibility_probe(&self) -> Result<ProbeReport, PrototypeError> {
        run_compatibility_probe()
    }

    fn discover_candidate_devices(&self) -> Result<Vec<DeviceSummary>, PrototypeError> {
        discover_startup_candidates()
    }

    fn run_startup_probe(&self) -> Result<(ProbeReport, Vec<DeviceSummary>), PrototypeError> {
        run_startup_probe()
    }
}

pub trait AudioSession {
    fn playback_status(&self) -> Result<AudioPlaybackStatus, PrototypeError>;
    fn is_open(&self) -> Result<bool, PrototypeError>;
    fn close(&mut self) -> Result<(), PrototypeError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioPlaybackStatus {
    StreamingReady,
    PendingVerification,
    Closed,
}

pub enum AudioOpenResult {
    Ready(Box<dyn AudioSession>),
    PendingVerification(Box<dyn AudioSession>),
}

impl AudioSession for AudioSessionHandle {
    fn playback_status(&self) -> Result<AudioPlaybackStatus, PrototypeError> {
        let status = self.playback_verification_status()?;
        Ok(match status {
            AudioPlaybackVerificationStatus::StreamingReady => AudioPlaybackStatus::StreamingReady,
            AudioPlaybackVerificationStatus::PendingVerification => {
                AudioPlaybackStatus::PendingVerification
            }
            AudioPlaybackVerificationStatus::Closed => AudioPlaybackStatus::Closed,
        })
    }

    fn is_open(&self) -> Result<bool, PrototypeError> {
        Ok(self.current_state()? == windows::Media::Audio::AudioPlaybackConnectionState::Opened)
    }

    fn close(&mut self) -> Result<(), PrototypeError> {
        AudioSessionHandle::close(self)
    }
}

pub trait AudioGateway {
    fn open_audio_session(&self, device_id: &str) -> Result<AudioOpenResult, PrototypeError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsAudioGateway;

impl AudioGateway for WindowsAudioGateway {
    fn open_audio_session(&self, device_id: &str) -> Result<AudioOpenResult, PrototypeError> {
        let outcome = open_audio_session(device_id)?;
        Ok(match outcome {
            AudioOpenOutcome::Ready(handle) => AudioOpenResult::Ready(Box::new(handle)),
            AudioOpenOutcome::PendingVerification(handle) => {
                AudioOpenResult::PendingVerification(Box::new(handle))
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiverView {
    pub state: SessionState,
    pub status_text: String,
    pub retry_attempts: u8,
    pub probe_report: Option<ProbeReport>,
    pub diagnostics: Vec<DiagnosticEntry>,
    pub devices: Vec<DeviceSummary>,
    pub recent_device_name: Option<String>,
    pub recommended_device_id: Option<String>,
    pub connection_actions_enabled: bool,
    pub awaiting_playback_confirmation: bool,
}

enum ActiveSession {
    Pending {
        handle: Box<dyn AudioSession>,
        started_at: Instant,
    },
    Streaming {
        handle: Box<dyn AudioSession>,
    },
}

pub struct ReceiverControl {
    probe_report: Option<ProbeReport>,
    diagnostics: Vec<DiagnosticEntry>,
    devices: Vec<DeviceSummary>,
    recent_device: Option<RecentDevice>,
    session: PrototypeSession,
    active_session: Option<ActiveSession>,
    retry_policy: RetryPolicy,
    consecutive_failures: u8,
    retry_attempts_display: u8,
    last_failed_issue: Option<CompatibilityIssue>,
    last_attempt_device_id: Option<String>,
    status_text: String,
}

const PENDING_VERIFICATION_TIMEOUT: Duration = Duration::from_secs(5);

impl ReceiverControl {
    pub fn new() -> Self {
        Self {
            probe_report: None,
            diagnostics: Vec::new(),
            devices: Vec::new(),
            recent_device: None,
            session: PrototypeSession::new(),
            active_session: None,
            retry_policy: RetryPolicy::default(),
            consecutive_failures: 0,
            retry_attempts_display: 0,
            last_failed_issue: None,
            last_attempt_device_id: None,
            status_text: "Press Refresh Environment to probe support.".to_string(),
        }
    }

    pub fn view(&self) -> ReceiverView {
        let recommended_device_id = self.recent_device.as_ref().and_then(|recent| {
            self.devices
                .iter()
                .find(|device| device.id == recent.id && device.is_paired)
                .map(|device| device.id.clone())
        });

        ReceiverView {
            state: self.session.state(),
            status_text: self.status_text.clone(),
            retry_attempts: self.retry_attempts_display,
            probe_report: self.probe_report.clone(),
            diagnostics: self.diagnostics.clone(),
            devices: self.devices.clone(),
            recent_device_name: self
                .recent_device
                .as_ref()
                .map(|device| device.name.clone()),
            recommended_device_id,
            connection_actions_enabled: true,
            awaiting_playback_confirmation: matches!(
                self.active_session,
                Some(ActiveSession::Pending { .. })
            ),
        }
    }

    pub fn remember_recent_device(&mut self, recent_device: RecentDevice) {
        self.recent_device = Some(recent_device);
    }

    fn converge_after_probe_failure(&mut self) {
        self.probe_report = None;
        self.diagnostics.clear();
        self.devices.clear();
        self.session = PrototypeSession::new();
        self.active_session = None;
        self.consecutive_failures = 0;
        self.retry_attempts_display = 0;
        self.last_failed_issue = None;
    }

    fn close_active_session(&mut self) -> Result<bool, PrototypeError> {
        let Some(active_session) = self.active_session.as_mut() else {
            return Ok(false);
        };

        match active_session {
            ActiveSession::Pending { handle, .. } | ActiveSession::Streaming { handle } => {
                handle.close()?;
            }
        }
        self.active_session = None;
        Ok(true)
    }

    fn issue_from_error(err: &PrototypeError) -> Option<CompatibilityIssue> {
        match err {
            PrototypeError::Compatibility(issue) => Some(*issue),
            PrototypeError::WinRt(_) | PrototypeError::Io(_) => {
                Some(CompatibilityIssue::ConnectionFailed)
            }
        }
    }

    fn device_name_for(&self, device_id: &str) -> String {
        self.devices
            .iter()
            .find(|device| device.id == device_id)
            .map(|device| device.name.clone())
            .unwrap_or_else(|| device_id.to_string())
    }

    fn open_device_with_status<A: AudioGateway>(
        &mut self,
        device_id: &str,
        audio_gateway: &A,
        success_status: String,
        success_retry_attempts_display: u8,
    ) {
        if !self.session.begin_connect(device_id) {
            warn!(
                device_id,
                "connect skipped because session was not ready or device was not paired"
            );
            self.status_text = format!("Connect skipped for {device_id}: session not ready.");
            return;
        }

        let device_name = self.device_name_for(device_id);
        self.last_attempt_device_id = Some(device_id.to_string());

        match audio_gateway.open_audio_session(device_id) {
            Ok(AudioOpenResult::Ready(handle)) => {
                info!(device_id, device_name, "audio session opened");
                self.active_session = Some(ActiveSession::Streaming { handle });
                self.session.mark_streaming();
                self.consecutive_failures = 0;
                self.retry_attempts_display = success_retry_attempts_display;
                self.last_failed_issue = None;
                self.diagnostics.clear();
                self.recent_device = Some(RecentDevice {
                    id: device_id.to_string(),
                    name: device_name,
                });
                self.status_text = success_status;
            }
            Ok(AudioOpenResult::PendingVerification(handle)) => {
                info!(
                    device_id,
                    device_name, "audio session opened with pending playback verification"
                );
                self.active_session = Some(ActiveSession::Pending {
                    handle,
                    started_at: Instant::now(),
                });
                self.consecutive_failures = 0;
                self.retry_attempts_display = success_retry_attempts_display;
                self.last_failed_issue = None;
                self.diagnostics.clear();
                self.recent_device = Some(RecentDevice {
                    id: device_id.to_string(),
                    name: device_name,
                });
                self.status_text =
                    "Audio session opened. Waiting for playback verification.".to_string();
            }
            Err(err) => {
                warn!(device_id, error = %err, "audio session open failed");
                self.active_session = None;
                self.session.mark_recoverable_error();
                self.consecutive_failures = self.consecutive_failures.saturating_add(1);
                self.retry_attempts_display = self.consecutive_failures;
                self.last_failed_issue = Self::issue_from_error(&err);
                if let Some(issue) = self.last_failed_issue {
                    self.diagnostics = vec![diagnostic_for_issue(issue)];
                }
                self.status_text = format!("Connection failed: {err}");
            }
        }
    }

    pub fn refresh_environment<P: ProbeGateway>(&mut self, probe_gateway: &P) {
        info!("refreshing environment");
        match self.close_active_session() {
            Ok(true) => {
                info!("closed active audio session before refreshing environment");
            }
            Ok(false) => {}
            Err(err) => {
                warn!(error = %err, "refresh skipped because active audio session could not be closed");
                self.status_text = format!(
                    "Refresh skipped: failed to close active audio session: {err}. Audio session may still be active."
                );
                return;
            }
        }

        match probe_gateway.run_startup_probe() {
            Ok((report, devices)) => {
                info!(
                    state = report.state.label(),
                    candidate_count = devices.len(),
                    issue_count = report.issues.len(),
                    "environment refresh complete"
                );
                self.status_text =
                    format!("Probe complete: {} candidate device(s).", devices.len());
                self.consecutive_failures = 0;
                self.retry_attempts_display = 0;
                self.last_failed_issue = None;
                self.session.sync_from_probe(&report, devices.clone());
                self.probe_report = Some(report);
                self.diagnostics = self
                    .probe_report
                    .as_ref()
                    .map(|probe_report| {
                        probe_report
                            .issues
                            .iter()
                            .copied()
                            .map(diagnostic_for_issue)
                            .collect()
                    })
                    .unwrap_or_default();
                self.devices = devices;
                if let Some(recent) = &self.recent_device {
                    if self
                        .devices
                        .iter()
                        .any(|device| device.id == recent.id && device.is_paired)
                    {
                        self.status_text = format!(
                            "{} Recent device {} is ready.",
                            self.status_text, recent.name
                        );
                    }
                }
            }
            Err(err) => {
                warn!(error = %err, "environment refresh failed");
                self.converge_after_probe_failure();
                self.status_text = format!("Probe failed: {err}");
                if let Some(issue) = Self::issue_from_error(&err) {
                    self.diagnostics = vec![diagnostic_for_issue(issue)];
                }
            }
        }
    }

    pub fn refresh_compatibility_environment<P: ProbeGateway>(&mut self, probe_gateway: &P) {
        info!("refreshing compatibility environment");
        match probe_gateway.run_compatibility_probe() {
            Ok(report) => {
                info!(
                    state = report.state.label(),
                    issue_count = report.issues.len(),
                    "compatibility environment refresh complete"
                );
                self.consecutive_failures = 0;
                self.retry_attempts_display = 0;
                self.last_failed_issue = None;
                self.session.sync_from_compatibility_probe(&report);
                self.probe_report = Some(report.clone());
                self.diagnostics = report
                    .issues
                    .iter()
                    .copied()
                    .map(diagnostic_for_issue)
                    .collect();
                self.devices.clear();
                self.status_text = match report.state {
                    SessionState::Ready => {
                        "Compatibility probe complete. Refresh to scan paired phones."
                            .to_string()
                    }
                    _ => "Compatibility probe complete.".to_string(),
                };
            }
            Err(err) => {
                warn!(error = %err, "compatibility environment refresh failed");
                self.converge_after_probe_failure();
                self.status_text = format!("Probe failed: {err}");
                if let Some(issue) = Self::issue_from_error(&err) {
                    self.diagnostics = vec![diagnostic_for_issue(issue)];
                }
            }
        }
    }

    pub fn discover_environment_devices<P: ProbeGateway>(&mut self, probe_gateway: &P) {
        let Some(existing_report) = self.probe_report.clone() else {
            self.status_text = "Device scan skipped: run compatibility probe first.".to_string();
            return;
        };
        if existing_report.state != SessionState::Ready {
            self.status_text = "Device scan skipped: environment is not ready.".to_string();
            return;
        }

        info!("discovering environment devices");
        match probe_gateway.discover_candidate_devices() {
            Ok(devices) => {
                let report = finalize_probe_report(existing_report, &devices);
                self.consecutive_failures = 0;
                self.retry_attempts_display = 0;
                self.last_failed_issue = None;
                self.session.sync_from_probe(&report, devices.clone());
                self.probe_report = Some(report.clone());
                self.diagnostics = report
                    .issues
                    .iter()
                    .copied()
                    .map(diagnostic_for_issue)
                    .collect();
                self.devices = devices;
                self.status_text =
                    format!("Probe complete: {} candidate device(s).", self.devices.len());
                if let Some(recent) = &self.recent_device {
                    if self
                        .devices
                        .iter()
                        .any(|device| device.id == recent.id && device.is_paired)
                    {
                        self.status_text = format!(
                            "{} Recent device {} is ready.",
                            self.status_text, recent.name
                        );
                    }
                }
            }
            Err(err) => {
                warn!(error = %err, "environment device discovery failed");
                self.devices.clear();
                self.session.sync_from_compatibility_probe(
                    self.probe_report
                        .as_ref()
                        .expect("compatibility probe report should exist"),
                );
                self.status_text = format!("Device scan failed: {err}");
                if let Some(issue) = Self::issue_from_error(&err) {
                    self.diagnostics = vec![diagnostic_for_issue(issue)];
                }
            }
        }
    }

    pub fn connect_device<A: AudioGateway>(&mut self, device_id: &str, audio_gateway: &A) {
        let device_name = self.device_name_for(device_id);
        self.open_device_with_status(
            device_id,
            audio_gateway,
            format!("Streaming from {device_name}."),
            0,
        );
    }

    pub fn retry_last_device<A: AudioGateway>(&mut self, audio_gateway: &A) {
        let Some(device_id) = self
            .recent_device
            .as_ref()
            .map(|recent| recent.id.clone())
            .or_else(|| self.last_attempt_device_id.clone())
        else {
            self.status_text = "Retry skipped: no previous device is available.".to_string();
            return;
        };

        match self.retry_policy.decide(ConnectionAttempt {
            consecutive_failures: self.consecutive_failures,
            last_issue: self.last_failed_issue,
        }) {
            RetryDecision::RetryNow => {
                let next_attempt = self.consecutive_failures.saturating_add(1);
                let device_name = self.device_name_for(&device_id);
                self.open_device_with_status(
                    &device_id,
                    audio_gateway,
                    format!("Retry {next_attempt} succeeded. Streaming from {device_name}."),
                    next_attempt,
                );
            }
            RetryDecision::AskUserRecovery(action) | RetryDecision::Blocked(action) => {
                self.status_text = format!(
                    "Retry paused after {} failed attempt(s). {}.",
                    self.consecutive_failures,
                    action.label()
                );
            }
        }
    }

    pub fn disconnect_active_session(&mut self) {
        let Some(active_session) = self.active_session.as_mut() else {
            warn!("disconnect skipped because no active audio session was present");
            self.status_text = "Disconnect skipped: no active audio session.".to_string();
            return;
        };

        let close_result = match active_session {
            ActiveSession::Pending { handle, .. } | ActiveSession::Streaming { handle } => {
                handle.close()
            }
        };

        self.status_text = match close_result {
            Ok(()) => {
                info!("audio session disconnected");
                self.active_session = None;
                self.session.mark_disconnected();
                self.last_failed_issue = Some(CompatibilityIssue::ConnectionFailed);
                self.diagnostics = vec![diagnostic_for_issue(CompatibilityIssue::ConnectionFailed)];
                "Audio session disconnected. Returned to retry-ready state.".to_string()
            }
            Err(err) => {
                warn!(error = %err, "audio session close failed during disconnect");
                format!(
                    "Failed to disconnect audio session: {err}. Audio session may still be active."
                )
            }
        };
    }

    fn promote_pending_to_streaming(&mut self, handle: Box<dyn AudioSession>) {
        let device_name = self
            .recent_device
            .as_ref()
            .map(|device| device.name.clone())
            .unwrap_or_else(|| "selected device".to_string());
        self.active_session = Some(ActiveSession::Streaming { handle });
        self.session.mark_streaming();
        self.status_text = format!("Streaming from {device_name}.");
    }

    fn clear_active_with_retry_ready(
        &mut self,
        status_text: String,
        recoverable: bool,
        count_as_failure: bool,
    ) {
        self.active_session = None;
        if recoverable {
            self.session.mark_recoverable_error();
        } else {
            self.session.mark_disconnected();
        }
        if count_as_failure {
            self.consecutive_failures = self.consecutive_failures.saturating_add(1);
            self.retry_attempts_display = self.consecutive_failures;
        }
        self.last_failed_issue = Some(CompatibilityIssue::ConnectionFailed);
        self.diagnostics = vec![diagnostic_for_issue(CompatibilityIssue::ConnectionFailed)];
        self.status_text = status_text;
    }

    pub fn poll_active_session(&mut self) {
        let Some(active_session) = self.active_session.take() else {
            return;
        };

        match active_session {
            ActiveSession::Streaming { mut handle } => match handle.playback_status() {
                Ok(AudioPlaybackStatus::StreamingReady)
                | Ok(AudioPlaybackStatus::PendingVerification) => {
                    self.active_session = Some(ActiveSession::Streaming { handle });
                }
                Ok(AudioPlaybackStatus::Closed) => {
                    info!("audio session ended");
                    let _ = handle.close();
                    self.clear_active_with_retry_ready(
                        "Audio session ended. Returned to retry-ready state.".to_string(),
                        false,
                        false,
                    );
                }
                Err(err) => {
                    warn!(error = %err, "audio session state check failed");
                    let _ = handle.close();
                    self.last_failed_issue = Self::issue_from_error(&err);
                    self.clear_active_with_retry_ready(
                        format!(
                            "Audio session state check failed: {err}. Returned to retry-ready state."
                        ),
                        true,
                        false,
                    );
                }
            },
            ActiveSession::Pending {
                mut handle,
                started_at,
            } => match handle.playback_status() {
                Ok(AudioPlaybackStatus::StreamingReady) => {
                    info!("audio session playback verification succeeded");
                    self.promote_pending_to_streaming(handle);
                }
                Ok(AudioPlaybackStatus::PendingVerification)
                    if started_at.elapsed() <= PENDING_VERIFICATION_TIMEOUT =>
                {
                    self.active_session = Some(ActiveSession::Pending { handle, started_at });
                }
                Ok(AudioPlaybackStatus::PendingVerification) => {
                    info!("pending playback verification timed out");
                    let _ = handle.close();
                    self.clear_active_with_retry_ready(
                        "Audio session verification timed out. Returned to retry-ready state."
                            .to_string(),
                        true,
                        true,
                    );
                }
                Ok(AudioPlaybackStatus::Closed) => {
                    info!("pending audio session ended before verification");
                    let _ = handle.close();
                    self.clear_active_with_retry_ready(
                        "Audio session ended before verification. Returned to retry-ready state."
                            .to_string(),
                        true,
                        true,
                    );
                }
                Err(err) => {
                    warn!(error = %err, "pending audio session verification failed");
                    let _ = handle.close();
                    self.last_failed_issue = Self::issue_from_error(&err);
                    self.clear_active_with_retry_ready(
                        format!(
                            "Audio session verification failed: {err}. Returned to retry-ready state."
                        ),
                        true,
                        true,
                    );
                }
            },
        }
    }

    pub fn confirm_pending_playback(&mut self) {
        let Some(active_session) = self.active_session.take() else {
            self.status_text = "Confirm skipped: no pending audio session.".to_string();
            return;
        };

        let ActiveSession::Pending {
            mut handle,
            started_at: _started_at,
        } = active_session
        else {
            self.active_session = Some(active_session);
            self.status_text = "Confirm skipped: no pending audio session.".to_string();
            return;
        };

        match handle.is_open() {
            Ok(true) => {
                self.promote_pending_to_streaming(handle);
            }
            Ok(false) => {
                let _ = handle.close();
                self.clear_active_with_retry_ready(
                    "Pending audio session is already closed. Returned to retry-ready state."
                        .to_string(),
                    true,
                    true,
                );
            }
            Err(err) => {
                warn!(error = %err, "pending audio session open-state check failed");
                let _ = handle.close();
                self.last_failed_issue = Self::issue_from_error(&err);
                self.clear_active_with_retry_ready(
                    format!("Playback confirmation failed: {err}. Returned to retry-ready state."),
                    true,
                    true,
                );
            }
        }
    }
}

impl Default for ReceiverControl {
    fn default() -> Self {
        Self::new()
    }
}
