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

use app::BluetoothReceiverApp;

fn main() -> eframe::Result {
    let (tray_sender, tray_receiver) = std::sync::mpsc::channel();

    #[cfg(target_os = "windows")]
    let _tray_runtime = tray::TrayRuntime::new(tray_sender).ok();

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([420.0, 520.0])
            .with_min_inner_size([360.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "BluetoothReceiver",
        options,
        Box::new(move |_cc| Ok(Box::new(BluetoothReceiverApp::new(Some(tray_receiver))))),
    )
}
