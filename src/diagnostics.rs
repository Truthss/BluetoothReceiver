use crate::domain::CompatibilityIssue;

#[derive(Debug, thiserror::Error)]
pub enum PrototypeError {
    #[error("WinRT call failed: {0}")]
    WinRt(String),
    #[error("Compatibility issue: {0:?}")]
    Compatibility(CompatibilityIssue),
}

pub fn render_issue_list(issues: &[CompatibilityIssue]) -> String {
    issues
        .iter()
        .map(|issue| format!("- {}", issue.message()))
        .collect::<Vec<_>>()
        .join("\n")
}
