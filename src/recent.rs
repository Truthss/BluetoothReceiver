use std::fs;
use std::path::PathBuf;

use crate::diagnostics::PrototypeError;
use crate::domain::DeviceSummary;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentDevice {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentDeviceStore {
    path: PathBuf,
}

impl RecentDeviceStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn portable_default() -> Self {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self::new(base.join("BluetoothReceiver").join("recent-device.txt"))
    }

    pub fn load(&self) -> Result<Option<RecentDevice>, PrototypeError> {
        let content = match fs::read_to_string(&self.path) {
            Ok(content) => content,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) if err.kind() == std::io::ErrorKind::InvalidData => return Ok(None),
            Err(err) => {
                return Err(PrototypeError::Io(format!(
                    "RecentDeviceStore::load failed: {err}"
                )));
            }
        };

        let mut parts = content.lines();
        let Some(id) = parts.next() else {
            return Ok(None);
        };
        let Some(name) = parts.next() else {
            return Ok(None);
        };
        if id.trim().is_empty() || name.trim().is_empty() {
            return Ok(None);
        }

        Ok(Some(RecentDevice {
            id: id.to_string(),
            name: name.to_string(),
        }))
    }

    pub fn save(&self, device: &DeviceSummary) -> Result<(), PrototypeError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                PrototypeError::Io(format!(
                    "RecentDeviceStore::save create_dir_all failed: {err}"
                ))
            })?;
        }

        fs::write(&self.path, format!("{}\n{}\n", device.id, device.name)).map_err(|err| {
            PrototypeError::Io(format!("RecentDeviceStore::save write failed: {err}"))
        })
    }
}
