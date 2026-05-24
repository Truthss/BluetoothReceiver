#![allow(dead_code)]

#[path = "../src/audio.rs"]
mod audio;
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/control.rs"]
mod control;
#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[path = "../src/domain.rs"]
mod domain;
#[path = "../src/probe.rs"]
mod probe;
#[path = "../src/recent.rs"]
mod recent;
#[path = "../src/session.rs"]
mod session;

use std::cell::RefCell;

use control::{
    AudioGateway, AudioOpenResult, AudioPlaybackStatus, AudioSession, ProbeGateway, ReceiverControl,
};
use diagnostics::PrototypeError;
use domain::{CompatibilityIssue, DeviceSummary, ProbeReport, SessionState};
use recent::RecentDevice;

#[derive(Debug, Clone)]
struct FakeProbeGateway {
    report: Option<ProbeReport>,
    devices: Vec<DeviceSummary>,
    compatibility_error: Option<CompatibilityIssue>,
}

impl ProbeGateway for FakeProbeGateway {
    fn run_compatibility_probe(&self) -> Result<ProbeReport, PrototypeError> {
        if let Some(issue) = self.compatibility_error {
            Err(PrototypeError::Compatibility(issue))
        } else {
            Ok(self
                .report
                .clone()
                .expect("fake probe needs report when no error is set"))
        }
    }

    fn discover_candidate_devices(&self) -> Result<Vec<DeviceSummary>, PrototypeError> {
        Ok(self.devices.clone())
    }

    fn run_startup_probe(&self) -> Result<(ProbeReport, Vec<DeviceSummary>), PrototypeError> {
        if let Some(issue) = self.compatibility_error {
            Err(PrototypeError::Compatibility(issue))
        } else {
            Ok((
                self.report
                    .clone()
                    .expect("fake probe needs report when no error is set"),
                self.devices.clone(),
            ))
        }
    }
}

fn successful_probe(report: ProbeReport, devices: Vec<DeviceSummary>) -> FakeProbeGateway {
    FakeProbeGateway {
        report: Some(report),
        devices,
        compatibility_error: None,
    }
}

fn failing_probe(issue: CompatibilityIssue) -> FakeProbeGateway {
    FakeProbeGateway {
        report: None,
        devices: Vec::new(),
        compatibility_error: Some(issue),
    }
}

fn paired_pixel() -> DeviceSummary {
    DeviceSummary {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
        is_paired: true,
    }
}

fn ready_report(candidate_count: usize) -> ProbeReport {
    ProbeReport {
        state: SessionState::Ready,
        issues: Vec::new(),
        bluetooth_available: true,
        candidate_count,
    }
}

fn no_compatible_report() -> ProbeReport {
    ProbeReport {
        state: SessionState::NoCompatibleDevice,
        issues: vec![CompatibilityIssue::NoCandidateDevices],
        bluetooth_available: true,
        candidate_count: 0,
    }
}

fn ready_control_with_gateway(audio: &FakeAudioGateway) -> ReceiverControl {
    let mut control = ReceiverControl::new();
    let probe = successful_probe(ready_report(1), vec![paired_pixel()]);
    control.refresh_environment(&probe);
    assert!(
        audio.open_calls.borrow().is_empty(),
        "refresh must not open audio sessions"
    );
    control
}

