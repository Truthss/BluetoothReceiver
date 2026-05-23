use crate::domain::SessionState;

pub const PRODUCT_NAME: &str = "BluetoothReceiver";
pub const PRODUCT_LABEL: &str = "LOCAL AUDIO SINK";
pub const STATUS_LABEL: &str = "Status";
pub const RECENT_DEVICE_LABEL: &str = "Recent device";
pub const ACTION_REFRESH: &str = "Refresh";
pub const ACTION_RETRY: &str = "Retry";
pub const ACTION_DISCONNECT: &str = "Disconnect";
pub const ACTION_HIDE: &str = "Hide";
pub const ACTION_CONNECT: &str = "Connect";
pub const ACTION_CONFIRM_PLAYBACK: &str = "Confirm Audio";
pub const SECTION_DEVICES: &str = "Devices";
pub const SECTION_DIAGNOSTICS: &str = "Diagnostics";

pub fn state_tone_label(state: SessionState) -> &'static str {
    match state {
        SessionState::Unsupported | SessionState::TerminalError => "Blocked",
        SessionState::BluetoothDisabled | SessionState::NoCompatibleDevice => "Action needed",
        SessionState::Ready => "Ready",
        SessionState::Connecting => "Connecting",
        SessionState::Streaming => "Live",
        SessionState::RecoverableError => "Recoverable",
    }
}

pub fn device_marker_label(is_recent: bool, is_paired: bool) -> &'static str {
    if is_recent {
        "Recent"
    } else if is_paired {
        "Paired"
    } else {
        "Not paired"
    }
}

pub fn primary_action_label(state: SessionState) -> &'static str {
    match state {
        SessionState::Streaming => ACTION_DISCONNECT,
        SessionState::RecoverableError => ACTION_RETRY,
        _ => ACTION_REFRESH,
    }
}
