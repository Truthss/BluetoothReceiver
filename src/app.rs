use eframe::egui;

use crate::audio::{AudioSessionHandle, open_audio_session};
use crate::domain::{DeviceSummary, ProbeReport};
use crate::probe::run_startup_probe;
use crate::session::PrototypeSession;

pub struct BluetoothReceiverApp {
    probe_report: Option<ProbeReport>,
    devices: Vec<DeviceSummary>,
    session: PrototypeSession,
    active_session: Option<AudioSessionHandle>,
    status_text: String,
}

impl Default for BluetoothReceiverApp {
    fn default() -> Self {
        Self {
            probe_report: None,
            devices: Vec::new(),
            session: PrototypeSession::new(),
            active_session: None,
            status_text: "Press Refresh Environment to probe support.".to_string(),
        }
    }
}

impl BluetoothReceiverApp {
    fn render_content(&mut self, ui: &mut egui::Ui) {
        ui.heading("BluetoothReceiver Prototype");
        ui.label(format!("State: {}", self.session.state().label()));
        ui.label(&self.status_text);

        if ui.button("Refresh Environment").clicked() {
                match run_startup_probe() {
                    Ok((report, devices)) => {
                        self.status_text =
                            format!("Probe complete: {} candidate device(s).", devices.len());
                        self.session.sync_from_probe(&report, devices.clone());
                        self.probe_report = Some(report);
                        self.devices = devices;
                    }
                Err(err) => {
                    self.status_text = format!("Probe failed: {err}");
                }
            }
        }

        ui.separator();
        for device in &self.devices {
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
                    if self.session.begin_connect(&device.id) {
                        match open_audio_session(&device.id) {
                            Ok(handle) => {
                                self.active_session = Some(handle);
                                self.session.mark_streaming();
                                self.status_text = format!("Streaming from {}.", device.name);
                            }
                            Err(err) => {
                                self.session.mark_recoverable_error();
                                self.status_text = format!("Connection failed: {err}");
                            }
                        }
                    } else {
                        self.status_text =
                            format!("Connect skipped for {}: session not ready.", device.name);
                    }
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
