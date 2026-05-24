use tracing::info;
use windows::System::Profile::AnalyticsInfo;

use crate::bluetooth::{
    audio_playback_api_available, discover_audio_candidates, query_bluetooth_availability,
};
use crate::diagnostics::PrototypeError;
use crate::domain::{CompatibilityIssue, DeviceSummary, ProbeReport, SessionState};

#[derive(Debug, Clone, Copy)]
pub struct ProbeInputs {
    pub windows_build_supported: bool,
    pub bluetooth_adapter_present: bool,
    pub bluetooth_enabled: bool,
    pub audio_api_available: bool,
    pub candidate_count: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct CompatibilityProbeInputs {
    pub windows_build_supported: bool,
    pub bluetooth_adapter_present: bool,
    pub bluetooth_enabled: bool,
    pub audio_api_available: bool,
}

fn bluetooth_is_available(inputs: ProbeInputs) -> bool {
    inputs.bluetooth_adapter_present && inputs.bluetooth_enabled
}

fn should_discover_candidates(
    windows_build_supported: bool,
    bluetooth_adapter_present: bool,
    bluetooth_enabled: bool,
    audio_api_available: bool,
) -> bool {
    windows_build_supported && bluetooth_adapter_present && bluetooth_enabled && audio_api_available
}

pub fn windows_build_is_supported(device_family_version: &str) -> bool {
    let Ok(raw) = device_family_version.parse::<u64>() else {
        return false;
    };

    let build = ((raw >> 16) & 0xFFFF) as u32;
    build >= 19041
}

pub fn query_windows_build_supported() -> Result<bool, PrototypeError> {
    let version_info = AnalyticsInfo::VersionInfo().map_err(|err| {
        PrototypeError::WinRt(format!("AnalyticsInfo::VersionInfo failed: {err}"))
    })?;
    let version = version_info.DeviceFamilyVersion().map_err(|err| {
        PrototypeError::WinRt(format!(
            "AnalyticsVersionInfo::DeviceFamilyVersion failed: {err}"
        ))
    })?;

    Ok(windows_build_is_supported(&version.to_string()))
}

pub fn evaluate_probe_inputs(inputs: ProbeInputs) -> ProbeReport {
    let mut issues = Vec::new();

    if !inputs.windows_build_supported {
        issues.push(CompatibilityIssue::WindowsVersionTooOld);
    }
    if !inputs.bluetooth_adapter_present {
        issues.push(CompatibilityIssue::BluetoothAdapterMissing);
    }
    if inputs.bluetooth_adapter_present && !inputs.bluetooth_enabled {
        issues.push(CompatibilityIssue::BluetoothDisabled);
    }
    if !inputs.audio_api_available {
        issues.push(CompatibilityIssue::PortableRuntimeUnsupported);
    }
    if inputs.windows_build_supported
        && bluetooth_is_available(inputs)
        && inputs.audio_api_available
        && inputs.candidate_count == 0
    {
        issues.push(CompatibilityIssue::NoCandidateDevices);
    }

    let state = if issues.iter().any(|issue| {
        matches!(
            issue,
            CompatibilityIssue::WindowsVersionTooOld
                | CompatibilityIssue::BluetoothAdapterMissing
                | CompatibilityIssue::PortableRuntimeUnsupported
        )
    }) {
        SessionState::Unsupported
    } else if issues.contains(&CompatibilityIssue::BluetoothDisabled) {
        SessionState::BluetoothDisabled
    } else if issues.contains(&CompatibilityIssue::NoCandidateDevices) {
        SessionState::NoCompatibleDevice
    } else {
        SessionState::Ready
    };

    ProbeReport {
        state,
        issues,
        bluetooth_available: bluetooth_is_available(inputs),
        candidate_count: inputs.candidate_count,
    }
}

pub fn evaluate_compatibility_probe_inputs(inputs: CompatibilityProbeInputs) -> ProbeReport {
    let mut issues = Vec::new();

    if !inputs.windows_build_supported {
        issues.push(CompatibilityIssue::WindowsVersionTooOld);
    }
    if !inputs.bluetooth_adapter_present {
        issues.push(CompatibilityIssue::BluetoothAdapterMissing);
    }
    if inputs.bluetooth_adapter_present && !inputs.bluetooth_enabled {
        issues.push(CompatibilityIssue::BluetoothDisabled);
    }
    if !inputs.audio_api_available {
        issues.push(CompatibilityIssue::PortableRuntimeUnsupported);
    }

    let state = if issues.iter().any(|issue| {
        matches!(
            issue,
            CompatibilityIssue::WindowsVersionTooOld
                | CompatibilityIssue::BluetoothAdapterMissing
                | CompatibilityIssue::PortableRuntimeUnsupported
        )
    }) {
        SessionState::Unsupported
    } else if issues.contains(&CompatibilityIssue::BluetoothDisabled) {
        SessionState::BluetoothDisabled
    } else {
        SessionState::Ready
    };

    ProbeReport {
        state,
        issues,
        bluetooth_available: inputs.bluetooth_adapter_present && inputs.bluetooth_enabled,
        candidate_count: 0,
    }
}

pub fn can_discover_candidates_from_report(report: &ProbeReport) -> bool {
    report.state == SessionState::Ready && report.bluetooth_available
}

pub fn finalize_probe_report(report: ProbeReport, devices: &[DeviceSummary]) -> ProbeReport {
    let mut finalized = report;
    finalized.candidate_count = devices.len();

    if finalized.state == SessionState::Ready && devices.is_empty() {
        if !finalized
            .issues
            .contains(&CompatibilityIssue::NoCandidateDevices)
        {
            finalized
                .issues
                .push(CompatibilityIssue::NoCandidateDevices);
        }
        finalized.state = SessionState::NoCompatibleDevice;
    } else {
        finalized
            .issues
            .retain(|issue| *issue != CompatibilityIssue::NoCandidateDevices);
    }

    finalized
}

pub fn run_compatibility_probe() -> Result<ProbeReport, PrototypeError> {
    let windows_build_supported = query_windows_build_supported()?;
    let bluetooth = query_bluetooth_availability()?;
    let audio_api_available = audio_playback_api_available();
    let report = evaluate_compatibility_probe_inputs(CompatibilityProbeInputs {
        windows_build_supported,
        bluetooth_adapter_present: bluetooth.adapter_present,
        bluetooth_enabled: bluetooth.bluetooth_enabled,
        audio_api_available,
    });

    info!(
        windows_build_supported,
        bluetooth_adapter_present = bluetooth.adapter_present,
        bluetooth_enabled = bluetooth.bluetooth_enabled,
        audio_api_available,
        state = report.state.label(),
        issue_count = report.issues.len(),
        "compatibility probe evaluated"
    );

    Ok(report)
}

pub fn discover_startup_candidates() -> Result<Vec<DeviceSummary>, PrototypeError> {
    discover_audio_candidates()
}

pub fn run_startup_probe() -> Result<(ProbeReport, Vec<DeviceSummary>), PrototypeError> {
    let report = run_compatibility_probe()?;
    let devices = if can_discover_candidates_from_report(&report) {
        discover_startup_candidates()?
    } else {
        Vec::new()
    };
    let report = finalize_probe_report(report, &devices);

    info!(
        candidate_count = devices.len(),
        state = report.state.label(),
        issue_count = report.issues.len(),
        "startup probe evaluated"
    );

    Ok((report, devices))
}

#[cfg(test)]
mod tests {
    use super::{
        CompatibilityProbeInputs, can_discover_candidates_from_report,
        evaluate_compatibility_probe_inputs, finalize_probe_report, should_discover_candidates,
    };
    use crate::domain::{CompatibilityIssue, DeviceSummary, ProbeReport, SessionState};

