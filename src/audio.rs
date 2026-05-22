use windows::Media::Audio::{
    AudioPlaybackConnection, AudioPlaybackConnectionOpenResult,
    AudioPlaybackConnectionOpenResultStatus, AudioPlaybackConnectionState,
};
use windows::core::HSTRING;

use crate::diagnostics::PrototypeError;
use tracing::{info, warn};

pub struct AudioSessionHandle {
    connection: AudioPlaybackConnection,
}

impl AudioSessionHandle {
    pub fn current_state(&self) -> Result<AudioPlaybackConnectionState, PrototypeError> {
        self.connection.State().map_err(|err| {
            PrototypeError::WinRt(format!("AudioPlaybackConnection::State failed: {err}"))
        })
    }

    pub fn close(&self) -> Result<(), PrototypeError> {
        self.connection.Close().map_err(|err| {
            PrototypeError::WinRt(format!("AudioPlaybackConnection::Close failed: {err}"))
        })
    }
}

fn describe_open_result(
    result: &AudioPlaybackConnectionOpenResult,
) -> Result<(AudioPlaybackConnectionOpenResultStatus, String), PrototypeError> {
    let status = result.Status().map_err(|err| {
        PrototypeError::WinRt(format!(
            "AudioPlaybackConnectionOpenResult::Status failed: {err}"
        ))
    })?;
    let extended_error = result.ExtendedError().map_err(|err| {
        PrototypeError::WinRt(format!(
            "AudioPlaybackConnectionOpenResult::ExtendedError failed: {err}"
        ))
    })?;

    Ok((status, format!("{extended_error:?}")))
}

fn map_open_result_status(
    status: AudioPlaybackConnectionOpenResultStatus,
    extended_error: &str,
) -> Result<(), PrototypeError> {
    if status == AudioPlaybackConnectionOpenResultStatus::Success {
        Ok(())
    } else {
        Err(PrototypeError::WinRt(format!(
            "AudioPlaybackConnection::OpenAsync returned {status:?} (extended_error={extended_error})"
        )))
    }
}

fn close_on_failure(connection: &AudioPlaybackConnection) {
    let _ = connection.Close();
}

pub fn open_audio_session(device_id: &str) -> Result<AudioSessionHandle, PrototypeError> {
    info!(device_id, "creating audio playback connection");
    let id = HSTRING::from(device_id);
    let connection = AudioPlaybackConnection::TryCreateFromId(&id).map_err(|err| {
        PrototypeError::WinRt(format!(
            "AudioPlaybackConnection::TryCreateFromId failed: {err}"
        ))
    })?;

    info!(device_id, "starting audio playback connection");
    let start_action = connection.StartAsync().map_err(|err| {
        close_on_failure(&connection);
        PrototypeError::WinRt(format!("AudioPlaybackConnection::StartAsync failed: {err}"))
    })?;
    pollster::block_on(start_action).map_err(|err| {
        close_on_failure(&connection);
        PrototypeError::WinRt(format!("AudioPlaybackConnection::StartAsync failed: {err}"))
    })?;
    info!(device_id, "audio playback connection start completed");

    info!(device_id, "opening audio playback connection");
    let open_operation = connection.OpenAsync().map_err(|err| {
        close_on_failure(&connection);
        PrototypeError::WinRt(format!("AudioPlaybackConnection::OpenAsync failed: {err}"))
    })?;
    let open_result = pollster::block_on(open_operation).map_err(|err| {
        close_on_failure(&connection);
        PrototypeError::WinRt(format!("AudioPlaybackConnection::OpenAsync failed: {err}"))
    })?;
    let (status, extended_error) = describe_open_result(&open_result).inspect_err(|_| {
        close_on_failure(&connection);
    })?;
    info!(
        device_id,
        ?status,
        extended_error,
        "audio playback connection open completed"
    );
    map_open_result_status(status, &extended_error).inspect_err(|err| {
        warn!(device_id, error = %err, "audio playback connection open was not successful");
        close_on_failure(&connection);
    })?;

    let current_state = connection.State().map_err(|err| {
        close_on_failure(&connection);
        PrototypeError::WinRt(format!(
            "AudioPlaybackConnection::State failed after open: {err}"
        ))
    })?;
    info!(
        device_id,
        ?current_state,
        "audio playback connection state after open"
    );

    Ok(AudioSessionHandle { connection })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_open_result_status_returns_ok_for_success() {
        assert!(
            map_open_result_status(AudioPlaybackConnectionOpenResultStatus::Success, "S_OK")
                .is_ok()
        );
    }

    #[test]
    fn map_open_result_status_returns_detailed_winrt_error_for_non_success() {
        let result = map_open_result_status(
            AudioPlaybackConnectionOpenResultStatus::UnknownFailure,
            "HRESULT(0x80004005)",
        );
        assert!(matches!(result, Err(PrototypeError::WinRt(_))));
    }
}