fn ready_control_with_device() -> ReceiverControl {
    let audio = FakeAudioGateway::fails_with(PrototypeError::Compatibility(
        CompatibilityIssue::ConnectionFailed,
    ));
    ready_control_with_gateway(&audio)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FakePlaybackStatus {
    StreamingReady,
    PendingVerification,
    Closed,
    Error,
}

#[derive(Debug)]
enum FakeSessionPoll {
    Open,
    Closed,
    Error,
    Pending,
    Sequence(RefCell<Vec<FakePlaybackStatus>>),
}

#[derive(Debug)]
struct FakeAudioSession {
    poll: FakeSessionPoll,
    close_error: Option<&'static str>,
}

impl AudioSession for FakeAudioSession {
    fn playback_status(&self) -> Result<AudioPlaybackStatus, PrototypeError> {
        match &self.poll {
            FakeSessionPoll::Open => Ok(AudioPlaybackStatus::StreamingReady),
            FakeSessionPoll::Closed => Ok(AudioPlaybackStatus::Closed),
            FakeSessionPoll::Error => Err(PrototypeError::WinRt("fake state failure".to_string())),
            FakeSessionPoll::Pending => Ok(AudioPlaybackStatus::PendingVerification),
            FakeSessionPoll::Sequence(statuses) => {
                let mut statuses = statuses.borrow_mut();
                let next = if statuses.len() > 1 {
                    statuses.remove(0)
                } else {
                    *statuses.first().ok_or_else(|| {
                        PrototypeError::WinRt("fake sequence exhausted".to_string())
                    })?
                };
                match next {
                    FakePlaybackStatus::StreamingReady => Ok(AudioPlaybackStatus::StreamingReady),
                    FakePlaybackStatus::PendingVerification => {
                        Ok(AudioPlaybackStatus::PendingVerification)
                    }
                    FakePlaybackStatus::Closed => Ok(AudioPlaybackStatus::Closed),
                    FakePlaybackStatus::Error => {
                        Err(PrototypeError::WinRt("fake state failure".to_string()))
                    }
                }
            }
        }
    }

    fn is_open(&self) -> Result<bool, PrototypeError> {
        match &self.poll {
            FakeSessionPoll::Open => Ok(true),
            FakeSessionPoll::Closed => Ok(false),
            FakeSessionPoll::Error => Err(PrototypeError::WinRt("fake state failure".to_string())),
            FakeSessionPoll::Pending => Ok(true),
            FakeSessionPoll::Sequence(statuses) => {
                let next = *statuses
                    .borrow()
                    .first()
                    .ok_or_else(|| PrototypeError::WinRt("fake sequence exhausted".to_string()))?;
                match next {
                    FakePlaybackStatus::StreamingReady
                    | FakePlaybackStatus::PendingVerification => Ok(true),
                    FakePlaybackStatus::Closed => Ok(false),
                    FakePlaybackStatus::Error => {
                        Err(PrototypeError::WinRt("fake state failure".to_string()))
                    }
                }
            }
        }
    }

    fn close(&mut self) -> Result<(), PrototypeError> {
        if let Some(message) = self.close_error {
            Err(PrototypeError::WinRt(message.to_string()))
        } else {
            Ok(())
        }
    }
}

impl FakeAudioSession {
    fn pending() -> Self {
        Self {
            poll: FakeSessionPoll::Pending,
            close_error: None,
        }
    }

    fn sequence(statuses: Vec<FakePlaybackStatus>) -> Self {
        Self {
            poll: FakeSessionPoll::Sequence(RefCell::new(statuses)),
            close_error: None,
        }
    }
}

struct FakeAudioGateway {
    open_calls: RefCell<Vec<String>>,
    open_results: RefCell<Vec<Result<AudioOpenResult, PrototypeError>>>,
}

impl FakeAudioGateway {
    fn succeeds_with(session: FakeAudioSession) -> Self {
        Self {
            open_calls: RefCell::new(Vec::new()),
            open_results: RefCell::new(vec![Ok(AudioOpenResult::Ready(Box::new(session)))]),
        }
    }

    fn fails_with(error: PrototypeError) -> Self {
        Self {
            open_calls: RefCell::new(Vec::new()),
            open_results: RefCell::new(vec![Err(error)]),
        }
    }

    fn pending_with(session: FakeAudioSession) -> Self {
        Self {
            open_calls: RefCell::new(Vec::new()),
            open_results: RefCell::new(vec![Ok(AudioOpenResult::PendingVerification(Box::new(
                session,
            )))]),
        }
    }

    fn sequence(results: Vec<Result<AudioOpenResult, PrototypeError>>) -> Self {
        Self {
            open_calls: RefCell::new(Vec::new()),
            open_results: RefCell::new(results),
        }
    }
}

impl AudioGateway for FakeAudioGateway {
    fn open_audio_session(&self, device_id: &str) -> Result<AudioOpenResult, PrototypeError> {
        self.open_calls.borrow_mut().push(device_id.to_string());
        let mut results = self.open_results.borrow_mut();
        if results.is_empty() {
            return Err(PrototypeError::WinRt(
                "fake audio gateway opened more than expected".to_string(),
            ));
        }
        results.remove(0)
    }
}

#[test]
fn receiver_control_initial_view_matches_startup_state() {
    let control = ReceiverControl::new();
    let view = control.view();

    assert_eq!(view.state, SessionState::Unsupported);
    assert_eq!(
        view.status_text,
        "Press Refresh Environment to probe support."
    );
    assert_eq!(view.retry_attempts, 0);
    assert!(view.probe_report.is_none());
    assert!(view.devices.is_empty());
    assert!(view.diagnostics.is_empty());
    assert!(view.recent_device_name.is_none());
    assert!(view.recommended_device_id.is_none());
}

#[test]
fn refresh_environment_syncs_report_devices_and_ready_state() {
    let mut control = ReceiverControl::new();
    let probe = successful_probe(ready_report(1), vec![paired_pixel()]);
    let audio = FakeAudioGateway::fails_with(PrototypeError::Compatibility(
        CompatibilityIssue::ConnectionFailed,
    ));

    control.refresh_environment(&probe);
    assert!(audio.open_calls.borrow().is_empty());
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert_eq!(view.devices, vec![paired_pixel()]);
    assert_eq!(view.probe_report, Some(ready_report(1)));
    assert_eq!(view.status_text, "Probe complete: 1 candidate device(s).");
}

#[test]
fn refresh_environment_does_not_open_audio_sessions_for_candidates() {
    let mut control = ReceiverControl::new();
    let probe = successful_probe(
        ready_report(2),
        vec![
            paired_pixel(),
            DeviceSummary {
                id: "device-2".to_string(),
                name: "Galaxy S24".to_string(),
                is_paired: true,
            },
        ],
    );
    let audio = FakeAudioGateway::fails_with(PrototypeError::WinRt(
        "refresh must not touch audio gateway".to_string(),
    ));

    control.refresh_environment(&probe);

    assert!(audio.open_calls.borrow().is_empty());
    assert_eq!(control.view().state, SessionState::Ready);
}

#[test]
fn refresh_environment_surfaces_no_compatible_device_state() {
    let mut control = ReceiverControl::new();
    let probe = successful_probe(no_compatible_report(), Vec::new());
    control.refresh_environment(&probe);
    let view = control.view();

    assert_eq!(view.state, SessionState::NoCompatibleDevice);
    assert!(view.devices.is_empty());
    assert_eq!(view.probe_report, Some(no_compatible_report()));
    assert_eq!(view.status_text, "Probe complete: 0 candidate device(s).");
}

#[test]
fn refresh_marks_recent_device_when_it_is_still_available() {
    let mut control = ReceiverControl::new();
    control.remember_recent_device(RecentDevice {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
    });

    let probe = successful_probe(ready_report(1), vec![paired_pixel()]);
    control.refresh_environment(&probe);
    let view = control.view();

    assert_eq!(view.recent_device_name.as_deref(), Some("Pixel 9"));
    assert_eq!(view.recommended_device_id.as_deref(), Some("device-1"));
    assert_eq!(
        view.status_text,
        "Probe complete: 1 candidate device(s). Recent device Pixel 9 is ready."
    );
}

#[test]
fn refresh_failure_keeps_recent_device_name_without_recommendation() {
    let mut control = ReceiverControl::new();
    control.remember_recent_device(RecentDevice {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
    });

    let failing_probe = failing_probe(CompatibilityIssue::BluetoothAdapterMissing);
    control.refresh_environment(&failing_probe);
    let view = control.view();

    assert_eq!(view.recent_device_name.as_deref(), Some("Pixel 9"));
    assert!(view.recommended_device_id.is_none());
}

#[test]
fn refresh_without_paired_recent_device_keeps_name_without_ready_suffix() {
    let mut control = ReceiverControl::new();
    control.remember_recent_device(RecentDevice {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
    });
    let probe = successful_probe(
        ready_report(2),
        vec![
            DeviceSummary {
                id: "other-device".to_string(),
                name: "Other Headset".to_string(),
                is_paired: true,
            },
            DeviceSummary {
                id: "device-1".to_string(),
                name: "Pixel 9".to_string(),
                is_paired: false,
            },
        ],
    );

    control.refresh_environment(&probe);
    let view = control.view();

    assert_eq!(view.recent_device_name.as_deref(), Some("Pixel 9"));
    assert!(view.recommended_device_id.is_none());
    assert_eq!(view.status_text, "Probe complete: 2 candidate device(s).");
}

#[test]
fn refresh_environment_failure_clears_stale_probe_devices_and_session_state() {
    let mut control = ReceiverControl::new();
    let ready_probe = successful_probe(ready_report(1), vec![paired_pixel()]);
    control.refresh_environment(&ready_probe);

    let failing_probe = failing_probe(CompatibilityIssue::BluetoothAdapterMissing);
    control.refresh_environment(&failing_probe);
    let view = control.view();

    assert_eq!(view.state, SessionState::Unsupported);
    assert!(view.devices.is_empty());
    assert!(view.probe_report.is_none());
    assert_eq!(
        view.status_text,
        "Probe failed: Compatibility issue: No Bluetooth adapter detected."
    );
}

#[test]
fn connect_device_opens_audio_session_and_marks_streaming() {
    let mut control = ready_control_with_device();
    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: None,
    });

    control.connect_device("device-1", &audio);
    let view = control.view();

    assert_eq!(view.state, SessionState::Streaming);
    assert_eq!(view.status_text, "Streaming from Pixel 9.");
}

