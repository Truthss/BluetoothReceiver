#[path = "../src/domain.rs"]
mod domain;

use domain::{CompatibilityIssue, SessionState};

#[test]
fn session_state_labels_are_stable() {
    assert_eq!(SessionState::Unsupported.label(), "Unsupported");
    assert_eq!(SessionState::NeedsPairing.label(), "Needs Pairing");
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
        CompatibilityIssue::PortableRuntimeUnsupported.message(),
        "Required Windows runtime capability is unavailable in portable mode."
    );
}
