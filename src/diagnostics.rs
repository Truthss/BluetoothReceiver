use std::sync::OnceLock;

use tracing_subscriber::EnvFilter;

use crate::domain::{
    CompatibilityIssue, DiagnosticEntry, DiagnosticSeverity, UserAction,
};

#[derive(Debug, thiserror::Error)]
pub enum PrototypeError {
    #[error("WinRT call failed: {0}")]
    WinRt(String),
    #[error("Compatibility issue: {0}")]
    Compatibility(CompatibilityIssue),
    #[error("I/O failed: {0}")]
    Io(String),
}

static LOGGING_INITIALIZED: OnceLock<()> = OnceLock::new();

pub fn init_logging() {
    LOGGING_INITIALIZED.get_or_init(|| {
        let filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| EnvFilter::new("error,bluetooth_receiver=info"));

        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(false)
            .compact()
            .try_init();
    });
}

pub fn render_issue_list(issues: &[CompatibilityIssue]) -> String {
    issues
        .iter()
        .map(|issue| format!("- {}", issue.message()))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn diagnostic_for_issue(issue: CompatibilityIssue) -> DiagnosticEntry {
    match issue {
        CompatibilityIssue::WindowsVersionTooOld => DiagnosticEntry {
            severity: DiagnosticSeverity::Error,
            title: "Windows version is too old".to_string(),
            detail: "Remote Bluetooth audio playback requires Windows 10 version 2004 or newer."
                .to_string(),
            action: UserAction::CheckWindowsVersion,
        },
        CompatibilityIssue::BluetoothAdapterMissing => DiagnosticEntry {
            severity: DiagnosticSeverity::Error,
            title: "No Bluetooth adapter was found".to_string(),
            detail: "Connect or enable a Bluetooth adapter, then refresh the environment."
                .to_string(),
            action: UserAction::PlugInBluetoothAdapter,
        },
        CompatibilityIssue::BluetoothDisabled => DiagnosticEntry {
            severity: DiagnosticSeverity::Warning,
            title: "Bluetooth is turned off".to_string(),
            detail: "Turn Bluetooth on in Windows settings, then refresh the device list."
                .to_string(),
            action: UserAction::TurnBluetoothOn,
        },
        CompatibilityIssue::NoCandidateDevices => DiagnosticEntry {
            severity: DiagnosticSeverity::Warning,
            title: "No paired phone was found".to_string(),
            detail: "Pair the Android phone in Windows Bluetooth settings, then refresh."
                .to_string(),
            action: UserAction::OpenWindowsBluetoothSettings,
        },
        CompatibilityIssue::PortableRuntimeUnsupported => DiagnosticEntry {
            severity: DiagnosticSeverity::Error,
            title: "Portable mode cannot access the required Windows API".to_string(),
            detail:
                "This PC requires a packaged build or a reduced receiving-assistant mode."
                    .to_string(),
            action: UserAction::UsePackagedBuild,
        },
        CompatibilityIssue::ConnectionFailed => DiagnosticEntry {
            severity: DiagnosticSeverity::Warning,
            title: "Connection failed".to_string(),
            detail:
                "Remove the phone from Windows Bluetooth settings, pair it again, then retry."
                    .to_string(),
            action: UserAction::RepairDevice,
        },
    }
}

pub fn render_diagnostics(entries: &[DiagnosticEntry]) -> String {
    entries
        .iter()
        .map(|entry| {
            format!(
                "[{}] {}\n{}\nAction: {}",
                entry.severity.label(),
                entry.title,
                entry.detail,
                entry.action.label()
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}
