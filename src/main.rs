mod app;
mod audio;
mod bluetooth;
mod control;
mod diagnostics;
mod domain;
mod probe;
mod recent;
mod session;

use app::BluetoothReceiverApp;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "BluetoothReceiver Prototype",
        options,
        Box::new(|_cc| Ok(Box::new(BluetoothReceiverApp::default()))),
    )
}
