use crate::audio::{AudioSessionHandle, open_audio_session};
use crate::diagnostics::PrototypeError;
use crate::domain::{DeviceSummary, ProbeReport, SessionState};
use crate::probe::run_startup_probe;
use crate::session::PrototypeSession;
use tracing::{info, warn};

pub trait ProbeGateway {
    fn run_startup_probe(&self) -> Result<(ProbeReport, Vec<DeviceSummary>), PrototypeError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsProbeGateway;

impl ProbeGateway for WindowsProbeGateway {
    fn run_startup_probe(&self) -> Result<(ProbeReport, Vec<DeviceSummary>), PrototypeError> {
        run_startup_probe()
    }
}

pub trait AudioSession {
    fn is_open(&self) -> Result<bool, PrototypeError>;
    fn close(&mut self) -> Result<(), PrototypeError>;
}

impl AudioSession for AudioSessionHandle {
    fn is_open(&self) -> Result<bool, PrototypeError> {
        Ok(self.current_state()? == windows::Media::Audio::AudioPlaybackConnectionState::Opened)
    }

    fn close(&mut self) -> Result<(), PrototypeError> {
        AudioSessionHandle::close(self)
    }
}

pub trait AudioGateway {
    fn open_audio_session(&self, device_id: &str) -> Result<Box<dyn AudioSession>, PrototypeError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsAudioGateway;

impl AudioGateway for WindowsAudioGateway {
    fn open_audio_session(&self, device_id: &str) -> Result<Box<dyn AudioSession>, PrototypeError> {
        Ok(Box::new(open_audio_session(device_id)?))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiverView {
    pub state: SessionState,
    pub status_text: String,
    pub probe_report: Option<ProbeReport>,
    pub devices: Vec<DeviceSummary>,
}

pub struct ReceiverControl {
    probe_report: Option<ProbeReport>,
    devices: Vec<DeviceSummary>,
    session: PrototypeSession,
    active_session: Option<Box<dyn AudioSession>>,
    status_text: String,
}

impl ReceiverControl {
    pub fn new() -> Self {
        Self {
            probe_report: None,
            devices: Vec::new(),
            session: PrototypeSession::new(),
            active_session: None,
            status_text: "Press Refresh Environment to probe support.".to_string(),
        }
    }

    pub fn view(&self) -> ReceiverView {
        ReceiverView {
            state: self.session.state(),
            status_text: self.status_text.clone(),
            probe_report: self.probe_report.clone(),
            devices: self.devices.clone(),
        }
    }

    fn converge_after_probe_failure(&mut self) {
        self.probe_report = None;
        self.devices.clear();
        self.session = PrototypeSession::new();
        self.active_session = None;
    }

    fn close_active_session(&mut self) -> Result<bool, PrototypeError> {
        let Some(handle) = self.active_session.as_mut() else {
            return Ok(false);
        };

        handle.close()?;
        self.active_session = None;
        Ok(true)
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
                self.session.sync_from_probe(&report, devices.clone());
                self.probe_report = Some(report);
                self.devices = devices;
            }
            Err(err) => {
                warn!(error = %err, "environment refresh failed");
                self.converge_after_probe_failure();
                self.status_text = format!("Probe failed: {err}");
            }
        }
    }

    pub fn connect_device<A: AudioGateway>(&mut self, device_id: &str, audio_gateway: &A) {
        if !self.session.begin_connect(device_id) {
            warn!(
                device_id,
                "connect skipped because session was not ready or device was not paired"
            );
            self.status_text = format!("Connect skipped for {device_id}: session not ready.");
            return;
        }

        let device_name = self
            .devices
            .iter()
            .find(|device| device.id == device_id)
            .map(|device| device.name.clone())
            .unwrap_or_else(|| device_id.to_string());

        match audio_gateway.open_audio_session(device_id) {
            Ok(handle) => {
                info!(device_id, device_name, "audio session opened");
                self.active_session = Some(handle);
                self.session.mark_streaming();
                self.status_text = format!("Streaming from {device_name}.");
            }
            Err(err) => {
                warn!(device_id, error = %err, "audio session open failed");
                self.active_session = None;
                self.session.mark_recoverable_error();
                self.status_text = format!("Connection failed: {err}");
            }
        }
    }

    pub fn disconnect_active_session(&mut self) {
        let Some(handle) = self.active_session.as_mut() else {
            warn!("disconnect skipped because no active audio session was present");
            self.status_text = "Disconnect skipped: no active audio session.".to_string();
            return;
        };

        self.status_text = match handle.close() {
            Ok(()) => {
                info!("audio session disconnected");
                self.active_session = None;
                self.session.mark_disconnected();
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

    pub fn poll_active_session(&mut self) {
        let Some(handle) = self.active_session.as_ref() else {
            return;
        };

        match handle.is_open() {
            Ok(true) => {}
            Ok(false) => {
                info!("audio session ended");
                self.active_session = None;
                self.session.mark_disconnected();
                self.status_text =
                    "Audio session ended. Returned to retry-ready state.".to_string();
            }
            Err(err) => {
                warn!(error = %err, "audio session state check failed");
                self.active_session = None;
                self.session.mark_recoverable_error();
                self.status_text = format!(
                    "Audio session state check failed: {err}. Returned to retry-ready state."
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
