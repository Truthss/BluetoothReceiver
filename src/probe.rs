use windows::System::Profile::AnalyticsInfo;

use crate::diagnostics::PrototypeError;
use crate::domain::{CompatibilityIssue, ProbeReport, SessionState};

#[derive(Debug, Clone, Copy)]
pub struct ProbeInputs {
    pub windows_build_supported: bool,
    pub bluetooth_adapter_present: bool,
    pub bluetooth_enabled: bool,
    pub audio_api_available: bool,
    pub candidate_count: usize,
}

fn bluetooth_is_available(inputs: ProbeInputs) -> bool {
    inputs.bluetooth_adapter_present && inputs.bluetooth_enabled
}

pub fn windows_build_is_supported(device_family_version: &str) -> bool {
    let Ok(raw) = device_family_version.parse::<u64>() else {
        return false;
    };

    let build = ((raw >> 16) & 0xFFFF) as u32;
    build >= 19041
}

pub fn query_windows_build_supported() -> Result<bool, PrototypeError> {
    let version_info = AnalyticsInfo::VersionInfo()
        .map_err(|err| PrototypeError::WinRt(format!("AnalyticsInfo::VersionInfo failed: {err}")))?;
    let version = version_info
        .DeviceFamilyVersion()
        .map_err(|err| PrototypeError::WinRt(format!("AnalyticsVersionInfo::DeviceFamilyVersion failed: {err}")))?;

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
    if bluetooth_is_available(inputs) && inputs.audio_api_available && inputs.candidate_count == 0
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
    } else if issues.contains(&CompatibilityIssue::NoCandidateDevices)
        || issues.contains(&CompatibilityIssue::BluetoothDisabled)
    {
        SessionState::NeedsPairing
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
