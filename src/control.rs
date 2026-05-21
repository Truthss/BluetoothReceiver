use crate::audio::{AudioSessionHandle, open_audio_session};
use crate::diagnostics::PrototypeError;
use crate::domain::{DeviceSummary, ProbeReport, SessionState};
use crate::probe::run_startup_probe;
use crate::recent::RecentDevice;
use crate::session::PrototypeSession;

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
    fn close(self: Box<Self>) -> Result<(), PrototypeError>;
}

impl AudioSession for AudioSessionHandle {
    fn is_open(&self) -> Result<bool, PrototypeError> {
        Ok(self.current_state()? == windows::Media::Audio::AudioPlaybackConnectionState::Opened)
    }

    fn close(self: Box<Self>) -> Result<(), PrototypeError> {
        AudioSessionHandle::close(*self)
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
    pub recent_device_name: Option<String>,
    pub recommended_device_id: Option<String>,
}

pub struct ReceiverControl {
    probe_report: Option<ProbeReport>,
    devices: Vec<DeviceSummary>,
    recent_device: Option<RecentDevice>,
    session: PrototypeSession,
    active_session: Option<Box<dyn AudioSession>>,
    status_text: String,
}

impl ReceiverControl {
    pub fn new() -> Self {
        Self {
            probe_report: None,
            devices: Vec::new(),
            recent_device: None,
            session: PrototypeSession::new(),
            active_session: None,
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
            probe_report: self.probe_report.clone(),
            devices: self.devices.clone(),
            recent_device_name: self.recent_device.as_ref().map(|device| device.name.clone()),
            recommended_device_id,
        }
    }

    pub fn remember_recent_device(&mut self, recent_device: RecentDevice) {
        self.recent_device = Some(recent_device);
    }

    fn converge_after_probe_failure(&mut self) {
        self.probe_report = None;
        self.devices.clear();
        self.session = PrototypeSession::new();
        self.active_session = None;
    }

    fn close_active_session(&mut self) -> Option<String> {
        let handle = self.active_session.take()?;
        match handle.close() {
            Ok(()) => None,
            Err(err) => Some(format!("Failed to close previous audio session: {err}")),
        }
    }

    pub fn refresh_environment<P: ProbeGateway>(&mut self, probe_gateway: &P) {
        let close_warning = self.close_active_session();

        match probe_gateway.run_startup_probe() {
            Ok((report, devices)) => {
                let mut status_text = format!("Probe complete: {} candidate device(s).", devices.len());
                if let Some(close_warning) = close_warning {
                    status_text = format!("{status_text} {close_warning}");
                }
                self.status_text = status_text;
                self.session.sync_from_probe(&report, devices.clone());
                self.probe_report = Some(report);
                self.devices = devices;
                if let Some(recent) = &self.recent_device {
                    if self
                        .devices
                        .iter()
                        .any(|device| device.id == recent.id && device.is_paired)
                    {
                        self.status_text =
                            format!("{} Recent device {} is ready.", self.status_text, recent.name);
                    }
                }
            }
            Err(err) => {
                self.converge_after_probe_failure();
                self.status_text = if let Some(close_warning) = close_warning {
                    format!("Probe failed: {err}. {close_warning}")
                } else {
                    format!("Probe failed: {err}")
                };
            }
        }
    }

    pub fn connect_device<A: AudioGateway>(&mut self, device_id: &str, audio_gateway: &A) {
        if !self.session.begin_connect(device_id) {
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
                self.active_session = Some(handle);
                self.session.mark_streaming();
                self.recent_device = Some(RecentDevice {
                    id: device_id.to_string(),
                    name: device_name.clone(),
                });
                self.status_text = format!("Streaming from {device_name}.");
            }
            Err(err) => {
                self.active_session = None;
                self.session.mark_recoverable_error();
                self.status_text = format!("Connection failed: {err}");
            }
        }
    }

    pub fn poll_active_session(&mut self) {
        let Some(handle) = self.active_session.as_ref() else {
            return;
        };

        match handle.is_open() {
            Ok(true) => {}
            Ok(false) => {
                self.active_session = None;
                self.session.mark_disconnected();
                self.status_text = "Audio session ended. Returned to retry-ready state.".to_string();
            }
            Err(err) => {
                self.active_session = None;
                self.session.mark_recoverable_error();
                self.status_text =
                    format!("Audio session state check failed: {err}. Returned to retry-ready state.");
            }
        }
    }
}

impl Default for ReceiverControl {
    fn default() -> Self {
        Self::new()
    }
}
