use std::{fs, path::Path, sync::Arc};

use eframe::egui;
use tracing::info;

use crate::control::{ReceiverControl, ReceiverView, WindowsAudioGateway, WindowsProbeGateway};
use crate::diagnostics::{PrototypeError, render_diagnostics};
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

fn should_hide_to_tray(close_requested: bool, tray_active: bool, quit_requested: bool) -> bool {
    close_requested && tray_active && !quit_requested
}

fn persist_streaming_recent_device(
    view: &ReceiverView,
    recent_store: &RecentDeviceStore,
) -> Result<bool, PrototypeError> {
    if view.state != SessionState::Streaming {
        return Ok(false);
    }

    let Some(device_id) = view.recommended_device_id.as_deref() else {
        return Ok(false);
    };
    let Some(device) = view.devices.iter().find(|device| device.id == device_id) else {
        return Ok(false);
    };

    recent_store.save(device)?;
    Ok(true)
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

    fn tray_active(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            self.tray_receiver.is_some() && self._tray_runtime.is_some()
        }

        #[cfg(not(target_os = "windows"))]
        {
            false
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
        let tray_active = self.tray_active();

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
            hide_clicked = tray_active && ui.button("隐藏窗口").clicked();
        });

        if refresh_clicked {
            self.control.refresh_environment(&self.probe_gateway);
        }
        if retry_clicked {
            self.control.retry_last_device(&self.audio_gateway);
            let updated_view = self.control.view();
            let _ = persist_streaming_recent_device(&updated_view, &self.recent_store);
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
                    self.control.connect_device(&device.id, &self.audio_gateway);
                    let updated_view = self.control.view();
                    let _ = persist_streaming_recent_device(&updated_view, &self.recent_store);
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
        let close_requested = ctx.input(|input| input.viewport().close_requested());
        if should_hide_to_tray(close_requested, self.tray_active(), self.quit_requested) {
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
    use super::{persist_streaming_recent_device, run_startup_refresh_once, should_hide_to_tray};
    use crate::control::{ProbeGateway, ReceiverControl};
    use crate::diagnostics::PrototypeError;
    use crate::domain::{DeviceSummary, ProbeReport, SessionState};
    use crate::recent::{RecentDevice, RecentDeviceStore};
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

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

    fn temp_recent_path(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!("{name}-{unique}.txt"))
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

    #[test]
    fn close_request_hides_to_tray_only_when_tray_is_active() {
        assert!(should_hide_to_tray(true, true, false));
        assert!(!should_hide_to_tray(true, false, false));
        assert!(!should_hide_to_tray(true, true, true));
        assert!(!should_hide_to_tray(false, true, false));
    }

    #[test]
    fn persist_streaming_recent_device_saves_connected_device() {
        let path = temp_recent_path("app-recent-device");
        let store = RecentDeviceStore::new(path.clone());
        let view = crate::control::ReceiverView {
            state: SessionState::Streaming,
            status_text: "Streaming from Pixel 9.".to_string(),
            retry_attempts: 1,
            probe_report: None,
            diagnostics: Vec::new(),
            devices: vec![DeviceSummary {
                id: "device-1".to_string(),
                name: "Pixel 9".to_string(),
                is_paired: true,
            }],
            recent_device_name: Some("Pixel 9".to_string()),
            recommended_device_id: Some("device-1".to_string()),
        };

        let persisted = persist_streaming_recent_device(&view, &store)
            .expect("persist should succeed for active streaming device");
        let loaded = store.load().expect("saved recent device should load");

        assert!(persisted);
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
    fn persist_streaming_recent_device_skips_non_streaming_views() {
        let path = temp_recent_path("app-recent-device-skipped");
        let store = RecentDeviceStore::new(path.clone());
        let view = crate::control::ReceiverView {
            state: SessionState::Ready,
            status_text: "Ready".to_string(),
            retry_attempts: 0,
            probe_report: None,
            diagnostics: Vec::new(),
            devices: vec![DeviceSummary {
                id: "device-1".to_string(),
                name: "Pixel 9".to_string(),
                is_paired: true,
            }],
            recent_device_name: Some("Pixel 9".to_string()),
            recommended_device_id: Some("device-1".to_string()),
        };

        let persisted = persist_streaming_recent_device(&view, &store)
            .expect("non-streaming view should not error");

        assert!(!persisted);
        assert_eq!(store.load().expect("missing file should not be fatal"), None);
    }
}
