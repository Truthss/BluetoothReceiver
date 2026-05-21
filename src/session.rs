use crate::domain::{DeviceSummary, SessionState};

#[derive(Debug)]
pub struct PrototypeSession {
    state: SessionState,
    devices: Vec<DeviceSummary>,
    selected_device_id: Option<String>,
}

impl PrototypeSession {
    pub fn new() -> Self {
        Self {
            state: SessionState::Unsupported,
            devices: Vec::new(),
            selected_device_id: None,
        }
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    pub fn set_ready_devices(&mut self, devices: Vec<DeviceSummary>) {
        self.devices = devices;
        self.state = if self.devices.iter().any(|d| d.is_paired) {
            SessionState::Ready
        } else {
            SessionState::NeedsPairing
        };
    }

    pub fn begin_connect(&mut self, device_id: &str) {
        self.selected_device_id = Some(device_id.to_string());
        self.state = SessionState::Connecting;
    }

    pub fn mark_streaming(&mut self) {
        self.state = SessionState::Streaming;
    }

    pub fn mark_recoverable_error(&mut self) {
        self.state = SessionState::RecoverableError;
    }

    pub fn mark_disconnected(&mut self) {
        self.state = if self.devices.iter().any(|d| d.is_paired) {
            SessionState::Ready
        } else {
            SessionState::NeedsPairing
        };
    }
}
