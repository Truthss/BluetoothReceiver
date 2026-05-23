mod app;
mod audio;
mod bluetooth;
mod control;
mod diagnostics;
mod domain;
mod perf;
mod probe;
mod recent;
mod session;
mod tray;
mod ui;

use app::{BluetoothReceiverApp, install_app_fonts};
use diagnostics::init_logging;
use perf::PerfArgMatch;
use std::time::Instant;
use tracing::info;
use ui::theme::install_visual_theme;

fn main() -> eframe::Result {
    let main_started_at = Instant::now();
    match perf::parse_perf_args_with_help(std::env::args().skip(1)) {
        Ok(PerfArgMatch::NotRequested) => {}
        Ok(PerfArgMatch::Help) => {
            println!("{}", perf::usage());
            return Ok(());
        }
        Ok(PerfArgMatch::Run(options)) => {
            match perf::run_perf_evaluation(main_started_at, options) {
                Ok(report_json) => {
                    print!("{report_json}");
                    return Ok(());
                }
                Err(err) => {
                    eprintln!("performance evaluation failed: {err}");
                    std::process::exit(1);
                }
            }
        }
        Err(err) => {
            eprintln!("{err}");
            eprintln!("{}", perf::usage());
            std::process::exit(2);
        }
    }

    init_logging();
    info!("starting BluetoothReceiver prototype");

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([460.0, 580.0])
            .with_min_inner_size([380.0, 460.0]),
        ..Default::default()
    };
    eframe::run_native(
        "BluetoothReceiver",
        options,
        Box::new(move |cc| {
            install_app_fonts(&cc.egui_ctx);
            install_visual_theme(&cc.egui_ctx);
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
