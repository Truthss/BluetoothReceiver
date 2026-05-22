use windows::Media::Audio::{
    AudioPlaybackConnection, AudioPlaybackConnectionOpenResultStatus, AudioPlaybackConnectionState,
};
use windows::core::HSTRING;

use crate::diagnostics::PrototypeError;
use crate::domain::CompatibilityIssue;

pub struct AudioSessionHandle {
    connection: AudioPlaybackConnection,
}

impl AudioSessionHandle {
    pub fn current_state(&self) -> Result<AudioPlaybackConnectionState, PrototypeError> {
        self.connection.State().map_err(|err| {
            PrototypeError::WinRt(format!("AudioPlaybackConnection::State failed: {err}"))
        })
    }

    pub fn close(self) -> Result<(), PrototypeError> {
        self.connection.Close().map_err(|err| {
            PrototypeError::WinRt(format!("AudioPlaybackConnection::Close failed: {err}"))
        })
    }
}

fn map_open_result_status(
    status: AudioPlaybackConnectionOpenResultStatus,
) -> Result<(), PrototypeError> {
    if status == AudioPlaybackConnectionOpenResultStatus::Success {
        Ok(())
    } else {
        Err(PrototypeError::Compatibility(
            CompatibilityIssue::ConnectionFailed,
        ))
    }
}

fn close_on_failure(connection: &AudioPlaybackConnection) {
    let _ = connection.Close();
}

pub fn open_audio_session(device_id: &str) -> Result<AudioSessionHandle, PrototypeError> {
    let id = HSTRING::from(device_id);
    let connection = AudioPlaybackConnection::TryCreateFromId(&id).map_err(|err| {
        PrototypeError::WinRt(format!(
            "AudioPlaybackConnection::TryCreateFromId failed: {err}"
        ))
    })?;

    let start_action = connection.StartAsync().map_err(|err| {
        close_on_failure(&connection);
        PrototypeError::WinRt(format!("AudioPlaybackConnection::StartAsync failed: {err}"))
    })?;
    pollster::block_on(start_action).map_err(|err| {
        close_on_failure(&connection);
        PrototypeError::WinRt(format!("AudioPlaybackConnection::StartAsync failed: {err}"))
    })?;

    let open_operation = connection.OpenAsync().map_err(|err| {
        close_on_failure(&connection);
        PrototypeError::WinRt(format!("AudioPlaybackConnection::OpenAsync failed: {err}"))
    })?;
    let open_result = pollster::block_on(open_operation).map_err(|err| {
        close_on_failure(&connection);
        PrototypeError::WinRt(format!("AudioPlaybackConnection::OpenAsync failed: {err}"))
    })?;

    let status = open_result.Status().map_err(|err| {
        close_on_failure(&connection);
        PrototypeError::WinRt(format!(
            "AudioPlaybackConnectionOpenResult::Status failed: {err}"
        ))
    })?;
    map_open_result_status(status).inspect_err(|_| close_on_failure(&connection))?;

    Ok(AudioSessionHandle { connection })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_open_result_status_returns_ok_for_success() {
        assert!(map_open_result_status(AudioPlaybackConnectionOpenResultStatus::Success).is_ok());
    }

    #[test]
    fn map_open_result_status_returns_connection_failed_for_non_success() {
        let result =
            map_open_result_status(AudioPlaybackConnectionOpenResultStatus::UnknownFailure);
        assert!(matches!(
            result,
            Err(PrototypeError::Compatibility(
                CompatibilityIssue::ConnectionFailed
            ))
        ));
    }
}
