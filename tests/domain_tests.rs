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
#[path = "../src/ui.rs"]
mod ui;

use diagnostics::{PrototypeError, diagnostic_for_issue, render_diagnostics, render_issue_list};
use domain::{
    CompatibilityIssue, ConnectionAttempt, DiagnosticEntry, DiagnosticSeverity, RetryDecision,
    RetryPolicy, SessionState, UserAction,
};
use ui::components::{ActionSet, state_accent_token_name};
use ui::copy::{device_marker_label, primary_action_label, state_tone_label};
use ui::theme::UiTheme;

#[test]
fn session_state_labels_are_stable() {
    assert_eq!(SessionState::Unsupported.label(), "Unsupported");
    assert_eq!(
        SessionState::BluetoothDisabled.label(),
        "Bluetooth Disabled"
    );
    assert_eq!(
        SessionState::NoCompatibleDevice.label(),
        "No Compatible Device"
    );
    assert_eq!(SessionState::Ready.label(), "Ready");
    assert_eq!(SessionState::Connecting.label(), "Connecting");
    assert_eq!(SessionState::Streaming.label(), "Streaming");
    assert_eq!(SessionState::RecoverableError.label(), "Recoverable Error");
    assert_eq!(SessionState::TerminalError.label(), "Terminal Error");
}

#[test]
fn compatibility_issue_messages_are_user_facing() {
    assert_eq!(
        CompatibilityIssue::WindowsVersionTooOld.message(),
        "Windows version too old for remote Bluetooth audio playback."
    );
    assert_eq!(
        CompatibilityIssue::BluetoothDisabled.message(),
        "Bluetooth adapter is present but disabled."
    );
    assert_eq!(
        CompatibilityIssue::NoCandidateDevices.message(),
        "No compatible paired Bluetooth audio device found."
    );
    assert_eq!(
        CompatibilityIssue::PortableRuntimeUnsupported.message(),
        "Required Windows runtime capability is unavailable in portable mode."
    );
}

#[test]
fn render_issue_list_formats_multiple_lines() {
    let rendered = render_issue_list(&[
        CompatibilityIssue::BluetoothAdapterMissing,
        CompatibilityIssue::PortableRuntimeUnsupported,
    ]);

    assert_eq!(
        rendered,
        "- No Bluetooth adapter detected.\n- Required Windows runtime capability is unavailable in portable mode."
    );
}

#[test]
fn prototype_error_compatibility_is_user_facing() {
    let err = PrototypeError::Compatibility(CompatibilityIssue::BluetoothAdapterMissing);
    assert_eq!(
        err.to_string(),
        "Compatibility issue: No Bluetooth adapter detected."
    );
}

#[test]
fn connection_failed_issue_has_expected_message() {
    assert_eq!(
        CompatibilityIssue::ConnectionFailed.message(),
        "Remote audio connection failed. Re-pair and retry."
    );
}

#[test]
fn retry_policy_allows_three_attempts_for_recoverable_connection_failures() {
    let policy = RetryPolicy::default();

    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 0,
            last_issue: Some(CompatibilityIssue::ConnectionFailed),
        }),
        RetryDecision::RetryNow
    );
    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 2,
            last_issue: Some(CompatibilityIssue::ConnectionFailed),
        }),
        RetryDecision::RetryNow
    );
    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 3,
            last_issue: Some(CompatibilityIssue::ConnectionFailed),
        }),
        RetryDecision::AskUserRecovery(UserAction::RepairDevice)
    );
}

#[test]
fn retry_policy_blocks_terminal_compatibility_failures() {
    let policy = RetryPolicy::default();

    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 0,
            last_issue: Some(CompatibilityIssue::WindowsVersionTooOld),
        }),
        RetryDecision::Blocked(UserAction::CheckWindowsVersion)
    );
    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 0,
            last_issue: Some(CompatibilityIssue::PortableRuntimeUnsupported),
        }),
        RetryDecision::Blocked(UserAction::UsePackagedBuild)
    );
}

#[test]
fn retry_policy_maps_remaining_compatibility_issues() {
    let policy = RetryPolicy::default();

    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 0,
            last_issue: Some(CompatibilityIssue::BluetoothAdapterMissing),
        }),
        RetryDecision::Blocked(UserAction::PlugInBluetoothAdapter)
    );
    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 0,
            last_issue: Some(CompatibilityIssue::BluetoothDisabled),
        }),
        RetryDecision::AskUserRecovery(UserAction::TurnBluetoothOn)
    );
    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 0,
            last_issue: Some(CompatibilityIssue::NoCandidateDevices),
        }),
        RetryDecision::AskUserRecovery(UserAction::OpenWindowsBluetoothSettings)
    );
}

