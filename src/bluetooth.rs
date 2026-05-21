use windows::Devices::Bluetooth::BluetoothAdapter;
use windows::Devices::Radios::RadioState;

use crate::diagnostics::PrototypeError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BluetoothAvailability {
    pub adapter_present: bool,
    pub bluetooth_enabled: bool,
}

fn radio_state_is_enabled(state: RadioState) -> bool {
    state == RadioState::On
}

pub fn query_bluetooth_availability() -> Result<BluetoothAvailability, PrototypeError> {
    let adapter_operation = BluetoothAdapter::GetDefaultAsync().map_err(|err| {
        PrototypeError::WinRt(format!("BluetoothAdapter::GetDefaultAsync failed: {err}"))
    })?;
    let adapter = pollster::block_on(adapter_operation)
        .map_err(|err| PrototypeError::WinRt(format!("BluetoothAdapter::GetDefaultAsync await failed: {err}")))?;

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
    use super::radio_state_is_enabled;
    use windows::Devices::Radios::RadioState;

    #[test]
    fn radio_state_mapping_uses_operational_on_state_only() {
        assert!(radio_state_is_enabled(RadioState::On));
        assert!(!radio_state_is_enabled(RadioState::Off));
        assert!(!radio_state_is_enabled(RadioState::Disabled));
        assert!(!radio_state_is_enabled(RadioState::Unknown));
    }
}