#[test]
fn connect_success_updates_recent_device_view() {
    let mut control = ready_control_with_device();
    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: None,
    });

    control.connect_device("device-1", &audio);
    let view = control.view();

    assert_eq!(view.recent_device_name.as_deref(), Some("Pixel 9"));
    assert_eq!(view.recommended_device_id.as_deref(), Some("device-1"));
}

#[test]
fn connect_device_marks_streaming_only_after_recovered_playback_ready_session() {
    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: None,
    });
    let mut control = ready_control_with_gateway(&audio);

    control.connect_device("device-1", &audio);
    let view = control.view();

    assert_eq!(view.state, SessionState::Streaming);
    assert_eq!(view.retry_attempts, 0);
    assert_eq!(view.status_text, "Streaming from Pixel 9.");
}

#[test]
fn pending_verification_keeps_connecting_until_playback_ready() {
    let audio = FakeAudioGateway::pending_with(FakeAudioSession::pending());
    let mut control = ready_control_with_gateway(&audio);

    control.connect_device("device-1", &audio);
    let view = control.view();

    assert_eq!(view.state, SessionState::Connecting);
    assert_eq!(
        view.status_text,
        "Audio session opened. Verifying playback automatically."
    );
    assert!(view.awaiting_playback_confirmation);
    assert_eq!(view.retry_attempts, 0);
}

