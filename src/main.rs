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

use app::BluetoothReceiverApp;
use diagnostics::init_logging;
use perf::PerfArgMatch;
use std::time::Instant;
use tracing::info;
use ui::theme::install_visual_theme;

const DEFAULT_WINDOW_WIDTH: f32 = 720.0;
const DEFAULT_WINDOW_HEIGHT: f32 = 520.0;
const MIN_WINDOW_WIDTH: f32 = 460.0;
const MIN_WINDOW_HEIGHT: f32 = 500.0;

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
            .with_inner_size([DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT])
            .with_min_inner_size([MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT]),
        ..Default::default()
    };
    eframe::run_native(
        "BluetoothReceiver",
        options,
        Box::new(move |cc| {
            app::install_app_fonts(&cc.egui_ctx, false);
            install_visual_theme(&cc.egui_ctx);
            let _ = cc;
            Ok(Box::new(BluetoothReceiverApp::new()))
        }),
    )
}
