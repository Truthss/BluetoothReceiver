#[path = "../src/domain.rs"]
mod domain;
#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[path = "../src/probe.rs"]
mod probe;
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/session.rs"]
mod session;

use domain::{CompatibilityIssue, SessionState};
use bluetooth::BluetoothAvailability;
use probe::{ProbeInputs, evaluate_probe_inputs};
use session::PrototypeSession;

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

#[test]
fn bluetooth_availability_reports_disabled_state() {
    let availability = BluetoothAvailability {
        adapter_present: true,
        bluetooth_enabled: false,
    };

    assert!(availability.adapter_present);
    assert!(!availability.bluetooth_enabled);
}

#[test]
fn device_summary_keeps_pairing_information() {
    let device = crate::domain::DeviceSummary {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
        is_paired: true,
    };

    assert_eq!(device.name, "Pixel 9");
    assert!(device.is_paired);
}

#[test]
fn unsupported_windows_does_not_report_no_candidate_devices() {
    let report = evaluate_probe_inputs(ProbeInputs {
        windows_build_supported: false,
        bluetooth_adapter_present: true,
        bluetooth_enabled: true,
        audio_api_available: true,
        candidate_count: 0,
    });

    assert!(!report.issues.contains(&CompatibilityIssue::NoCandidateDevices));
}

#[test]
fn select_device_moves_ready_session_into_connecting() {
    let mut session = PrototypeSession::new();
    session.set_ready_devices(vec![domain::DeviceSummary {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
        is_paired: true,
    }]);

    session.begin_connect("device-1");

    assert_eq!(session.state(), SessionState::Connecting);
}
