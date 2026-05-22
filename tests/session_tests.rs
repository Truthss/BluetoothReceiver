#![allow(dead_code)]

#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[path = "../src/domain.rs"]
mod domain;
#[path = "../src/probe.rs"]
mod probe;
#[path = "../src/session.rs"]
mod session;

use bluetooth::BluetoothAvailability;
use domain::{CompatibilityIssue, SessionState};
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
    assert_eq!(
        report.issues,
        vec![CompatibilityIssue::BluetoothAdapterMissing]
    );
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
fn probe_marks_no_compatible_device_when_candidate_count_is_zero() {
    let report = evaluate_probe_inputs(ProbeInputs {
        windows_build_supported: true,
        bluetooth_adapter_present: true,
        bluetooth_enabled: true,
        audio_api_available: true,
        candidate_count: 0,
    });

    assert_eq!(report.state, SessionState::NoCompatibleDevice);
    assert_eq!(report.issues, vec![CompatibilityIssue::NoCandidateDevices]);
    assert_eq!(report.candidate_count, 0);
}

#[test]
fn probe_marks_bluetooth_disabled_when_radio_off() {
    let report = evaluate_probe_inputs(ProbeInputs {
        windows_build_supported: true,
        bluetooth_adapter_present: true,
        bluetooth_enabled: false,
        audio_api_available: true,
        candidate_count: 1,
    });

    assert_eq!(report.state, SessionState::BluetoothDisabled);
    assert_eq!(report.issues, vec![CompatibilityIssue::BluetoothDisabled]);
}

#[test]
fn windows_build_parser_accepts_19041_and_rejects_18363() {
    assert!(probe::windows_build_is_supported(
        &(19041u64 << 16).to_string()
    ));
    assert!(!probe::windows_build_is_supported(
        &(18363u64 << 16).to_string()
    ));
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

    assert!(
        !report
            .issues
            .contains(&CompatibilityIssue::NoCandidateDevices)
    );
}

#[test]
fn select_device_moves_ready_session_into_connecting() {
    let mut session = PrototypeSession::new();
    session.set_ready_devices(vec![domain::DeviceSummary {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
        is_paired: true,
    }]);

    let connected = session.begin_connect("device-1");

    assert!(connected);
    assert_eq!(session.state(), SessionState::Connecting);
}

#[test]
fn begin_connect_rejects_unknown_or_unpaired_devices() {
    let mut session = PrototypeSession::new();
    let connected_while_unsupported = session.begin_connect("device-1");
    assert!(!connected_while_unsupported);
    assert_eq!(session.state(), SessionState::Unsupported);

    session.set_ready_devices(vec![
        domain::DeviceSummary {
            id: "device-1".to_string(),
            name: "Pixel 9".to_string(),
            is_paired: true,
        },
        domain::DeviceSummary {
            id: "device-2".to_string(),
            name: "Speaker".to_string(),
            is_paired: false,
        },
    ]);

    let connected_unknown = session.begin_connect("unknown-device");
    assert!(!connected_unknown);
    assert_eq!(session.state(), SessionState::Ready);

    let connected_unpaired = session.begin_connect("device-2");
    assert!(!connected_unpaired);
    assert_eq!(session.state(), SessionState::Ready);
}

#[test]
fn mark_disconnected_returns_to_ready_or_no_compatible_device_based_on_devices() {
    let mut ready_session = PrototypeSession::new();
    ready_session.set_ready_devices(vec![domain::DeviceSummary {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
        is_paired: true,
    }]);
    assert!(ready_session.begin_connect("device-1"));
    ready_session.mark_disconnected();
    assert_eq!(ready_session.state(), SessionState::Ready);

    let mut no_compatible_session = PrototypeSession::new();
    no_compatible_session.set_ready_devices(vec![domain::DeviceSummary {
        id: "device-2".to_string(),
        name: "Speaker".to_string(),
        is_paired: false,
    }]);
    no_compatible_session.mark_disconnected();
    assert_eq!(
        no_compatible_session.state(),
        SessionState::NoCompatibleDevice
    );
}

#[test]
fn recoverable_error_falls_back_to_ready_and_allows_retry_connect() {
    let mut session = PrototypeSession::new();
    session.set_ready_devices(vec![domain::DeviceSummary {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
        is_paired: true,
    }]);

    assert!(session.begin_connect("device-1"));
    session.mark_recoverable_error();
    assert_eq!(session.state(), SessionState::Ready);

    let retry_connected = session.begin_connect("device-1");
    assert!(retry_connected);
    assert_eq!(session.state(), SessionState::Connecting);
}
