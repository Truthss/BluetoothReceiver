use std::{fs, path::Path, sync::Arc};

use eframe::egui;
use tracing::{info, warn};

use crate::audio::{
    clear_prepared_audio_connections, prepared_audio_connections_ready,
    rebuild_prepared_audio_connections,
};
use crate::control::{ReceiverControl, ReceiverView, WindowsAudioGateway, WindowsProbeGateway};
use crate::diagnostics::PrototypeError;
use crate::domain::SessionState;
use crate::recent::RecentDeviceStore;
use crate::ui::components;

const CJK_FONT_NAME: &str = "windows_cjk";
const UI_FONT_NAME: &str = "windows_ui";
const MONO_FONT_NAME: &str = "windows_mono";
const WINDOWS_UI_FONT_PATHS: &[&str] = &[
    r"C:\Windows\Fonts\segoeui.ttf",
    r"C:\Windows\Fonts\segoeuib.ttf",
];
const WINDOWS_MONO_FONT_PATHS: &[&str] = &[
    r"C:\Windows\Fonts\consola.ttf",
    r"C:\Windows\Fonts\consolab.ttf",
];
const WINDOWS_CJK_FONT_PATHS: &[&str] = &[
    r"C:\Windows\Fonts\simhei.ttf",
    r"C:\Windows\Fonts\Deng.ttf",
    r"C:\Windows\Fonts\msyh.ttc",
    r"C:\Windows\Fonts\simsun.ttc",
];
const PREPARED_CONNECT_WAIT_TIMEOUT_MS: u64 = 2000;
const ACTIVE_SESSION_POLL_INTERVAL_MS: u64 = 250;

fn first_existing_font_bytes(paths: &[&str]) -> Option<Vec<u8>> {
    paths.iter().find_map(|path| fs::read(Path::new(path)).ok())
}

fn build_app_font_definitions(
    ui_font_data: Option<Vec<u8>>,
    mono_font_data: Option<Vec<u8>>,
    cjk_font_data: Option<Vec<u8>>,
) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();

    if let Some(font_data) = ui_font_data {
        fonts.font_data.insert(
            UI_FONT_NAME.to_string(),
            Arc::new(egui::FontData::from_owned(font_data)),
        );
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, UI_FONT_NAME.to_string());
    }

    if let Some(font_data) = mono_font_data {
        fonts.font_data.insert(
            MONO_FONT_NAME.to_string(),
            Arc::new(egui::FontData::from_owned(font_data)),
        );
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .insert(0, MONO_FONT_NAME.to_string());
    }

    if let Some(font_data) = cjk_font_data {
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
    }

    fonts
}

pub fn install_app_fonts(ctx: &egui::Context, include_cjk: bool) {
    let fonts = build_app_font_definitions(
        first_existing_font_bytes(WINDOWS_UI_FONT_PATHS),
        first_existing_font_bytes(WINDOWS_MONO_FONT_PATHS),
        include_cjk
            .then(|| first_existing_font_bytes(WINDOWS_CJK_FONT_PATHS))
            .flatten(),
    );

    if fonts.font_data.is_empty() {
        return;
    }

    ctx.set_fonts(fonts);
}

fn contains_non_ascii(text: &str) -> bool {
    text.chars().any(|ch| !ch.is_ascii())
}

fn view_requires_cjk_fonts(view: &ReceiverView) -> bool {
    contains_non_ascii(&view.status_text)
        || view.recent_device_name.as_deref().is_some_and(|name| {
            contains_non_ascii(name)
                && (view.state == SessionState::Streaming || view.recommended_device_id.is_some())
        })
        || view
            .devices
            .iter()
            .any(|device| contains_non_ascii(&device.name))
        || view
            .diagnostics
            .iter()
            .any(|entry| contains_non_ascii(&entry.title) || contains_non_ascii(&entry.detail))
}

fn prepared_device_ids_for_view(view: &ReceiverView) -> Vec<String> {
    if let Some(device_id) = view.recommended_device_id.as_ref() {
        return vec![device_id.clone()];
    }

    view.devices
        .iter()
        .find(|device| device.is_paired)
        .map(|device| vec![device.id.clone()])
        .unwrap_or_default()
}

