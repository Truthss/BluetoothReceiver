mod app;
mod audio;
mod bluetooth;
mod diagnostics;
mod domain;
mod probe;
mod session;

use tracing_subscriber::EnvFilter;

fn main() -> Result<(), eframe::Error> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new("info"))
        .init();

    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "BluetoothReceiver Prototype",
        options,
        Box::new(|_cc| Ok(Box::new(app::BluetoothReceiverApp::default()))),
    )
}