#[test]
fn retry_policy_retry_count_boundaries_are_explicit() {
    let policy = RetryPolicy::default();

    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 0,
            last_issue: Some(CompatibilityIssue::ConnectionFailed),
        }),
        RetryDecision::RetryNow
    );
    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 1,
            last_issue: Some(CompatibilityIssue::ConnectionFailed),
        }),
        RetryDecision::RetryNow
    );
    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 2,
            last_issue: Some(CompatibilityIssue::ConnectionFailed),
        }),
        RetryDecision::RetryNow
    );
    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 3,
            last_issue: Some(CompatibilityIssue::ConnectionFailed),
        }),
        RetryDecision::AskUserRecovery(UserAction::RepairDevice)
    );
    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 4,
            last_issue: Some(CompatibilityIssue::ConnectionFailed),
        }),
        RetryDecision::AskUserRecovery(UserAction::RepairDevice)
    );
}

#[test]
fn retry_policy_none_issue_matches_connection_failed_behavior() {
    let policy = RetryPolicy::default();

    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 2,
            last_issue: None,
        }),
        RetryDecision::RetryNow
    );
    assert_eq!(
        policy.decide(ConnectionAttempt {
            consecutive_failures: 3,
            last_issue: None,
        }),
        RetryDecision::AskUserRecovery(UserAction::RepairDevice)
    );
}

#[test]
fn diagnostic_labels_are_stable_for_all_severities_and_actions() {
    let entry = DiagnosticEntry {
        severity: DiagnosticSeverity::Warning,
        title: "Bluetooth is off".to_string(),
        detail: "Turn Bluetooth on in Windows settings, then refresh.".to_string(),
        action: UserAction::TurnBluetoothOn,
    };

    assert_eq!(entry.severity.label(), "Warning");
    assert_eq!(entry.action.label(), "Turn Bluetooth On");
    assert_eq!(DiagnosticSeverity::Info.label(), "Info");
    assert_eq!(DiagnosticSeverity::Warning.label(), "Warning");
    assert_eq!(DiagnosticSeverity::Error.label(), "Error");
    assert_eq!(UserAction::None.label(), "No Action");
    assert_eq!(UserAction::Retry.label(), "Retry");
    assert_eq!(UserAction::TurnBluetoothOn.label(), "Turn Bluetooth On");
    assert_eq!(
        UserAction::OpenWindowsBluetoothSettings.label(),
        "Open Windows Bluetooth Settings"
    );
    assert_eq!(UserAction::RepairDevice.label(), "Remove And Pair Again");
    assert_eq!(
        UserAction::CheckWindowsVersion.label(),
        "Check Windows Version"
    );
    assert_eq!(
        UserAction::PlugInBluetoothAdapter.label(),
        "Plug In Bluetooth Adapter"
    );
    assert_eq!(UserAction::UsePackagedBuild.label(), "Use Packaged Build");
}

#[test]
fn diagnostic_for_issue_maps_all_compatibility_issues_with_exact_contract() {
    let cases = [
        (
            CompatibilityIssue::WindowsVersionTooOld,
            DiagnosticEntry {
                severity: DiagnosticSeverity::Error,
                title: "Windows version is too old".to_string(),
                detail:
                    "Remote Bluetooth audio playback requires Windows 10 version 2004 or newer."
                        .to_string(),
                action: UserAction::CheckWindowsVersion,
            },
        ),
        (
            CompatibilityIssue::BluetoothAdapterMissing,
            DiagnosticEntry {
                severity: DiagnosticSeverity::Error,
                title: "No Bluetooth adapter was found".to_string(),
                detail: "Connect or enable a Bluetooth adapter, then refresh the environment."
                    .to_string(),
                action: UserAction::PlugInBluetoothAdapter,
            },
        ),
        (
            CompatibilityIssue::BluetoothDisabled,
            DiagnosticEntry {
                severity: DiagnosticSeverity::Warning,
                title: "Bluetooth is turned off".to_string(),
                detail: "Turn Bluetooth on in Windows settings, then refresh the device list."
                    .to_string(),
                action: UserAction::TurnBluetoothOn,
            },
        ),
        (
            CompatibilityIssue::NoCandidateDevices,
            DiagnosticEntry {
                severity: DiagnosticSeverity::Warning,
                title: "No paired phone was found".to_string(),
                detail: "Pair the Android phone in Windows Bluetooth settings, then refresh."
                    .to_string(),
                action: UserAction::OpenWindowsBluetoothSettings,
            },
        ),
        (
            CompatibilityIssue::PortableRuntimeUnsupported,
            DiagnosticEntry {
                severity: DiagnosticSeverity::Error,
                title: "Portable mode cannot access the required Windows API".to_string(),
                detail: "This PC requires a packaged build or a reduced receiving-assistant mode."
                    .to_string(),
                action: UserAction::UsePackagedBuild,
            },
        ),
        (
            CompatibilityIssue::ConnectionFailed,
            DiagnosticEntry {
                severity: DiagnosticSeverity::Warning,
                title: "Connection failed".to_string(),
                detail:
                    "Remove the phone from Windows Bluetooth settings, pair it again, then retry."
                        .to_string(),
                action: UserAction::RepairDevice,
            },
        ),
    ];

    for (issue, expected) in cases {
        let entry = diagnostic_for_issue(issue);
        assert_eq!(entry, expected);
    }
}

