use eframe::egui;
use windows::Media::Audio::AudioPlaybackConnectionState;

use crate::audio::{AudioSessionHandle, open_audio_session};
use crate::diagnostics::render_issue_list;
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
    fn converge_after_probe_failure(&mut self) {
        self.probe_report = None;
        self.devices.clear();
        self.session = PrototypeSession::new();
    }

    fn close_active_session(&mut self) -> Option<String> {
        let handle = self.active_session.take()?;
        match handle.close() {
            Ok(()) => None,
            Err(err) => Some(format!("Failed to close previous audio session: {err}")),
        }
    }

    fn poll_active_session(&mut self) {
        let Some(handle) = self.active_session.as_ref() else {
            return;
        };

        match handle.current_state() {
            Ok(AudioPlaybackConnectionState::Opened) => {}
            Ok(state) => {
                self.active_session = None;
                self.session.mark_disconnected();
                self.status_text =
                    format!("Audio session ended ({state:?}). Returned to retry-ready state.");
            }
            Err(err) => {
                self.active_session = None;
                self.session.mark_recoverable_error();
                self.status_text =
                    format!("Audio session state check failed: {err}. Returned to retry-ready state.");
            }
        }
    }

    fn render_content(&mut self, ui: &mut egui::Ui) {
        self.poll_active_session();

        ui.heading("BluetoothReceiver Prototype");
        ui.label(format!("State: {}", self.session.state().label()));
        ui.label(&self.status_text);

        if ui.button("Refresh Environment").clicked() {
            let close_warning = self.close_active_session();

            match run_startup_probe() {
                Ok((report, devices)) => {
                    let mut status_text =
                        format!("Probe complete: {} candidate device(s).", devices.len());
                    if let Some(close_warning) = close_warning {
                        status_text = format!("{status_text} {close_warning}");
                    }
                    self.status_text = status_text;
                    self.session.sync_from_probe(&report, devices.clone());
                    self.probe_report = Some(report);
                    self.devices = devices;
                }
                Err(err) => {
                    self.converge_after_probe_failure();
                    self.status_text = if let Some(close_warning) = close_warning {
                        format!("Probe failed: {err}. {close_warning}")
                    } else {
                        format!("Probe failed: {err}")
                    };
                }
            }
        }

        if let Some(report) = &self.probe_report {
            if !report.issues.is_empty() {
                ui.separator();
                ui.label("Probe diagnostics:");
                ui.monospace(render_issue_list(&report.issues));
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

#[cfg(test)]
mod tests {
    use super::BluetoothReceiverApp;
    use crate::domain::DeviceSummary;

    #[test]
    fn converge_after_probe_failure_clears_stale_probe_and_session_state() {
        let mut app = BluetoothReceiverApp::default();
        app.probe_report = Some(crate::domain::ProbeReport::unsupported(Vec::new()));
        app.devices = vec![DeviceSummary {
            id: "device-1".to_string(),
            name: "Headphones".to_string(),
            is_paired: true,
        }];
        app.session.set_ready_devices(app.devices.clone());
        assert_eq!(app.session.state().label(), "Ready");

        app.converge_after_probe_failure();

        assert!(app.probe_report.is_none());
        assert!(app.devices.is_empty());
        assert_eq!(app.session.state().label(), "Unsupported");
    }
}