#[test]
fn pending_verification_updates_recent_device_while_verifying() {
    let audio = FakeAudioGateway::pending_with(FakeAudioSession::pending());
    let mut control = ReceiverControl::new();
    control.remember_recent_device(RecentDevice {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
    });
    let probe = successful_probe(
        ready_report(2),
        vec![
            paired_pixel(),
            DeviceSummary {
                id: "device-2".to_string(),
                name: "Galaxy S24".to_string(),
                is_paired: true,
            },
        ],
    );

    control.refresh_environment(&probe);
    control.connect_device("device-2", &audio);
    let view = control.view();

    assert_eq!(view.state, SessionState::Connecting);
    assert_eq!(view.recent_device_name.as_deref(), Some("Galaxy S24"));
    assert_eq!(view.recommended_device_id.as_deref(), Some("device-2"));
    assert!(view.awaiting_playback_confirmation);
}

#[test]
fn pending_session_stays_connecting_while_playback_has_not_started_yet() {
    let audio = FakeAudioGateway::pending_with(FakeAudioSession::sequence(vec![
        FakePlaybackStatus::PendingVerification,
        FakePlaybackStatus::PendingVerification,
    ]));
    let mut control = ready_control_with_gateway(&audio);

    control.connect_device("device-1", &audio);
    assert_eq!(control.view().state, SessionState::Connecting);

    control.poll_active_session();
    let view = control.view();

    assert_eq!(view.state, SessionState::Connecting);
    assert_eq!(
        view.status_text,
        "Audio session opened. Verifying playback automatically."
    );
    assert!(view.awaiting_playback_confirmation);
}

