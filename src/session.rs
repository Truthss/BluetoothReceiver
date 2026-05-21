use crate::domain::{DeviceSummary, SessionState};

#[derive(Debug)]
pub struct PrototypeSession {
    state: SessionState,
    devices: Vec<DeviceSummary>,
    selected_device_id: Option<String>,
}

impl PrototypeSession {
    fn fallback_state_from_devices(&self) -> SessionState {
        if self.devices.iter().any(|d| d.is_paired) {
            SessionState::Ready
        } else {
            SessionState::NeedsPairing
        }
    }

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

    pub fn begin_connect(&mut self, device_id: &str) -> bool {
        if self.state != SessionState::Ready {
            return false;
        }

        let has_paired_device = self
            .devices
            .iter()
            .any(|device| device.id == device_id && device.is_paired);
        if !has_paired_device {
            return false;
        }

        self.selected_device_id = Some(device_id.to_string());
        self.state = SessionState::Connecting;
        true
    }

    pub fn mark_streaming(&mut self) {
        self.state = SessionState::Streaming;
    }

    pub fn mark_recoverable_error(&mut self) {
        self.state = self.fallback_state_from_devices();
    }

    pub fn mark_disconnected(&mut self) {
        self.state = self.fallback_state_from_devices();
    }
}
