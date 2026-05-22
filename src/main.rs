mod app;
mod audio;
mod bluetooth;
mod control;
mod diagnostics;
mod domain;
mod probe;
mod session;

use app::{BluetoothReceiverApp, install_chinese_font};
use diagnostics::init_logging;
use tracing::info;

fn main() -> eframe::Result {
    init_logging();
    info!("starting BluetoothReceiver prototype");

    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "BluetoothReceiver Prototype",
        options,
        Box::new(|cc| {
            install_chinese_font(&cc.egui_ctx);
            Ok(Box::new(BluetoothReceiverApp::default()))
        }),
    )
}