pub struct BluetoothReceiverApp {
    control: ReceiverControl,
    probe_gateway: WindowsProbeGateway,
    audio_gateway: WindowsAudioGateway,
    recent_store: RecentDeviceStore,
    #[cfg(target_os = "windows")]
    tray_sender: Option<std::sync::mpsc::Sender<crate::tray::TrayCommand>>,
    tray_receiver: Option<std::sync::mpsc::Receiver<crate::tray::TrayCommand>>,
    #[cfg(target_os = "windows")]
    tray_runtime: Option<crate::tray::TrayRuntime>,
    startup_refresh_pending: bool,
    prepared_connections_deadline_at: Option<std::time::Instant>,
    cjk_fonts_installed: bool,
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

fn persist_streaming_recent_device_on_transition(
    previous_state: SessionState,
    view: &ReceiverView,
    recent_store: &RecentDeviceStore,
) -> Result<bool, PrototypeError> {
    if previous_state == SessionState::Streaming {
        return Ok(false);
    }

    persist_streaming_recent_device(view, recent_store)
}

fn active_session_poll_delay(view: &ReceiverView) -> Option<std::time::Duration> {
    (view.state == SessionState::Streaming).then_some(std::time::Duration::from_millis(
        ACTIVE_SESSION_POLL_INTERVAL_MS,
    ))
}

impl BluetoothReceiverApp {
    pub fn new() -> Self {
        let recent_store = RecentDeviceStore::portable_default();
        let mut control = ReceiverControl::new();
        if let Ok(Some(recent_device)) = recent_store.load() {
            control.remember_recent_device(recent_device);
        }

        #[cfg(target_os = "windows")]
        let (tray_sender, tray_receiver) = {
            let (sender, receiver) = std::sync::mpsc::channel();
            (Some(sender), Some(receiver))
        };
        #[cfg(not(target_os = "windows"))]
        let tray_receiver = None;

        Self {
            control,
            probe_gateway: WindowsProbeGateway,
            audio_gateway: WindowsAudioGateway,
            recent_store,
            #[cfg(target_os = "windows")]
            tray_sender,
            tray_receiver,
            #[cfg(target_os = "windows")]
            tray_runtime: None,
            startup_refresh_pending: true,
            prepared_connections_deadline_at: None,
            cjk_fonts_installed: false,
            quit_requested: false,
        }
    }

    fn tray_active(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            self.tray_receiver.is_some() && self.tray_runtime.is_some()
        }

        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }

    fn ensure_tray_runtime(&mut self, ctx: &egui::Context) -> bool {
        #[cfg(target_os = "windows")]
        {
            if self.tray_runtime.is_some() {
                return true;
            }

            let Some(sender) = self.tray_sender.clone() else {
                return false;
            };

            match crate::tray::TrayRuntime::new(sender, ctx.clone()) {
                Ok(runtime) => {
                    self.tray_runtime = Some(runtime);
                    true
                }
                Err(err) => {
                    warn!(error = %err, "tray runtime initialization failed");
                    false
                }
            }
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = ctx;
            false
        }
    }

    fn prepared_connections_ready(&mut self) -> bool {
        let Some(deadline_at) = self.prepared_connections_deadline_at else {
            return true;
        };

        match prepared_audio_connections_ready() {
            Ok(true) => {
                self.prepared_connections_deadline_at = None;
                true
            }
            Ok(false) if std::time::Instant::now() < deadline_at => false,
            Ok(false) => {
                warn!("prepared audio connection readiness wait timed out");
                self.prepared_connections_deadline_at = None;
                true
            }
            Err(err) => {
                warn!(error = %err, "prepared audio connection readiness check failed");
                self.prepared_connections_deadline_at = None;
                true
            }
        }
    }

