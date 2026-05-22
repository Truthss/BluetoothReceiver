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

pub fn run_startup_probe() -> Result<(ProbeReport, Vec<DeviceSummary>), PrototypeError> {
    let windows_build_supported = query_windows_build_supported()?;
    let bluetooth = query_bluetooth_availability()?;
    let audio_api_available = audio_playback_api_available();
    let devices = if should_discover_candidates(
        windows_build_supported,
        bluetooth.adapter_present,
        bluetooth.bluetooth_enabled,
        audio_api_available,
    ) {
        discover_audio_candidates()?
    } else {
        Vec::new()
    };

    let candidate_count = devices.len();
    let report = evaluate_probe_inputs(ProbeInputs {
        windows_build_supported,
        bluetooth_adapter_present: bluetooth.adapter_present,
        bluetooth_enabled: bluetooth.bluetooth_enabled,
        audio_api_available,
        candidate_count,
    });

    info!(
        windows_build_supported,
        bluetooth_adapter_present = bluetooth.adapter_present,
        bluetooth_enabled = bluetooth.bluetooth_enabled,
        audio_api_available,
        candidate_count,
        state = report.state.label(),
        issue_count = report.issues.len(),
        "startup probe evaluated"
    );

    Ok((report, devices))
}

#[cfg(test)]
mod tests {
    use super::should_discover_candidates;

    #[test]
    fn discovery_requires_all_compatibility_gates() {
        assert!(!should_discover_candidates(false, true, true, true));
        assert!(!should_discover_candidates(true, false, true, true));
        assert!(!should_discover_candidates(true, true, false, true));
        assert!(!should_discover_candidates(true, true, true, false));
        assert!(should_discover_candidates(true, true, true, true));
    }
}
