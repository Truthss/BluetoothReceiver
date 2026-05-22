use windows::Devices::Bluetooth::BluetoothAdapter;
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

fn audio_candidate_summary(id: String, name: String) -> DeviceSummary {
    DeviceSummary {
        id,
        name,
        // AudioPlaybackConnection returns enabled A2DP sink interfaces. Interface-level
        // Pairing can be false even when the parent Bluetooth device is paired.
        is_paired: true,
    }
}

pub fn discover_audio_candidates() -> Result<Vec<DeviceSummary>, PrototypeError> {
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

        results.push(audio_candidate_summary(id, name.to_string()));
    }

    Ok(results)
}

pub fn audio_playback_api_available() -> bool {
    AudioPlaybackConnection::GetDeviceSelector().is_ok()
}

#[cfg(test)]
mod tests {
    use super::{
        BluetoothAvailability, PrototypeError, audio_candidate_summary, map_default_adapter_error,
        radio_state_is_enabled,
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
        let candidate = audio_candidate_summary("device-id".to_string(), "Redmi K70E".to_string());

        assert_eq!(candidate.id, "device-id");
        assert_eq!(candidate.name, "Redmi K70E");
        assert!(candidate.is_paired);
    }
}
