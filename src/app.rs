use std::{fs, path::Path, sync::Arc};

use eframe::egui;
use tracing::info;

use crate::control::{ReceiverControl, WindowsAudioGateway, WindowsProbeGateway};
use crate::diagnostics::render_issue_list;
use crate::domain::SessionState;

const CJK_FONT_NAME: &str = "windows_cjk";
const WINDOWS_CJK_FONT_PATHS: &[&str] = &[
    r"C:\Windows\Fonts\Deng.ttf",
    r"C:\Windows\Fonts\simhei.ttf",
    r"C:\Windows\Fonts\msyh.ttc",
    r"C:\Windows\Fonts\simsun.ttc",
];

pub fn install_chinese_font(ctx: &egui::Context) {
    let Some(font_data) = WINDOWS_CJK_FONT_PATHS
        .iter()
        .find_map(|path| fs::read(Path::new(path)).ok())
    else {
        return;
    };

    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        CJK_FONT_NAME.to_string(),
        Arc::new(egui::FontData::from_owned(font_data)),
    );

    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push(CJK_FONT_NAME.to_string());
    }

    ctx.set_fonts(fonts);
}

pub struct BluetoothReceiverApp {
    control: ReceiverControl,
    probe_gateway: WindowsProbeGateway,
    audio_gateway: WindowsAudioGateway,
    startup_refresh_pending: bool,
}

impl Default for BluetoothReceiverApp {
    fn default() -> Self {
        Self {
            control: ReceiverControl::new(),
            probe_gateway: WindowsProbeGateway,
            audio_gateway: WindowsAudioGateway,
            startup_refresh_pending: true,
        }
    }
}

fn run_startup_refresh_once<P: crate::control::ProbeGateway>(
    startup_refresh_pending: &mut bool,
    control: &mut ReceiverControl,
    probe_gateway: &P,
) {
    if !*startup_refresh_pending {
        return;
    }

    *startup_refresh_pending = false;
    info!("running startup environment refresh");
    control.refresh_environment(probe_gateway);
}

impl BluetoothReceiverApp {
    fn render_content(&mut self, ui: &mut egui::Ui) {
        run_startup_refresh_once(
            &mut self.startup_refresh_pending,
            &mut self.control,
            &self.probe_gateway,
        );
        self.control.poll_active_session();

        let view = self.control.view();
        ui.heading("BluetoothReceiver Prototype");
        ui.label(format!("状态: {}", view.state.label()));
        ui.label(&view.status_text);

        ui.horizontal(|ui| {
            if ui.button("刷新环境").clicked() {
                self.control.refresh_environment(&self.probe_gateway);
            }

            if view.state == SessionState::Streaming && ui.button("断开连接").clicked() {
                self.control.disconnect_active_session();
            }
        });

        let view = self.control.view();
        if let Some(report) = &view.probe_report
            && !report.issues.is_empty()
        {
            ui.separator();
            ui.label("探测诊断:");
            ui.monospace(render_issue_list(&report.issues));
        }

        ui.separator();
        for device in &view.devices {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} ({})",
                    device.name,
                    if device.is_paired {
                        "已配对"
                    } else {
                        "未配对"
                    }
                ));
                let connect_enabled = view.state == SessionState::Ready && device.is_paired;
                if ui
                    .add_enabled(connect_enabled, egui::Button::new("连接"))
                    .clicked()
                {
                    self.control.connect_device(&device.id, &self.audio_gateway);
                }
            });
        }
    }
}

impl eframe::App for BluetoothReceiverApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show_inside(ui, |ui| {
            self.render_content(ui);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::run_startup_refresh_once;
    use crate::control::{ProbeGateway, ReceiverControl};
    use crate::diagnostics::PrototypeError;
    use crate::domain::{DeviceSummary, ProbeReport, SessionState};

    #[derive(Clone)]
    struct FakeProbeGateway {
        report: ProbeReport,
        devices: Vec<DeviceSummary>,
        calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    impl ProbeGateway for FakeProbeGateway {
        fn run_startup_probe(&self) -> Result<(ProbeReport, Vec<DeviceSummary>), PrototypeError> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok((self.report.clone(), self.devices.clone()))
        }
    }

    #[test]
    fn startup_refresh_runs_only_once() {
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let probe = FakeProbeGateway {
            report: ProbeReport {
                state: SessionState::Ready,
                issues: Vec::new(),
                bluetooth_available: true,
                candidate_count: 1,
            },
            devices: vec![DeviceSummary {
                id: "device-1".to_string(),
                name: "Pixel 9".to_string(),
                is_paired: true,
            }],
            calls: calls.clone(),
        };
        let mut pending = true;
        let mut control = ReceiverControl::new();

        run_startup_refresh_once(&mut pending, &mut control, &probe);
        run_startup_refresh_once(&mut pending, &mut control, &probe);

        assert!(!pending);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(control.view().state, SessionState::Ready);
    }
}
