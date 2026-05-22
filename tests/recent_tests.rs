#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[path = "../src/domain.rs"]
mod domain;
#[path = "../src/recent.rs"]
mod recent;

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use diagnostics::PrototypeError;
use domain::DeviceSummary;
use recent::{RecentDevice, RecentDeviceStore};

fn temp_recent_path(name: &str) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after unix epoch")
        .as_nanos();
    std::env::temp_dir().join(format!("{name}-{unique}.txt"))
}

fn env_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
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

    assert_eq!(
        store.load().expect("missing file should not be fatal"),
        None
    );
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

    assert_eq!(
        store.load().expect("invalid content should be ignored"),
        None
    );

    let _ = fs::remove_file(path);
}

#[test]
fn recent_store_ignores_non_utf8_content() {
    let path = temp_recent_path("non-utf8-recent-device");
    fs::write(&path, [0xff, 0xfe, 0xfd]).expect("fixture write should succeed");
    let store = RecentDeviceStore::new(path.clone());

    assert_eq!(
        store.load().expect("non-utf8 content should be ignored"),
        None
    );

    let _ = fs::remove_file(path);
}

#[test]
fn recent_store_save_creates_missing_parent_directories() {
    let path = temp_recent_path("recent-device-nested")
        .with_file_name("nested")
        .join("deeper")
        .join("recent-device.txt");
    let parent = path
        .parent()
        .expect("test path should always have parent")
        .to_path_buf();
    let store = RecentDeviceStore::new(path.clone());

    if parent.exists() {
        let _ = fs::remove_dir_all(&parent);
    }

    store
        .save(&pixel())
        .expect("save should create missing parent directories");

    assert!(path.exists(), "save should create output file");
    let loaded = store.load().expect("load should succeed");
    assert_eq!(
        loaded,
        Some(RecentDevice {
            id: "device-1".to_string(),
            name: "Pixel 9".to_string(),
        })
    );

    if let Some(root) = parent.parent().and_then(|p| p.parent()) {
        let _ = fs::remove_dir_all(root);
    } else {
        let _ = fs::remove_file(path);
    }
}

#[test]
fn portable_default_uses_localappdata_when_present() {
    let _guard = env_lock().lock().expect("env lock should not be poisoned");
    let key = "LOCALAPPDATA";
    let original = std::env::var_os(key);
    let custom_base = temp_recent_path("localappdata-base").with_file_name("custom-localapp");

    // SAFETY: tests touching process-global env vars are serialized by env_lock.
    unsafe { std::env::set_var(key, &custom_base) };
    let store = RecentDeviceStore::portable_default();

    let expected = custom_base
        .join("BluetoothReceiver")
        .join("recent-device.txt");
    assert_eq!(store, RecentDeviceStore::new(expected));

    match original {
        // SAFETY: tests touching process-global env vars are serialized by env_lock.
        Some(value) => unsafe { std::env::set_var(key, value) },
        // SAFETY: tests touching process-global env vars are serialized by env_lock.
        None => unsafe { std::env::remove_var(key) },
    }
}

#[test]
fn portable_default_falls_back_to_temp_dir_when_localappdata_absent() {
    let _guard = env_lock().lock().expect("env lock should not be poisoned");
    let key = "LOCALAPPDATA";
    let original = std::env::var_os(key);

    // SAFETY: tests touching process-global env vars are serialized by env_lock.
    unsafe { std::env::remove_var(key) };
    let store = RecentDeviceStore::portable_default();

    let expected = std::env::temp_dir()
        .join("BluetoothReceiver")
        .join("recent-device.txt");
    assert_eq!(store, RecentDeviceStore::new(expected));

    if let Some(value) = original {
        // SAFETY: tests touching process-global env vars are serialized by env_lock.
        unsafe { std::env::set_var(key, value) };
    }
}

#[test]
fn recent_store_maps_non_notfound_io_error_to_prototype_error_io() {
    let path = temp_recent_path("io-error-recent-device");
    fs::create_dir_all(&path).expect("fixture directory creation should succeed");
    let store = RecentDeviceStore::new(path.clone());

    let loaded = store.load();
    match loaded {
        Err(PrototypeError::Io(message)) => {
            assert!(
                message.contains("RecentDeviceStore::load failed"),
                "error message should preserve load context: {message}"
            );
        }
        other => panic!("expected PrototypeError::Io, got {other:?}"),
    }

    let _ = fs::remove_dir_all(path);
}
