use crate::control::ReceiverView;
use crate::domain::{DeviceSummary, SessionState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionSet {
    pub refresh_enabled: bool,
    pub retry_enabled: bool,
    pub disconnect_enabled: bool,
    pub hide_enabled: bool,
}

impl ActionSet {
    pub fn for_state(state: SessionState, tray_active: bool) -> Self {
        Self {
            refresh_enabled: true,
            retry_enabled: true,
            disconnect_enabled: state == SessionState::Streaming,
            hide_enabled: tray_active,
        }
    }

    pub fn for_view(view: &ReceiverView, tray_active: bool) -> Self {
        Self {
            refresh_enabled: true,
            retry_enabled: !view.awaiting_playback_confirmation,
            disconnect_enabled: view.state == SessionState::Streaming
                || view.awaiting_playback_confirmation,
            hide_enabled: tray_active,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UiActions {
    pub refresh_clicked: bool,
    pub retry_clicked: bool,
    pub disconnect_clicked: bool,
    pub hide_clicked: bool,
    pub connect_device_index: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackTone {
    Neutral,
    Pending,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryActionKind {
    ConnectRecommended,
    Refresh,
    Retry,
    Disconnect,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimaryAction {
    pub kind: PrimaryActionKind,
    pub label: String,
    pub enabled: bool,
    pub disabled_reason: Option<&'static str>,
    pub connect_device_index: Option<usize>,
}

impl PrimaryAction {
    fn new(kind: PrimaryActionKind, label: impl Into<String>, enabled: bool) -> Self {
        Self {
            kind,
            label: label.into(),
            enabled,
            disabled_reason: None,
            connect_device_index: None,
        }
    }

    fn connect(index: usize, device_name: &str, enabled: bool) -> Self {
        Self {
            kind: PrimaryActionKind::ConnectRecommended,
            label: format!("Connect {device_name}"),
            enabled,
            disabled_reason: (!enabled)
                .then_some("Preparing audio path. Connect will unlock shortly."),
            connect_device_index: Some(index),
        }
    }

    fn inactive(label: impl Into<String>, reason: &'static str) -> Self {
        Self {
            kind: PrimaryActionKind::None,
            label: label.into(),
            enabled: false,
            disabled_reason: Some(reason),
            connect_device_index: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecommendedDeviceView<'a> {
    pub index: usize,
    pub device: &'a DeviceSummary,
    pub is_recent: bool,
}

pub fn state_accent_token_name(state: SessionState) -> &'static str {
    match state {
        SessionState::Ready | SessionState::Connecting => "link",
        SessionState::Streaming => "success",
        SessionState::BluetoothDisabled
        | SessionState::NoCompatibleDevice
        | SessionState::RecoverableError => "warning",
        SessionState::Unsupported | SessionState::TerminalError => "error",
    }
}

pub fn recommended_device_for(view: &ReceiverView) -> Option<RecommendedDeviceView<'_>> {
    let recommended_id = view.recommended_device_id.as_deref();

    if let Some(device_id) = recommended_id {
        if let Some((index, device)) = view
            .devices
            .iter()
            .enumerate()
            .find(|(_, device)| device.is_paired && device.id == device_id)
        {
            return Some(RecommendedDeviceView {
                index,
                device,
                is_recent: true,
            });
        }
    }

    view.devices
        .iter()
        .enumerate()
        .find(|(_, device)| device.is_paired)
        .map(|(index, device)| RecommendedDeviceView {
            index,
            device,
            is_recent: view.recent_device_name.as_deref() == Some(device.name.as_str()),
        })
}

pub fn primary_action_for(view: &ReceiverView) -> PrimaryAction {
    match view.state {
        SessionState::Streaming => {
            PrimaryAction::new(PrimaryActionKind::Disconnect, "Disconnect", true)
        }
        SessionState::RecoverableError => PrimaryAction::new(
            PrimaryActionKind::Retry,
            "Retry",
            !view.awaiting_playback_confirmation,
        ),
        SessionState::Connecting if view.awaiting_playback_confirmation => {
            PrimaryAction::new(PrimaryActionKind::Disconnect, "Disconnect", true)
        }
        SessionState::Connecting => PrimaryAction::inactive(
            "Connecting...",
            "Connection is in progress. Wait for the current attempt to finish.",
        ),
        SessionState::Ready => {
            if let Some(recommended) = recommended_device_for(view) {
                PrimaryAction::connect(
                    recommended.index,
                    &recommended.device.name,
                    view.connection_actions_enabled,
                )
            } else {
                PrimaryAction::new(PrimaryActionKind::Refresh, "Refresh", true)
            }
        }
        SessionState::Unsupported
        | SessionState::BluetoothDisabled
        | SessionState::NoCompatibleDevice
        | SessionState::TerminalError => {
            PrimaryAction::new(PrimaryActionKind::Refresh, "Refresh", true)
        }
    }
}

pub fn feedback_tone_for(view: &ReceiverView) -> FeedbackTone {
    let status = view.status_text.to_ascii_lowercase();

    if status.contains("failed") || status.contains("error") {
        return FeedbackTone::Error;
    }

    if view.state == SessionState::Connecting
        || status.contains("preparing")
        || status.contains("connecting")
    {
        return FeedbackTone::Pending;
    }

    if matches!(
        view.state,
        SessionState::BluetoothDisabled
            | SessionState::NoCompatibleDevice
            | SessionState::RecoverableError
    ) || status.contains("paused")
        || status.contains("skipped")
        || status.contains("disconnected")
    {
        return FeedbackTone::Warning;
    }

    if view.state == SessionState::Streaming
        || status.contains("streaming")
        || status.contains("connected")
        || status.contains("succeeded")
    {
        return FeedbackTone::Success;
    }

    FeedbackTone::Neutral
}

pub fn uses_console_scroll_area() -> bool {
    false
}

pub fn requires_device_list_scroll(view: &ReceiverView) -> bool {
    view.devices.len() > 1
}

pub fn action_button_count(view: &ReceiverView, tray_active: bool) -> usize {
    let enabled = ActionSet::for_view(view, tray_active);
    [
        enabled.refresh_enabled,
        enabled.retry_enabled,
        enabled.disconnect_enabled,
        enabled.hide_enabled,
    ]
    .len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{DeviceSummary, DiagnosticEntry, DiagnosticSeverity, UserAction};

    fn device(id: &str, name: &str, is_paired: bool) -> DeviceSummary {
        DeviceSummary {
            id: id.to_string(),
            name: name.to_string(),
            is_paired,
        }
    }

    fn base_view(state: SessionState) -> ReceiverView {
        ReceiverView {
            state,
            status_text: String::new(),
            retry_attempts: 0,
            probe_report: None,
            diagnostics: Vec::new(),
            devices: Vec::new(),
            recent_device_name: None,
            recommended_device_id: None,
            connection_actions_enabled: true,
            awaiting_playback_confirmation: false,
        }
    }

    #[test]
    fn recommended_device_prefers_recommended_paired_id() {
        let mut view = base_view(SessionState::Ready);
        view.devices = vec![
            device("pixel", "Pixel 9", true),
            device("galaxy", "Galaxy S24", true),
        ];
        view.recommended_device_id = Some("galaxy".to_string());

        let recommended = recommended_device_for(&view).expect("recommended device should exist");

        assert_eq!(recommended.index, 1);
        assert_eq!(recommended.device.name, "Galaxy S24");
        assert!(recommended.is_recent);
    }

    #[test]
    fn recommended_device_falls_back_to_first_paired_device() {
        let mut view = base_view(SessionState::Ready);
        view.devices = vec![
            device("speaker", "Unknown speaker", false),
            device("pixel", "Pixel 9", true),
        ];

        let recommended = recommended_device_for(&view).expect("paired fallback should exist");

        assert_eq!(recommended.index, 1);
        assert_eq!(recommended.device.name, "Pixel 9");
        assert!(!recommended.is_recent);
    }

    #[test]
    fn recommended_device_never_returns_unpaired_device() {
        let mut view = base_view(SessionState::Ready);
        view.devices = vec![device("speaker", "Unknown speaker", false)];
        view.recommended_device_id = Some("speaker".to_string());

        assert!(recommended_device_for(&view).is_none());
    }

    #[test]
    fn primary_action_connects_recommended_device_when_ready() {
        let mut view = base_view(SessionState::Ready);
        view.devices = vec![device("pixel", "Pixel 9", true)];
        view.recommended_device_id = Some("pixel".to_string());

        let action = primary_action_for(&view);

        assert_eq!(action.kind, PrimaryActionKind::ConnectRecommended);
        assert_eq!(action.connect_device_index, Some(0));
        assert_eq!(action.label, "Connect Pixel 9");
        assert!(action.enabled);
        assert_eq!(action.disabled_reason, None);
    }

    #[test]
    fn primary_action_disables_connect_while_audio_path_is_preparing() {
        let mut view = base_view(SessionState::Ready);
        view.devices = vec![device("pixel", "Pixel 9", true)];
        view.recommended_device_id = Some("pixel".to_string());
        view.connection_actions_enabled = false;

        let action = primary_action_for(&view);

        assert_eq!(action.kind, PrimaryActionKind::ConnectRecommended);
        assert_eq!(action.connect_device_index, Some(0));
        assert!(!action.enabled);
        assert_eq!(
            action.disabled_reason,
            Some("Preparing audio path. Connect will unlock shortly.")
        );
    }

    #[test]
    fn primary_action_disconnects_when_streaming() {
        let view = base_view(SessionState::Streaming);

        let action = primary_action_for(&view);

        assert_eq!(action.kind, PrimaryActionKind::Disconnect);
        assert_eq!(action.label, "Disconnect");
        assert!(action.enabled);
    }

    #[test]
    fn primary_action_retries_recoverable_errors() {
        let view = base_view(SessionState::RecoverableError);

        let action = primary_action_for(&view);

        assert_eq!(action.kind, PrimaryActionKind::Retry);
        assert_eq!(action.label, "Retry");
        assert!(action.enabled);
    }

    #[test]
    fn primary_action_refreshes_when_ready_without_paired_devices() {
        let mut view = base_view(SessionState::Ready);
        view.devices = vec![device("speaker", "Unknown speaker", false)];

        let action = primary_action_for(&view);

        assert_eq!(action.kind, PrimaryActionKind::Refresh);
        assert_eq!(action.label, "Refresh");
        assert!(action.enabled);
    }

    #[test]
    fn feedback_tone_maps_status_text_to_user_feedback() {
        let mut view = base_view(SessionState::Ready);

        view.status_text = "Preparing audio path. Connect will unlock shortly.".to_string();
        assert_eq!(feedback_tone_for(&view), FeedbackTone::Pending);

        view.state = SessionState::Streaming;
        view.status_text = "Streaming from Pixel 9.".to_string();
        assert_eq!(feedback_tone_for(&view), FeedbackTone::Success);

        view.state = SessionState::RecoverableError;
        view.status_text = "Connection failed: remote audio path closed.".to_string();
        assert_eq!(feedback_tone_for(&view), FeedbackTone::Error);

        view.state = SessionState::Ready;
        view.status_text = "Audio session disconnected. Returned to retry-ready state.".to_string();
        assert_eq!(feedback_tone_for(&view), FeedbackTone::Warning);
    }

    #[test]
    fn pending_view_has_no_user_confirmation_action() {
        let mut view = base_view(SessionState::Connecting);
        view.awaiting_playback_confirmation = true;

        let actions = ActionSet::for_view(&view, false);

        assert!(!actions.retry_enabled);
        assert!(actions.disconnect_enabled);
    }

    #[test]
    fn console_body_does_not_scroll_when_multiple_devices_are_visible() {
        let mut view = base_view(SessionState::Ready);
        view.status_text = "Probe complete: 2 candidate device(s).".to_string();
        view.devices = vec![
            device("device-1", "Pixel 9", true),
            device("device-2", "Galaxy S24", true),
        ];

        assert!(!uses_console_scroll_area());
        assert!(requires_device_list_scroll(&view));
    }

    #[test]
    fn diagnostics_do_not_enable_device_list_scrolling_on_their_own() {
        let mut view = base_view(SessionState::Ready);
        view.diagnostics.push(DiagnosticEntry {
            severity: DiagnosticSeverity::Warning,
            title: "Warning".to_string(),
            detail: "Something happened.".to_string(),
            action: UserAction::Retry,
        });

        assert!(!requires_device_list_scroll(&view));
    }

    #[test]
    fn pending_view_does_not_add_a_fourth_confirmation_button() {
        let mut view = base_view(SessionState::Connecting);
        view.awaiting_playback_confirmation = true;

        assert_eq!(action_button_count(&view, false), 4);
    }
}
