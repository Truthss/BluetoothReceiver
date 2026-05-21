use eframe::egui;
use std::sync::mpsc::Receiver;

use crate::control::{ReceiverControl, WindowsAudioGateway, WindowsProbeGateway};
use crate::diagnostics::render_diagnostics;
use crate::recent::RecentDeviceStore;

pub struct BluetoothReceiverApp {
    control: ReceiverControl,
    probe_gateway: WindowsProbeGateway,
    audio_gateway: WindowsAudioGateway,
    recent_store: RecentDeviceStore,
    tray_receiver: Option<Receiver<crate::tray::TrayCommand>>,
    #[cfg(target_os = "windows")]
    _tray_runtime: Option<crate::tray::TrayRuntime>,
    quit_requested: bool,
}

impl BluetoothReceiverApp {
    pub fn new(
        tray_receiver: Option<Receiver<crate::tray::TrayCommand>>,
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
            quit_requested: false,
        }
    }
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
        self.control.poll_active_session();

        ui.heading("BluetoothReceiver");

        let mut refresh_clicked = false;
        let mut retry_clicked = false;
        let mut hide_clicked = false;
        ui.horizontal(|ui| {
            refresh_clicked = ui.button("Refresh").clicked();
            retry_clicked = ui.button("Retry").clicked();
            hide_clicked = ui.button("Hide Window").clicked();
        });

        if refresh_clicked {
            self.control.refresh_environment(&self.probe_gateway);
        }
        if retry_clicked {
            self.control.retry_last_device(&self.audio_gateway);
        }
        if hide_clicked {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        let view = self.control.view();
        ui.label(format!("State: {}", view.state.label()));
        ui.label(&view.status_text);

        if let Some(name) = &view.recent_device_name {
            ui.label(format!("Recent device: {name}"));
        }

        if !view.diagnostics.is_empty() {
            ui.separator();
            ui.label("Diagnostics:");
            ui.monospace(render_diagnostics(&view.diagnostics));
        }

        ui.separator();
        for device in &view.devices {
            ui.horizontal(|ui| {
                let marker = if view.recommended_device_id.as_deref() == Some(device.id.as_str()) {
                    "recent"
                } else if device.is_paired {
                    "paired"
                } else {
                    "not paired"
                };
                ui.label(format!("{} ({marker})", device.name));
                if ui.button("Connect").clicked() {
                    let pre_connect_recommended =
                        view.recommended_device_id.as_deref() == Some(device.id.as_str());
                    self.control.connect_device(&device.id, &self.audio_gateway);
                    if pre_connect_recommended {
                        let _ = self.recent_store.save(device);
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
