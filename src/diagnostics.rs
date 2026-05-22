use std::sync::OnceLock;

use tracing_subscriber::EnvFilter;

use crate::domain::CompatibilityIssue;

#[derive(Debug, thiserror::Error)]
pub enum PrototypeError {
    #[error("WinRT call failed: {0}")]
    WinRt(String),
    #[error("Compatibility issue: {0}")]
    Compatibility(CompatibilityIssue),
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