    fn rebuild_prepared_connections_for_view(&mut self, view: &ReceiverView) {
        let prepared_device_ids = prepared_device_ids_for_view(view);
        rebuild_prepared_audio_connections(&prepared_device_ids);
        self.prepared_connections_deadline_at = if prepared_device_ids.is_empty() {
            None
        } else {
            Some(
                std::time::Instant::now()
                    + std::time::Duration::from_millis(PREPARED_CONNECT_WAIT_TIMEOUT_MS),
            )
        };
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
    info!("running startup compatibility refresh");
    control.refresh_compatibility_environment(probe_gateway);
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
        let previous_state = self.control.view().state;
        self.control.poll_active_session();
        let polled_view = self.control.view();
        let _ = persist_streaming_recent_device_on_transition(
            previous_state,
            &polled_view,
            &self.recent_store,
        );

        let tray_active = self.tray_active();
        let mut view = polled_view;
        if let Some(delay) = active_session_poll_delay(&view) {
            ui.ctx().request_repaint_after(delay);
        }
        if !self.prepared_connections_ready() && view.state == SessionState::Ready {
            view.connection_actions_enabled = false;
            view.status_text = "Preparing audio path. Connect will unlock shortly.".to_string();
            ui.ctx().request_repaint();
        }
        if !self.cjk_fonts_installed && view_requires_cjk_fonts(&view) {
            install_app_fonts(ui.ctx(), true);
            self.cjk_fonts_installed = true;
            ui.ctx().request_repaint();
        }
        let devices = view.devices.clone();
        let actions = components::render_console(ui, &view, tray_active);

        if actions.refresh_clicked {
            self.control.refresh_environment(&self.probe_gateway);
            let refreshed_view = self.control.view();
            self.rebuild_prepared_connections_for_view(&refreshed_view);
        }
        if actions.retry_clicked {
            self.control.retry_last_device(&self.audio_gateway);
            let updated_view = self.control.view();
            let _ = persist_streaming_recent_device(&updated_view, &self.recent_store);
        }
        if actions.disconnect_clicked {
            self.control.disconnect_active_session();
        }
        if actions.hide_clicked {
            if self.ensure_tray_runtime(ui.ctx()) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }
        if let Some(index) = actions.connect_device_index {
            if let Some(device) = devices.get(index) {
                self.control.connect_device(&device.id, &self.audio_gateway);
                let updated_view = self.control.view();
                let _ = persist_streaming_recent_device(&updated_view, &self.recent_store);
                ui.ctx().request_repaint();
            }
        }
    }
}

impl Default for BluetoothReceiverApp {
    fn default() -> Self {
        Self::new()
    }
}

impl eframe::App for BluetoothReceiverApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_tray_commands(&ctx);
        let close_requested = ctx.input(|input| input.viewport().close_requested());
        if close_requested && !self.quit_requested {
            let _ = self.ensure_tray_runtime(&ctx);
        }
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

