use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Unsupported,
    BluetoothDisabled,
    NoCompatibleDevice,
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
            Self::BluetoothDisabled => "Bluetooth Disabled",
            Self::NoCompatibleDevice => "No Compatible Device",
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
            Self::NoCandidateDevices => "No compatible paired Bluetooth audio device found.",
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
