#[path = "../src/domain.rs"]
mod domain;
#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[path = "../src/probe.rs"]
mod probe;

use domain::{CompatibilityIssue, SessionState};
use probe::{ProbeInputs, evaluate_probe_inputs};

#[test]
fn probe_marks_unsupported_when_bluetooth_is_missing() {
    let report = evaluate_probe_inputs(ProbeInputs {
        windows_build_supported: true,
        bluetooth_adapter_present: false,
        bluetooth_enabled: false,
        audio_api_available: true,
        candidate_count: 0,
    });

    assert_eq!(report.state, SessionState::Unsupported);
    assert_eq!(report.issues, vec![CompatibilityIssue::BluetoothAdapterMissing]);
}

#[test]
fn probe_marks_ready_when_all_requirements_pass() {
    let report = evaluate_probe_inputs(ProbeInputs {
        windows_build_supported: true,
        bluetooth_adapter_present: true,
        bluetooth_enabled: true,
        audio_api_available: true,
        candidate_count: 1,
    });

    assert_eq!(report.state, SessionState::Ready);
    assert!(report.issues.is_empty());
}

#[test]
fn probe_marks_needs_pairing_when_bluetooth_is_disabled() {
    let report = evaluate_probe_inputs(ProbeInputs {
        windows_build_supported: true,
        bluetooth_adapter_present: true,
        bluetooth_enabled: false,
        audio_api_available: true,
        candidate_count: 1,
    });

    assert_eq!(report.state, SessionState::NeedsPairing);
    assert_eq!(report.issues, vec![CompatibilityIssue::BluetoothDisabled]);
}

#[test]
fn windows_build_parser_accepts_19041_and_rejects_18363() {
    assert!(probe::windows_build_is_supported(&(19041u64 << 16).to_string()));
    assert!(!probe::windows_build_is_supported(&(18363u64 << 16).to_string()));
}
