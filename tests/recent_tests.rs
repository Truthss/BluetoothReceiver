#[path = "../src/domain.rs"]
mod domain;
#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[path = "../src/recent.rs"]
mod recent;

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use domain::DeviceSummary;
use recent::{RecentDevice, RecentDeviceStore};

fn temp_recent_path(name: &str) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after unix epoch")
        .as_nanos();
    std::env::temp_dir().join(format!("{name}-{unique}.txt"))
}

fn pixel() -> DeviceSummary {
    DeviceSummary {
        id: "device-1".to_string(),
        name: "Pixel 9".to_string(),
        is_paired: true,
    }
}

#[test]
fn recent_store_returns_none_when_file_is_missing() {
    let path = temp_recent_path("missing-recent-device");
    let store = RecentDeviceStore::new(path);

    assert_eq!(store.load().expect("missing file should not be fatal"), None);
}

#[test]
fn recent_store_saves_and_loads_last_device() {
    let path = temp_recent_path("recent-device");
    let store = RecentDeviceStore::new(path.clone());

    store.save(&pixel()).expect("save should succeed");
    let loaded = store.load().expect("load should succeed");

    assert_eq!(
        loaded,
        Some(RecentDevice {
            id: "device-1".to_string(),
            name: "Pixel 9".to_string(),
        })
    );

    let _ = fs::remove_file(path);
}

#[test]
fn recent_store_ignores_invalid_content() {
    let path = temp_recent_path("invalid-recent-device");
    fs::write(&path, "not-enough-fields").expect("fixture write should succeed");
    let store = RecentDeviceStore::new(path.clone());

    assert_eq!(store.load().expect("invalid content should be ignored"), None);

    let _ = fs::remove_file(path);
}