#[test]
fn rendered_diagnostics_are_readable_without_debug_names() {
    let rendered = render_diagnostics(&[
        diagnostic_for_issue(CompatibilityIssue::BluetoothDisabled),
        diagnostic_for_issue(CompatibilityIssue::ConnectionFailed),
    ]);

    assert_eq!(
        rendered,
        "[Warning] Bluetooth is turned off\nTurn Bluetooth on in Windows settings, then refresh the device list.\nAction: Turn Bluetooth On\n\n[Warning] Connection failed\nRemove the phone from Windows Bluetooth settings, pair it again, then retry.\nAction: Remove And Pair Again"
    );
}

#[test]
fn ui_copy_maps_session_state_to_stable_tone_labels() {
    assert_eq!(state_tone_label(SessionState::Unsupported), "Blocked");
    assert_eq!(
        state_tone_label(SessionState::BluetoothDisabled),
        "Action needed"
    );
    assert_eq!(
        state_tone_label(SessionState::NoCompatibleDevice),
        "Action needed"
    );
    assert_eq!(state_tone_label(SessionState::Ready), "Ready");
    assert_eq!(state_tone_label(SessionState::Connecting), "Connecting");
    assert_eq!(state_tone_label(SessionState::Streaming), "Live");
    assert_eq!(
        state_tone_label(SessionState::RecoverableError),
        "Recoverable"
    );
    assert_eq!(state_tone_label(SessionState::TerminalError), "Blocked");
}

#[test]
fn ui_copy_uses_readable_device_marker_labels() {
    assert_eq!(device_marker_label(true, true), "Recent");
    assert_eq!(device_marker_label(false, true), "Paired");
    assert_eq!(device_marker_label(false, false), "Not paired");
}

#[test]
fn ui_copy_uses_current_primary_action_labels() {
    assert_eq!(primary_action_label(SessionState::Ready), "Refresh");
    assert_eq!(primary_action_label(SessionState::Streaming), "Disconnect");
    assert_eq!(
        primary_action_label(SessionState::RecoverableError),
        "Retry"
    );
}

#[test]
fn ui_theme_matches_design_surface_tokens() {
    let theme = UiTheme::vercel_console();

    assert_eq!(theme.ink.to_hex(), "#171717");
    assert_eq!(theme.canvas.to_hex(), "#ffffff");
    assert_eq!(theme.canvas_soft.to_hex(), "#fafafa");
    assert_eq!(theme.hairline.to_hex(), "#ebebeb");
    assert_eq!(theme.body.to_hex(), "#4d4d4d");
    assert_eq!(theme.mute.to_hex(), "#888888");
}

#[test]
fn ui_theme_uses_design_gradient_stops() {
    let theme = UiTheme::vercel_console();

    assert_eq!(theme.gradient_develop_start.to_hex(), "#007cf0");
    assert_eq!(theme.gradient_develop_end.to_hex(), "#00dfd8");
    assert_eq!(theme.gradient_preview_start.to_hex(), "#7928ca");
    assert_eq!(theme.gradient_preview_end.to_hex(), "#ff0080");
    assert_eq!(theme.gradient_ship_start.to_hex(), "#ff4d4d");
    assert_eq!(theme.gradient_ship_end.to_hex(), "#f9cb28");
}

#[test]
fn ui_component_action_set_tracks_enabled_controls() {
    assert_eq!(
        ActionSet::for_state(SessionState::Ready, true),
        ActionSet {
            refresh_enabled: true,
            retry_enabled: true,
            disconnect_enabled: false,
            hide_enabled: true,
        }
    );
    assert_eq!(
        ActionSet::for_state(SessionState::Streaming, false),
        ActionSet {
            refresh_enabled: true,
            retry_enabled: true,
            disconnect_enabled: true,
            hide_enabled: false,
        }
    );
}

#[test]
fn ui_component_state_accent_names_are_stable() {
    assert_eq!(state_accent_token_name(SessionState::Ready), "link");
    assert_eq!(state_accent_token_name(SessionState::Streaming), "success");
    assert_eq!(
        state_accent_token_name(SessionState::BluetoothDisabled),
        "warning"
    );
    assert_eq!(state_accent_token_name(SessionState::Unsupported), "error");
}