#[test]
fn pending_session_promotes_to_streaming_after_positive_verification() {
    let audio = FakeAudioGateway::pending_with(FakeAudioSession::sequence(vec![
        FakePlaybackStatus::PendingVerification,
        FakePlaybackStatus::StreamingReady,
    ]));
    let mut control = ready_control_with_gateway(&audio);

    control.connect_device("device-1", &audio);
    assert_eq!(control.view().state, SessionState::Connecting);

    control.poll_active_session();
    assert_eq!(control.view().state, SessionState::Connecting);

    control.poll_active_session();
    let view = control.view();

    assert_eq!(view.state, SessionState::Streaming);
    assert_eq!(view.status_text, "Streaming from Pixel 9.");
    assert!(!view.awaiting_playback_confirmation);
    assert_eq!(view.recent_device_name.as_deref(), Some("Pixel 9"));
    assert_eq!(view.recommended_device_id.as_deref(), Some("device-1"));
}

#[test]
fn pending_session_returns_to_ready_when_session_closes_before_verification() {
    let audio = FakeAudioGateway::pending_with(FakeAudioSession::sequence(vec![
        FakePlaybackStatus::Closed,
    ]));
    let mut control = ready_control_with_gateway(&audio);

    control.connect_device("device-1", &audio);
    assert_eq!(control.view().state, SessionState::Connecting);

    control.poll_active_session();
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert_eq!(view.retry_attempts, 1);
    assert_eq!(
        view.status_text,
        "Audio session ended before verification. Returned to retry-ready state."
    );
    assert_eq!(view.diagnostics.len(), 1);
    assert_eq!(view.diagnostics[0].title, "Connection failed");
}

#[test]
fn connect_failure_preserves_previously_remembered_recent_device() {
    let mut control = ReceiverControl::new();
    control.remember_recent_device(RecentDevice {
        id: "previous-device".to_string(),
        name: "Bose QC".to_string(),
    });
    let probe = successful_probe(ready_report(1), vec![paired_pixel()]);
    control.refresh_environment(&probe);

    let audio = FakeAudioGateway::fails_with(PrototypeError::Compatibility(
        CompatibilityIssue::ConnectionFailed,
    ));

    control.connect_device("device-1", &audio);
    let view = control.view();

    assert_eq!(view.recent_device_name.as_deref(), Some("Bose QC"));
    assert!(view.recommended_device_id.is_none());
}

#[test]
fn connect_device_skips_unknown_device_and_keeps_ready_state() {
    let mut control = ready_control_with_device();
    let audio = FakeAudioGateway::fails_with(PrototypeError::WinRt(
        "audio gateway should not be called".to_string(),
    ));

    control.connect_device("missing-device", &audio);
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert_eq!(
        view.status_text,
        "Connect skipped for missing-device: session not ready."
    );
}

#[test]
fn connect_device_failure_returns_to_retry_ready_state() {
    let audio = FakeAudioGateway::fails_with(PrototypeError::Compatibility(
        CompatibilityIssue::ConnectionFailed,
    ));
    let mut control = ready_control_with_gateway(&audio);

    control.connect_device("device-1", &audio);
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert_eq!(
        view.status_text,
        "Connection failed: Compatibility issue: Remote audio connection failed. Re-pair and retry."
    );
}

#[test]
fn connect_device_does_not_mark_streaming_when_audio_opens_without_playback() {
    let failure = FakeAudioGateway::fails_with(PrototypeError::WinRt(
        "AudioPlaybackConnection opened without playback readiness after 3 attempt(s)".to_string(),
    ));
    let mut control = ready_control_with_gateway(&failure);

    control.connect_device("device-1", &failure);
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert_eq!(view.retry_attempts, 1);
    assert!(view
        .status_text
        .contains("opened without playback readiness"));
    assert!(view.status_text.contains("after 3 attempt(s)"));
    assert_eq!(view.diagnostics.len(), 1);
    assert_eq!(view.diagnostics[0].title, "Connection failed");
}

#[test]
fn retry_last_device_reuses_recent_device_and_marks_attempt_count() {
    let failing_audio = FakeAudioGateway::sequence(vec![
        Err(PrototypeError::Compatibility(
            CompatibilityIssue::ConnectionFailed,
        )),
        Ok(AudioOpenResult::Ready(Box::new(FakeAudioSession {
            poll: FakeSessionPoll::Open,
            close_error: None,
        }))),
    ]);
    let mut control = ready_control_with_gateway(&failing_audio);
    control.connect_device("device-1", &failing_audio);
    control.retry_last_device(&failing_audio);
    let view = control.view();

    assert_eq!(view.state, SessionState::Streaming);
    assert_eq!(view.retry_attempts, 2);
    assert_eq!(
        view.status_text,
        "Retry 2 succeeded. Streaming from Pixel 9."
    );
}

