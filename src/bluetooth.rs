use std::collections::HashSet;

use windows::Devices::Bluetooth::{BluetoothAdapter, BluetoothDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Radios::RadioState;
use windows::Media::Audio::AudioPlaybackConnection;
use windows::core::Error as WinError;

use crate::diagnostics::PrototypeError;
use crate::domain::DeviceSummary;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BluetoothAvailability {
    pub adapter_present: bool,
    pub bluetooth_enabled: bool,
}

fn radio_state_is_enabled(state: RadioState) -> bool {
    state == RadioState::On
}

fn map_default_adapter_error(
    err: WinError,
    context: &str,
) -> Result<BluetoothAvailability, PrototypeError> {
    if err == WinError::empty() {
        return Ok(BluetoothAvailability {
            adapter_present: false,
            bluetooth_enabled: false,
        });
    }

    Err(PrototypeError::WinRt(format!("{context}: {err}")))
}

pub fn query_bluetooth_availability() -> Result<BluetoothAvailability, PrototypeError> {
    let adapter_operation = match BluetoothAdapter::GetDefaultAsync() {
        Ok(operation) => operation,
        Err(err) => {
            return map_default_adapter_error(err, "BluetoothAdapter::GetDefaultAsync failed");
        }
    };
    let adapter = match pollster::block_on(adapter_operation) {
        Ok(adapter) => adapter,
        Err(err) => {
            return map_default_adapter_error(
                err,
                "BluetoothAdapter::GetDefaultAsync await failed",
            );
        }
    };

    let radio_operation = adapter.GetRadioAsync().map_err(|err| {
        PrototypeError::WinRt(format!("BluetoothAdapter::GetRadioAsync failed: {err}"))
    })?;
    let radio = pollster::block_on(radio_operation).map_err(|err| {
        PrototypeError::WinRt(format!(
            "BluetoothAdapter::GetRadioAsync await failed: {err}"
        ))
    })?;
    let state = radio
        .State()
        .map_err(|err| PrototypeError::WinRt(format!("Radio::State failed: {err}")))?;
    let enabled = radio_state_is_enabled(state);

    Ok(BluetoothAvailability {
        adapter_present: true,
        bluetooth_enabled: enabled,
    })
}

fn extract_address_after_marker(device_id: &str, marker: &str) -> Option<String> {
    let normalized = device_id.to_ascii_uppercase();
    for (offset, _) in normalized.match_indices(marker) {
        let start = offset + marker.len();
        let Some(candidate) = normalized.get(start..start + 12) else {
            continue;
        };

        if candidate.chars().all(|ch| ch.is_ascii_hexdigit()) {
            return Some(candidate.to_string());
        }
    }

    None
}

fn extract_colon_separated_address(device_id: &str) -> Option<String> {
    let normalized = device_id.to_ascii_uppercase();
    let candidate = normalized.rsplit('-').next()?;
    let compact = candidate.replace(':', "");

    if compact.len() == 12 && compact.chars().all(|ch| ch.is_ascii_hexdigit()) {
        Some(compact)
    } else {
        None
    }
}

fn extract_bluetooth_address(device_id: &str) -> Option<String> {
    extract_address_after_marker(device_id, "DEV_")
        .or_else(|| extract_address_after_marker(device_id, "&"))
        .or_else(|| extract_colon_separated_address(device_id))
}

fn collect_paired_bluetooth_addresses() -> Result<HashSet<String>, PrototypeError> {
    let selector = BluetoothDevice::GetDeviceSelectorFromPairingState(true).map_err(|err| {
        PrototypeError::WinRt(format!(
            "BluetoothDevice::GetDeviceSelectorFromPairingState failed: {err}"
        ))
    })?;
    let device_operation = DeviceInformation::FindAllAsyncAqsFilter(&selector).map_err(|err| {
        PrototypeError::WinRt(format!(
            "DeviceInformation::FindAllAsyncAqsFilter for paired Bluetooth devices failed: {err}"
        ))
    })?;
    let devices = pollster::block_on(device_operation).map_err(|err| {
        PrototypeError::WinRt(format!(
            "DeviceInformation::FindAllAsyncAqsFilter for paired Bluetooth devices failed: {err}"
        ))
    })?;

    let mut addresses = HashSet::new();
    for device in &devices {
        let device_id = device
            .Id()
            .map_err(|err| PrototypeError::WinRt(format!("DeviceInformation::Id failed: {err}")))?
            .to_string();
        if let Some(address) = extract_bluetooth_address(&device_id) {
            addresses.insert(address);
        }
    }

    Ok(addresses)
}

fn audio_candidate_summary(id: String, name: String, is_paired: bool) -> DeviceSummary {
    DeviceSummary {
        id,
        name,
        is_paired,
    }
}

pub fn discover_audio_candidates() -> Result<Vec<DeviceSummary>, PrototypeError> {
    let paired_addresses = collect_paired_bluetooth_addresses()?;
    let selector = AudioPlaybackConnection::GetDeviceSelector().map_err(|err| {
        PrototypeError::WinRt(format!(
            "AudioPlaybackConnection::GetDeviceSelector failed: {err}"
        ))
    })?;

    let device_operation = DeviceInformation::FindAllAsyncAqsFilter(&selector).map_err(|err| {
        PrototypeError::WinRt(format!(
            "DeviceInformation::FindAllAsyncAqsFilter failed: {err}"
        ))
    })?;
    let devices = pollster::block_on(device_operation).map_err(|err| {
        PrototypeError::WinRt(format!(
            "DeviceInformation::FindAllAsyncAqsFilter failed: {err}"
        ))
    })?;

    let mut results = Vec::new();
    for device in &devices {
        let name = device.Name().map_err(|err| {
            PrototypeError::WinRt(format!("DeviceInformation::Name failed: {err}"))
        })?;
        let id = device
            .Id()
            .map_err(|err| PrototypeError::WinRt(format!("DeviceInformation::Id failed: {err}")))?
            .to_string();
        let is_paired = extract_bluetooth_address(&id)
            .as_ref()
            .is_some_and(|address| paired_addresses.contains(address));
        let candidate = audio_candidate_summary(id, name.to_string(), is_paired);

        if candidate.is_paired {
            results.push(candidate);
        }
    }

    Ok(results)
}

pub fn audio_playback_api_available() -> bool {
    AudioPlaybackConnection::GetDeviceSelector().is_ok()
}

#[cfg(test)]
mod tests {
    use super::{
        BluetoothAvailability, PrototypeError, audio_candidate_summary, extract_bluetooth_address,
        map_default_adapter_error, radio_state_is_enabled,
    };
    use windows::Devices::Radios::RadioState;
    use windows::core::{Error as WinError, HRESULT};

    #[test]
    fn radio_state_mapping_uses_operational_on_state_only() {
        assert!(radio_state_is_enabled(RadioState::On));
        assert!(!radio_state_is_enabled(RadioState::Off));
        assert!(!radio_state_is_enabled(RadioState::Disabled));
        assert!(!radio_state_is_enabled(RadioState::Unknown));
    }

    #[test]
    fn empty_error_maps_to_adapter_missing() {
        let availability = map_default_adapter_error(WinError::empty(), "ignored")
            .expect("empty error should map to adapter-missing");

        assert_eq!(
            availability,
            BluetoothAvailability {
                adapter_present: false,
                bluetooth_enabled: false,
            }
        );
    }

    #[test]
    fn non_empty_error_is_preserved_as_winrt_error() {
        let error = WinError::from_hresult(HRESULT(0x80004005u32 as i32));
        let mapped = map_default_adapter_error(error, "GetDefaultAsync");

        match mapped {
            Err(PrototypeError::WinRt(message)) => {
                assert!(message.contains("GetDefaultAsync"));
            }
            other => panic!("expected WinRt error, got {other:?}"),
        }
    }

    #[test]
    fn audio_selector_candidate_is_connectable_even_when_interface_pairing_is_false() {
        let candidate =
            audio_candidate_summary("device-id".to_string(), "Redmi K70E".to_string(), false);

        assert_eq!(candidate.id, "device-id");
        assert_eq!(candidate.name, "Redmi K70E");
        assert!(!candidate.is_paired);
    }

    #[test]
    fn extract_bluetooth_address_matches_audio_endpoint_and_parent_device_ids() {
        let endpoint_id = r"\\?\BTHENUM#{0000110a-0000-1000-8000-00805f9b34fb}_VID&0001038f_PID&0000#7&2dfde506&1&68C44C03F787_C00000000#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\SNK";
        let parent_id = r"BTHENUM\DEV_68C44C03F787\7&2DFDE506&1&BLUETOOTHDEVICE_68C44C03F787";
        let selector_id = "Bluetooth#Bluetootha4:fc:77:75:d6:d4-68:c4:4c:03:f7:87";

        assert_eq!(
            extract_bluetooth_address(endpoint_id).as_deref(),
            Some("68C44C03F787")
        );
        assert_eq!(
            extract_bluetooth_address(parent_id).as_deref(),
            Some("68C44C03F787")
        );
        assert_eq!(
            extract_bluetooth_address(selector_id).as_deref(),
            Some("68C44C03F787")
        );
    }
}
