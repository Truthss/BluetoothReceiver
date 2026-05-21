use eframe::egui;

use crate::control::{ReceiverControl, WindowsAudioGateway, WindowsProbeGateway};
use crate::diagnostics::render_issue_list;

pub struct BluetoothReceiverApp {
    control: ReceiverControl,
    probe_gateway: WindowsProbeGateway,
    audio_gateway: WindowsAudioGateway,
}

impl Default for BluetoothReceiverApp {
    fn default() -> Self {
        Self {
            control: ReceiverControl::new(),
            probe_gateway: WindowsProbeGateway,
            audio_gateway: WindowsAudioGateway,
        }
    }
}

impl BluetoothReceiverApp {
    fn render_content(&mut self, ui: &mut egui::Ui) {
        self.control.poll_active_session();

        let view = self.control.view();
        ui.heading("BluetoothReceiver Prototype");
        ui.label(format!("State: {}", view.state.label()));
        ui.label(&view.status_text);

        if ui.button("Refresh Environment").clicked() {
            self.control.refresh_environment(&self.probe_gateway);
        }

        let view = self.control.view();
        if let Some(report) = &view.probe_report {
            if !report.issues.is_empty() {
                ui.separator();
                ui.label("Probe diagnostics:");
                ui.monospace(render_issue_list(&report.issues));
            }
        }

        ui.separator();
        for device in &view.devices {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} ({})",
                    device.name,
                    if device.is_paired {
                        "paired"
                    } else {
                        "not paired"
                    }
                ));
                if ui.button("Connect").clicked() {
                    self.control
                        .connect_device(&device.id, &self.audio_gateway);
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