#[test]
fn retry_last_device_stops_after_three_connection_failures() {
    let failure = FakeAudioGateway::fails_with(PrototypeError::Compatibility(
        CompatibilityIssue::ConnectionFailed,
    ));
    let mut control = ready_control_with_gateway(&failure);

    for expected_attempt in 1..=3 {
        if expected_attempt == 1 {
            control.connect_device("device-1", &failure);
        } else {
            control.retry_last_device(&failure);
        }
        assert_eq!(control.view().retry_attempts, expected_attempt);
    }

    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: None,
    });
    control.retry_last_device(&audio);
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert_eq!(view.retry_attempts, 3);
    assert_eq!(
        view.status_text,
        "Retry paused after 3 failed attempt(s). Remove And Pair Again."
    );
}

#[test]
fn retry_last_device_falls_back_to_recent_device_when_last_attempt_is_absent() {
    let mut control = ReceiverControl::new();
    control.remember_recent_device(RecentDevice {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
    });
    let probe = successful_probe(ready_report(1), vec![paired_pixel()]);
    control.refresh_environment(&probe);

    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: None,
    });
    control.retry_last_device(&audio);
    let view = control.view();

    assert_eq!(view.state, SessionState::Streaming);
    assert_eq!(view.retry_attempts, 1);
    assert_eq!(
        view.status_text,
        "Retry 1 succeeded. Streaming from Pixel 9."
    );
}

#[test]
fn retry_last_device_prefers_remembered_recent_device_over_failed_manual_attempt() {
    let mut control = ReceiverControl::new();
    control.remember_recent_device(RecentDevice {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
    });
    let probe = successful_probe(
        ready_report(2),
        vec![
            paired_pixel(),
            DeviceSummary {
                id: "device-2".to_string(),
                name: "Galaxy S24".to_string(),
                is_paired: true,
            },
        ],
    );
    control.refresh_environment(&probe);

    let failed_manual_attempt = FakeAudioGateway::fails_with(PrototypeError::Compatibility(
        CompatibilityIssue::ConnectionFailed,
    ));
    control.connect_device("device-2", &failed_manual_attempt);
    assert_eq!(
        control.view().status_text,
        "Connection failed: Compatibility issue: Remote audio connection failed. Re-pair and retry."
    );

    let retry_success = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: None,
    });
    control.retry_last_device(&retry_success);
    let view = control.view();

    assert_eq!(view.state, SessionState::Streaming);
    assert_eq!(view.recent_device_name.as_deref(), Some("Pixel 9"));
    assert_eq!(
        view.status_text,
        "Retry 2 succeeded. Streaming from Pixel 9."
    );
}

#[test]
fn retry_success_resets_failure_budget_for_next_failure() {
    let first_failure = FakeAudioGateway::sequence(vec![
        Err(PrototypeError::Compatibility(
            CompatibilityIssue::ConnectionFailed,
        )),
        Ok(AudioOpenResult::Ready(Box::new(FakeAudioSession {
            poll: FakeSessionPoll::Closed,
            close_error: None,
        }))),
    ]);
    let mut control = ready_control_with_gateway(&first_failure);
    control.connect_device("device-1", &first_failure);
    assert_eq!(control.view().retry_attempts, 1);
    control.retry_last_device(&first_failure);
    let after_success = control.view();
    assert_eq!(after_success.retry_attempts, 2);
    assert_eq!(
        after_success.status_text,
        "Retry 2 succeeded. Streaming from Pixel 9."
    );

    control.poll_active_session();
    assert_eq!(control.view().state, SessionState::Ready);

    let reprobe = successful_probe(ready_report(1), vec![paired_pixel()]);
    let refreshed_failure = FakeAudioGateway::fails_with(PrototypeError::Compatibility(
        CompatibilityIssue::ConnectionFailed,
    ));
    control.refresh_environment(&reprobe);
    control.connect_device("device-1", &refreshed_failure);
    let after_new_failure = control.view();

    assert_eq!(after_new_failure.state, SessionState::Ready);
    assert_eq!(after_new_failure.retry_attempts, 1);
    assert_eq!(
        after_new_failure.status_text,
        "Connection failed: Compatibility issue: Remote audio connection failed. Re-pair and retry."
    );
}

