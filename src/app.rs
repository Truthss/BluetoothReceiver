use std::{fs, path::Path, sync::Arc};

use eframe::egui;
use tracing::info;

use crate::control::{ReceiverControl, WindowsAudioGateway, WindowsProbeGateway};
use crate::diagnostics::render_diagnostics;
use crate::domain::SessionState;
use crate::recent::RecentDeviceStore;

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
    recent_store: RecentDeviceStore,
    tray_receiver: Option<std::sync::mpsc::Receiver<crate::tray::TrayCommand>>,
    #[cfg(target_os = "windows")]
    _tray_runtime: Option<crate::tray::TrayRuntime>,
    startup_refresh_pending: bool,
    quit_requested: bool,
}

impl BluetoothReceiverApp {
    pub fn new(
        tray_receiver: Option<std::sync::mpsc::Receiver<crate::tray::TrayCommand>>,
        #[cfg(target_os = "windows")] tray_runtime: Option<crate::tray::TrayRuntime>,
    ) -> Self {
        let recent_store = RecentDeviceStore::portable_default();
        let mut control = ReceiverControl::new();
        if let Ok(Some(recent_device)) = recent_store.load() {
            control.remember_recent_device(recent_device);
        }

        Self {
            control,
            probe_gateway: WindowsProbeGateway,
            audio_gateway: WindowsAudioGateway,
            recent_store,
            tray_receiver,
            #[cfg(target_os = "windows")]
            _tray_runtime: tray_runtime,
            startup_refresh_pending: true,
            quit_requested: false,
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
    fn apply_tray_command(&mut self, ctx: &egui::Context, command: crate::tray::TrayCommand) {
        match command {
            crate::tray::TrayCommand::ShowWindow => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            crate::tray::TrayCommand::HideWindow => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
            crate::tray::TrayCommand::Quit => {
                self.quit_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn drain_tray_commands(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.tray_receiver.as_ref() else {
            return;
        };

        let commands = receiver.try_iter().collect::<Vec<_>>();
        for command in commands {
            self.apply_tray_command(ctx, command);
        }
    }

    fn render_content(&mut self, ui: &mut egui::Ui) {
        run_startup_refresh_once(
            &mut self.startup_refresh_pending,
            &mut self.control,
            &self.probe_gateway,
        );
        self.control.poll_active_session();

        let mut refresh_clicked = false;
        let mut retry_clicked = false;
        let mut disconnect_clicked = false;
        let mut hide_clicked = false;

        let view = self.control.view();
        ui.heading("BluetoothReceiver");
        ui.label(format!("状态: {}", view.state.label()));
        ui.label(&view.status_text);

        if let Some(name) = &view.recent_device_name {
            ui.label(format!("最近设备: {name}"));
        }

        ui.horizontal(|ui| {
            refresh_clicked = ui.button("刷新环境").clicked();
            retry_clicked = ui.button("重试最近设备").clicked();
            disconnect_clicked = view.state == SessionState::Streaming
                && ui.button("断开连接").clicked();
            hide_clicked = ui.button("隐藏窗口").clicked();
        });

        if refresh_clicked {
            self.control.refresh_environment(&self.probe_gateway);
        }
        if retry_clicked {
            self.control.retry_last_device(&self.audio_gateway);
        }
        if disconnect_clicked {
            self.control.disconnect_active_session();
        }
        if hide_clicked {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        let view = self.control.view();
        if !view.diagnostics.is_empty() {
            ui.separator();
            ui.label("诊断信息:");
            ui.monospace(render_diagnostics(&view.diagnostics));
        }

        let devices = view.devices.clone();
        let recommended_device_id = view.recommended_device_id.clone();
        let connect_enabled = view.state == SessionState::Ready;

        ui.separator();
        for device in devices {
            ui.horizontal(|ui| {
                let marker = if recommended_device_id.as_deref() == Some(device.id.as_str()) {
                    "最近使用"
                } else if device.is_paired {
                    "已配对"
                } else {
                    "未配对"
                };
                ui.label(format!("{} ({marker})", device.name));

                if ui
                    .add_enabled(connect_enabled && device.is_paired, egui::Button::new("连接"))
                    .clicked()
                {
                    let pre_connect_recommended =
                        recommended_device_id.as_deref() == Some(device.id.as_str());
                    self.control.connect_device(&device.id, &self.audio_gateway);
                    if pre_connect_recommended || self.control.view().state == SessionState::Streaming {
                        let _ = self.recent_store.save(&device);
                    }
                    ui.ctx().request_repaint();
                    return;
                }
            });
        }
    }
}

impl Default for BluetoothReceiverApp {
    fn default() -> Self {
        Self::new(
            None,
            #[cfg(target_os = "windows")]
            None,
        )
    }
}

impl eframe::App for BluetoothReceiverApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_tray_commands(&ctx);
        if ctx.input(|input| input.viewport().close_requested()) && !self.quit_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            return;
        }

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
