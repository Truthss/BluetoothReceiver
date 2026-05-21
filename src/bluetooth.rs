use windows::Devices::Bluetooth::BluetoothAdapter;

use crate::diagnostics::PrototypeError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BluetoothAvailability {
    pub adapter_present: bool,
    pub bluetooth_enabled: bool,
}

pub fn query_bluetooth_availability() -> Result<BluetoothAvailability, PrototypeError> {
    let adapter = match BluetoothAdapter::GetDefaultAsync() {
        Ok(operation) => match pollster::block_on(operation) {
            Ok(adapter) => adapter,
            Err(_) => {
                return Ok(BluetoothAvailability {
                    adapter_present: false,
                    bluetooth_enabled: false,
                });
            }
        },
        Err(_) => {
            return Ok(BluetoothAvailability {
                adapter_present: false,
                bluetooth_enabled: false,
            });
        }
    };

    let enabled = adapter.IsClassicSupported().map_err(|err| {
        PrototypeError::WinRt(format!(
            "BluetoothAdapter::IsClassicSupported failed: {err}"
        ))
    })?;

    Ok(BluetoothAvailability {
        adapter_present: true,
        bluetooth_enabled: enabled,
    })
}