#[test]
fn successful_refresh_clears_stale_failure_diagnostics_when_probe_has_no_issues() {
    let failing_audio = FakeAudioGateway::fails_with(PrototypeError::Compatibility(
        CompatibilityIssue::ConnectionFailed,
    ));
    let mut control = ready_control_with_gateway(&failing_audio);
    control.connect_device("device-1", &failing_audio);
    assert_eq!(control.view().diagnostics.len(), 1);

    let clean_probe = successful_probe(ready_report(1), vec![paired_pixel()]);
    control.refresh_environment(&clean_probe);
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert!(view.diagnostics.is_empty());
}

#[test]
fn successful_retry_clears_previous_failure_diagnostics() {
    let failing_audio = FakeAudioGateway::sequence(vec![
        Err(PrototypeError::Compatibility(
            CompatibilityIssue::ConnectionFailed,
        )),
        Ok(AudioOpenResult::Ready(Box::new(FakeAudioSession {
            poll: FakeSessionPoll::Open,
            close_error: None,
        }))),
    ]);
    let mut control = ready_control_with_gateway(&failing_audio);
    control.connect_device("device-1", &failing_audio);
    assert_eq!(control.view().diagnostics.len(), 1);
    control.retry_last_device(&failing_audio);
    let view = control.view();

    assert_eq!(view.state, SessionState::Streaming);
    assert!(view.diagnostics.is_empty());
}

#[test]
fn retry_pause_is_cleared_by_successful_refresh_and_retry_can_proceed() {
    let failure = FakeAudioGateway::fails_with(PrototypeError::Compatibility(
        CompatibilityIssue::ConnectionFailed,
    ));
    let mut control = ready_control_with_gateway(&failure);

    for expected_attempt in 1..=3 {
        if expected_attempt == 1 {
            control.connect_device("device-1", &failure);
        } else {
            control.retry_last_device(&failure);
        }
    }

    let paused_view = control.view();
    assert_eq!(paused_view.retry_attempts, 3);

    let blocked_success = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: None,
    });
    control.retry_last_device(&blocked_success);
    assert_eq!(
        control.view().status_text,
        "Retry paused after 3 failed attempt(s). Remove And Pair Again."
    );

    let probe = successful_probe(ready_report(1), vec![paired_pixel()]);
    control.refresh_environment(&probe);
    let after_refresh = control.view();
    assert_eq!(after_refresh.state, SessionState::Ready);
    assert_eq!(after_refresh.retry_attempts, 0);

    let retry_success = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: None,
    });
    control.retry_last_device(&retry_success);
    let after_retry = control.view();

    assert_eq!(after_retry.state, SessionState::Streaming);
    assert_eq!(after_retry.retry_attempts, 1);
    assert_eq!(
        after_retry.status_text,
        "Retry 1 succeeded. Streaming from Pixel 9."
    );
}

#[test]
fn poll_active_session_keeps_streaming_when_audio_session_is_open() {
    let mut control = ready_control_with_device();
    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: None,
    });
    control.connect_device("device-1", &audio);

    control.poll_active_session();
    let view = control.view();

    assert_eq!(view.state, SessionState::Streaming);
    assert_eq!(view.status_text, "Streaming from Pixel 9.");
}

#[test]
fn poll_active_session_returns_to_ready_when_audio_session_closes() {
    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Closed,
        close_error: None,
    });
    let mut control = ready_control_with_gateway(&audio);
    control.connect_device("device-1", &audio);

    control.poll_active_session();
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert_eq!(
        view.status_text,
        "Audio session ended. Returned to retry-ready state."
    );
}

#[test]
fn poll_active_session_error_returns_to_retry_ready_state() {
    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Error,
        close_error: None,
    });
    let mut control = ready_control_with_gateway(&audio);
    control.connect_device("device-1", &audio);

    control.poll_active_session();
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert_eq!(
        view.status_text,
        "Audio session state check failed: WinRT call failed: fake state failure. Returned to retry-ready state."
    );
}

