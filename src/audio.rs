use windows::Media::Audio::{
    AudioPlaybackConnection,
    AudioPlaybackConnectionOpenResultStatus,
    AudioPlaybackConnectionState,
};
use windows::core::HSTRING;

use crate::diagnostics::PrototypeError;

pub struct AudioSessionHandle {
    connection: AudioPlaybackConnection,
}

impl AudioSessionHandle {
    pub fn current_state(&self) -> Result<AudioPlaybackConnectionState, PrototypeError> {
        self.connection
            .State()
            .map_err(|err| PrototypeError::WinRt(format!("AudioPlaybackConnection::State failed: {err}")))
    }

    pub fn close(self) -> Result<(), PrototypeError> {
        self.connection
            .Close()
            .map_err(|err| PrototypeError::WinRt(format!("AudioPlaybackConnection::Close failed: {err}")))
    }
}

pub fn open_audio_session(device_id: &str) -> Result<AudioSessionHandle, PrototypeError> {
    let id = HSTRING::from(device_id);
    let connection = AudioPlaybackConnection::TryCreateFromId(&id)
        .map_err(|err| PrototypeError::WinRt(format!("AudioPlaybackConnection::TryCreateFromId failed: {err}")))?;

    let start_action = connection
        .StartAsync()
        .map_err(|err| PrototypeError::WinRt(format!("AudioPlaybackConnection::StartAsync failed: {err}")))?;
    pollster::block_on(start_action)
        .map_err(|err| PrototypeError::WinRt(format!("AudioPlaybackConnection::StartAsync failed: {err}")))?;

    let open_operation = connection
        .OpenAsync()
        .map_err(|err| PrototypeError::WinRt(format!("AudioPlaybackConnection::OpenAsync failed: {err}")))?;
    let open_result = pollster::block_on(open_operation)
        .map_err(|err| PrototypeError::WinRt(format!("AudioPlaybackConnection::OpenAsync failed: {err}")))?;

    if open_result
        .Status()
        .map_err(|err| PrototypeError::WinRt(format!("AudioPlaybackConnectionOpenResult::Status failed: {err}")))?
        != AudioPlaybackConnectionOpenResultStatus::Success
    {
        return Err(PrototypeError::Compatibility(
            crate::domain::CompatibilityIssue::ConnectionFailed,
        ));
    }

    Ok(AudioSessionHandle { connection })
}
