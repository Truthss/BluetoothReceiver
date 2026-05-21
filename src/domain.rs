use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Unsupported,
    NeedsPairing,
    Ready,
    Connecting,
    Streaming,
    RecoverableError,
    TerminalError,
}

impl SessionState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unsupported => "Unsupported",
            Self::NeedsPairing => "Needs Pairing",
            Self::Ready => "Ready",
            Self::Connecting => "Connecting",
            Self::Streaming => "Streaming",
            Self::RecoverableError => "Recoverable Error",
            Self::TerminalError => "Terminal Error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompatibilityIssue {
    WindowsVersionTooOld,
    BluetoothAdapterMissing,
    BluetoothDisabled,
    NoCandidateDevices,
    PortableRuntimeUnsupported,
    ConnectionFailed,
}

impl CompatibilityIssue {
    pub fn message(self) -> &'static str {
        match self {
            Self::WindowsVersionTooOld => {
                "Windows version too old for remote Bluetooth audio playback."
            }
            Self::BluetoothAdapterMissing => "No Bluetooth adapter detected.",
            Self::BluetoothDisabled => "Bluetooth adapter is present but disabled.",
            Self::NoCandidateDevices => "No paired compatible Bluetooth audio devices found.",
            Self::PortableRuntimeUnsupported => {
                "Required Windows runtime capability is unavailable in portable mode."
            }
            Self::ConnectionFailed => "Remote audio connection failed. Re-pair and retry.",
        }
    }
}

impl fmt::Display for CompatibilityIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSummary {
    pub id: String,
    pub name: String,
    pub is_paired: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeReport {
    pub state: SessionState,
    pub issues: Vec<CompatibilityIssue>,
    pub bluetooth_available: bool,
    pub candidate_count: usize,
}

impl ProbeReport {
    pub fn unsupported(issues: Vec<CompatibilityIssue>) -> Self {
        Self {
            state: SessionState::Unsupported,
            issues,
            bluetooth_available: false,
            candidate_count: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionAttempt {
    /// Consecutive failures already observed before this decision is made.
    pub consecutive_failures: u8,
    pub last_issue: Option<CompatibilityIssue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    pub max_immediate_retries: u8,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_immediate_retries: 3,
        }
    }
}

impl RetryPolicy {
    pub fn decide(self, attempt: ConnectionAttempt) -> RetryDecision {
        match attempt.last_issue {
            Some(CompatibilityIssue::WindowsVersionTooOld) => {
                RetryDecision::Blocked(UserAction::CheckWindowsVersion)
            }
            Some(CompatibilityIssue::PortableRuntimeUnsupported) => {
                RetryDecision::Blocked(UserAction::UsePackagedBuild)
            }
            Some(CompatibilityIssue::BluetoothAdapterMissing) => {
                RetryDecision::Blocked(UserAction::PlugInBluetoothAdapter)
            }
            Some(CompatibilityIssue::BluetoothDisabled) => {
                RetryDecision::AskUserRecovery(UserAction::TurnBluetoothOn)
            }
            Some(CompatibilityIssue::NoCandidateDevices) => {
                RetryDecision::AskUserRecovery(UserAction::OpenWindowsBluetoothSettings)
            }
            Some(CompatibilityIssue::ConnectionFailed) | None => {
                if attempt.consecutive_failures < self.max_immediate_retries {
                    RetryDecision::RetryNow
                } else {
                    RetryDecision::AskUserRecovery(UserAction::RepairDevice)
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryDecision {
    RetryNow,
    AskUserRecovery(UserAction),
    Blocked(UserAction),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserAction {
    None,
    Retry,
    TurnBluetoothOn,
    OpenWindowsBluetoothSettings,
    RepairDevice,
    CheckWindowsVersion,
    PlugInBluetoothAdapter,
    UsePackagedBuild,
}

impl UserAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "No Action",
            Self::Retry => "Retry",
            Self::TurnBluetoothOn => "Turn Bluetooth On",
            Self::OpenWindowsBluetoothSettings => "Open Windows Bluetooth Settings",
            Self::RepairDevice => "Remove And Pair Again",
            Self::CheckWindowsVersion => "Check Windows Version",
            Self::PlugInBluetoothAdapter => "Plug In Bluetooth Adapter",
            Self::UsePackagedBuild => "Use Packaged Build",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Info,
    Warning,
    Error,
}

impl DiagnosticSeverity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Info => "Info",
            Self::Warning => "Warning",
            Self::Error => "Error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticEntry {
    pub severity: DiagnosticSeverity,
    pub title: String,
    pub detail: String,
    pub action: UserAction,
}