#[test]
fn poll_active_session_error_uses_same_connection_failed_diagnostic_as_disconnect() {
    let closed_audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Closed,
        close_error: None,
    });
    let mut closed_control = ready_control_with_gateway(&closed_audio);
    closed_control.connect_device("device-1", &closed_audio);
    closed_control.poll_active_session();
    let closed_diag = closed_control
        .view()
        .diagnostics
        .into_iter()
        .next()
        .expect("closed poll should expose disconnect diagnostic");

    let error_audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Error,
        close_error: None,
    });
    let mut error_control = ready_control_with_gateway(&error_audio);
    error_control.connect_device("device-1", &error_audio);
    error_control.poll_active_session();
    let error_diag = error_control
        .view()
        .diagnostics
        .into_iter()
        .next()
        .expect("error poll should expose disconnect diagnostic");

    assert_eq!(error_diag, closed_diag);
}

#[test]
fn disconnect_active_session_closes_audio_session_and_returns_to_ready() {
    let mut control = ready_control_with_device();
    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: None,
    });
    control.connect_device("device-1", &audio);

    control.disconnect_active_session();
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert_eq!(
        view.status_text,
        "Audio session disconnected. Returned to retry-ready state."
    );
}

#[test]
fn disconnect_pending_session_closes_audio_session_and_returns_to_ready() {
    let audio = FakeAudioGateway::pending_with(FakeAudioSession::pending());
    let mut control = ready_control_with_gateway(&audio);

    control.connect_device("device-1", &audio);
    assert_eq!(control.view().state, SessionState::Connecting);

    control.disconnect_active_session();
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert_eq!(
        view.status_text,
        "Audio session disconnected. Returned to retry-ready state."
    );
    assert_eq!(view.diagnostics.len(), 1);
    assert_eq!(view.diagnostics[0].title, "Connection failed");
}

#[test]
fn disconnect_active_session_adds_user_diagnostic_and_keeps_retry_available() {
    let mut control = ready_control_with_device();
    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: None,
    });
    control.connect_device("device-1", &audio);

    control.disconnect_active_session();
    let view = control.view();

    assert_eq!(view.state, SessionState::Ready);
    assert_eq!(view.diagnostics.len(), 1);
    assert_eq!(view.diagnostics[0].title, "Connection failed");
    assert_eq!(view.recommended_device_id.as_deref(), Some("device-1"));
}

#[test]
fn disconnect_active_session_close_failure_keeps_streaming_state() {
    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: Some("fake close failure"),
    });
    let mut control = ready_control_with_gateway(&audio);
    control.connect_device("device-1", &audio);

    control.disconnect_active_session();
    let view = control.view();

    assert_eq!(view.state, SessionState::Streaming);
    assert_eq!(
        view.status_text,
        "Failed to disconnect audio session: WinRT call failed: fake close failure. Audio session may still be active."
    );
}

#[test]
fn probe_issues_are_exposed_as_diagnostic_entries() {
    let mut control = ReceiverControl::new();
    let report = ProbeReport {
        state: SessionState::NoCompatibleDevice,
        issues: vec![CompatibilityIssue::NoCandidateDevices],
        bluetooth_available: true,
        candidate_count: 0,
    };
    let probe = successful_probe(report, Vec::new());

    control.refresh_environment(&probe);
    let view = control.view();

    assert_eq!(view.diagnostics.len(), 1);
    assert_eq!(view.diagnostics[0].title, "No paired phone was found");
}

#[test]
fn refresh_environment_close_failure_keeps_existing_streaming_session() {
    let audio = FakeAudioGateway::succeeds_with(FakeAudioSession {
        poll: FakeSessionPoll::Open,
        close_error: Some("fake close failure"),
    });
    let mut control = ready_control_with_gateway(&audio);
    control.connect_device("device-1", &audio);

    let probe = successful_probe(ready_report(1), vec![paired_pixel()]);
    control.refresh_environment(&probe);
    let view = control.view();

    assert_eq!(view.state, SessionState::Streaming);
    assert_eq!(
        view.status_text,
        "Refresh skipped: failed to close active audio session: WinRT call failed: fake close failure. Audio session may still be active."
    );
}
