mod app;
mod audio;
mod bluetooth;
mod control;
mod diagnostics;
mod domain;
mod probe;
mod recent;
mod session;
mod tray;

use app::{BluetoothReceiverApp, install_chinese_font};
use diagnostics::init_logging;
use tracing::info;

fn main() -> eframe::Result {
    init_logging();
    info!("starting BluetoothReceiver prototype");

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([420.0, 520.0])
            .with_min_inner_size([360.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "BluetoothReceiver",
        options,
        Box::new(move |cc| {
            install_chinese_font(&cc.egui_ctx);
            let (tray_sender, tray_receiver) = std::sync::mpsc::channel();
            #[cfg(target_os = "windows")]
            let tray_runtime = tray::TrayRuntime::new(tray_sender, cc.egui_ctx.clone()).ok();
            Ok(Box::new(BluetoothReceiverApp::new(
                Some(tray_receiver),
                #[cfg(target_os = "windows")]
                tray_runtime,
            )))
        }),
    )
}