impl Drop for BluetoothReceiverApp {
    fn drop(&mut self) {
        clear_prepared_audio_connections();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CJK_FONT_NAME, MONO_FONT_NAME, UI_FONT_NAME, active_session_poll_delay,
        build_app_font_definitions, contains_non_ascii, persist_streaming_recent_device,
        persist_streaming_recent_device_on_transition, prepared_device_ids_for_view,
        run_startup_refresh_once, should_hide_to_tray, view_requires_cjk_fonts,
    };
    use crate::control::{
        AudioGateway, AudioOpenResult, AudioPlaybackStatus, ProbeGateway, ReceiverControl,
    };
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
        fn run_compatibility_probe(&self) -> Result<ProbeReport, PrototypeError> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(self.report.clone())
        }

        fn discover_candidate_devices(&self) -> Result<Vec<DeviceSummary>, PrototypeError> {
            Ok(self.devices.clone())
        }

        fn run_startup_probe(&self) -> Result<(ProbeReport, Vec<DeviceSummary>), PrototypeError> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok((self.report.clone(), self.devices.clone()))
        }
    }

    struct FakeAudioGateway;

    struct FakeAudioSession;

    impl crate::control::AudioSession for FakeAudioSession {
        fn playback_status(&self) -> Result<AudioPlaybackStatus, PrototypeError> {
            Ok(AudioPlaybackStatus::StreamingReady)
        }

        fn is_open(&self) -> Result<bool, PrototypeError> {
            Ok(true)
        }

        fn close(&mut self) -> Result<(), PrototypeError> {
            Ok(())
        }
    }

    impl AudioGateway for FakeAudioGateway {
        fn open_audio_session(&self, _device_id: &str) -> Result<AudioOpenResult, PrototypeError> {
            Ok(AudioOpenResult::Ready(Box::new(FakeAudioSession)))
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
    fn build_app_font_definitions_registers_base_and_optional_cjk_fonts() {
        let fonts = build_app_font_definitions(
            Some(vec![1, 2, 3]),
            Some(vec![4, 5, 6]),
            Some(vec![7, 8, 9]),
        );

        assert!(fonts.font_data.contains_key(UI_FONT_NAME));
        assert!(fonts.font_data.contains_key(MONO_FONT_NAME));
        assert!(fonts.font_data.contains_key(CJK_FONT_NAME));
        assert_eq!(
            fonts.families[&eframe::egui::FontFamily::Proportional][0],
            UI_FONT_NAME
        );
        assert_eq!(
            fonts.families[&eframe::egui::FontFamily::Monospace][0],
            MONO_FONT_NAME
        );
        assert_eq!(
            fonts.families[&eframe::egui::FontFamily::Proportional]
                .last()
                .expect("cjk font should be appended"),
            CJK_FONT_NAME
        );
    }

    #[test]
    fn contains_non_ascii_detects_cjk_content() {
        assert!(contains_non_ascii("绘守子的iPhone"));
        assert!(!contains_non_ascii("Pixel 9"));
    }

    #[test]
    fn view_requires_cjk_fonts_checks_dynamic_view_content() {
        let ascii_view = crate::control::ReceiverView {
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
            connection_actions_enabled: true,
            awaiting_playback_confirmation: false,
        };
        let cjk_view = crate::control::ReceiverView {
            devices: vec![DeviceSummary {
                id: "device-2".to_string(),
                name: "绘守子的iPhone".to_string(),
                is_paired: true,
            }],
            ..ascii_view.clone()
        };

        assert!(!view_requires_cjk_fonts(&ascii_view));
        assert!(view_requires_cjk_fonts(&cjk_view));
    }

    #[test]
    fn prepared_device_ids_for_view_prefers_recommended_device() {
        let view = crate::control::ReceiverView {
            state: SessionState::Ready,
            status_text: String::new(),
            retry_attempts: 0,
            probe_report: None,
            diagnostics: Vec::new(),
            devices: vec![
                DeviceSummary {
                    id: "device-1".to_string(),
                    name: "Pixel 9".to_string(),
                    is_paired: true,
                },
                DeviceSummary {
                    id: "device-2".to_string(),
                    name: "Galaxy S24".to_string(),
                    is_paired: true,
                },
            ],
            recent_device_name: Some("Galaxy S24".to_string()),
            recommended_device_id: Some("device-2".to_string()),
            connection_actions_enabled: true,
            awaiting_playback_confirmation: false,
        };

        assert_eq!(
            prepared_device_ids_for_view(&view),
            vec!["device-2".to_string()]
        );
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
            connection_actions_enabled: true,
            awaiting_playback_confirmation: false,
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
            connection_actions_enabled: true,
            awaiting_playback_confirmation: false,
        };

        let persisted = persist_streaming_recent_device(&view, &store)
            .expect("non-streaming view should not error");

        assert!(!persisted);
        assert_eq!(
            store.load().expect("missing file should not be fatal"),
            None
        );
    }

    #[test]
    fn persist_streaming_recent_device_on_transition_saves_only_when_entering_streaming() {
        let path = temp_recent_path("app-recent-device-transition");
        let store = RecentDeviceStore::new(path.clone());
        let view = crate::control::ReceiverView {
            state: SessionState::Streaming,
            status_text: "Streaming from Pixel 9.".to_string(),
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
            connection_actions_enabled: true,
            awaiting_playback_confirmation: false,
        };

        let persisted =
            persist_streaming_recent_device_on_transition(SessionState::Connecting, &view, &store)
                .expect("transition into streaming should persist");
        assert!(persisted);

        let skipped =
            persist_streaming_recent_device_on_transition(SessionState::Streaming, &view, &store)
                .expect("already-streaming should skip duplicate persist");
        assert!(!skipped);

        let loaded = store.load().expect("saved recent device should load");
        assert_eq!(
            loaded,
            Some(RecentDevice {
                id: "device-1".to_string(),
                name: "Pixel 9".to_string(),
            })
        );

        let _ = fs::remove_file(path);
    }

    fn base_receiver_view_for_poll_delay(state: SessionState) -> crate::control::ReceiverView {
        crate::control::ReceiverView {
            state,
            status_text: String::new(),
            retry_attempts: 0,
            probe_report: None,
            diagnostics: Vec::new(),
            devices: Vec::new(),
            recent_device_name: None,
            recommended_device_id: None,
            connection_actions_enabled: true,
            awaiting_playback_confirmation: false,
        }
    }

    #[test]
    fn active_session_poll_delay_is_scheduled_for_streaming_view() {
        let view = base_receiver_view_for_poll_delay(SessionState::Streaming);

        assert_eq!(
            active_session_poll_delay(&view),
            Some(std::time::Duration::from_millis(250))
        );
    }

    #[test]
    fn active_session_poll_delay_is_not_scheduled_for_ready_view() {
        let view = base_receiver_view_for_poll_delay(SessionState::Ready);

        assert_eq!(active_session_poll_delay(&view), None);
    }
}
