#![allow(dead_code)]

#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[path = "../src/domain.rs"]
mod domain;

use diagnostics::{PrototypeError, render_issue_list};
use domain::{CompatibilityIssue, SessionState};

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
        crate::domain::CompatibilityIssue::ConnectionFailed.message(),
        "Remote audio connection failed. Re-pair and retry."
    );
}