    #[test]
    fn discovery_requires_all_compatibility_gates() {
        assert!(!should_discover_candidates(false, true, true, true));
        assert!(!should_discover_candidates(true, false, true, true));
        assert!(!should_discover_candidates(true, true, false, true));
        assert!(!should_discover_candidates(true, true, true, false));
        assert!(should_discover_candidates(true, true, true, true));
    }

    #[test]
    fn compatibility_probe_ready_state_does_not_require_candidate_discovery() {
        let report = evaluate_compatibility_probe_inputs(CompatibilityProbeInputs {
            windows_build_supported: true,
            bluetooth_adapter_present: true,
            bluetooth_enabled: true,
            audio_api_available: true,
        });

        assert_eq!(report.state, SessionState::Ready);
        assert_eq!(report.candidate_count, 0);
        assert!(report.issues.is_empty());
        assert!(can_discover_candidates_from_report(&report));
    }

    #[test]
    fn finalize_probe_report_marks_no_compatible_device_when_ready_report_has_no_devices() {
        let report = ProbeReport {
            state: SessionState::Ready,
            issues: Vec::new(),
            bluetooth_available: true,
            candidate_count: 0,
        };

        let finalized = finalize_probe_report(report, &[]);

        assert_eq!(finalized.state, SessionState::NoCompatibleDevice);
        assert_eq!(finalized.candidate_count, 0);
        assert_eq!(
            finalized.issues,
            vec![CompatibilityIssue::NoCandidateDevices]
        );
    }

    #[test]
    fn finalize_probe_report_keeps_ready_state_when_devices_are_present() {
        let report = ProbeReport {
            state: SessionState::Ready,
            issues: Vec::new(),
            bluetooth_available: true,
            candidate_count: 0,
        };
        let devices = vec![DeviceSummary {
            id: "device-1".to_string(),
            name: "Pixel 9".to_string(),
            is_paired: true,
        }];

        let finalized = finalize_probe_report(report, &devices);

        assert_eq!(finalized.state, SessionState::Ready);
        assert_eq!(finalized.candidate_count, 1);
        assert!(finalized.issues.is_empty());
    }
}
