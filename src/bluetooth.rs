use windows::Devices::Bluetooth::BluetoothAdapter;
use windows::Devices::Radios::RadioState;
use windows::core::Error as WinError;

use crate::diagnostics::PrototypeError;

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
        PrototypeError::WinRt(format!(
            "BluetoothAdapter::GetRadioAsync failed: {err}"
        ))
    })?;
    let radio = pollster::block_on(radio_operation)
        .map_err(|err| PrototypeError::WinRt(format!("BluetoothAdapter::GetRadioAsync await failed: {err}")))?;
    let state = radio
        .State()
        .map_err(|err| PrototypeError::WinRt(format!("Radio::State failed: {err}")))?;
    let enabled = radio_state_is_enabled(state);

    Ok(BluetoothAvailability {
        adapter_present: true,
        bluetooth_enabled: enabled,
    })
}

#[cfg(test)]
mod tests {
    use super::{BluetoothAvailability, PrototypeError, map_default_adapter_error, radio_state_is_enabled};
    use windows::core::{Error as WinError, HRESULT};
    use windows::Devices::Radios::RadioState;

    #[test]
    fn radio_state_mapping_uses_operational_on_state_only() {
        assert!(radio_state_is_enabled(RadioState::On));
        assert!(!radio_state_is_enabled(RadioState::Off));
        assert!(!radio_state_is_enabled(RadioState::Disabled));
        assert!(!radio_state_is_enabled(RadioState::Unknown));
    }

    #[test]
    fn empty_error_maps_to_adapter_missing() {
        let availability =
            map_default_adapter_error(WinError::empty(), "ignored").expect("empty error should map to adapter-missing");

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
}
