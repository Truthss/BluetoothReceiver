use std::{
    collections::HashSet,
    sync::{Mutex, OnceLock},
    thread,
    time::Duration,
};

use tracing::info;

use crate::diagnostics::PrototypeError;

const READINESS_RECOVERY_CONFIG: ReadinessRecoveryConfig = ReadinessRecoveryConfig {
    max_open_attempts: 3,
    recovery_delay: Duration::from_millis(500),
};

pub trait AudioConnectionSession {
    fn close_session(&self) -> Result<(), PrototypeError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PlaybackReadiness {
    Ready,
    PendingVerification,
    OpenedButNoPlayback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum OpenSessionOutcome<T> {
    Ready(T),
    PendingVerification(T),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ReadinessRecoveryConfig {
    pub(super) max_open_attempts: u8,
    pub(super) recovery_delay: Duration,
}

static STABILIZED_DEVICE_IDS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

pub(super) fn has_stabilized_device(device_id: &str) -> Result<bool, PrototypeError> {
    let devices = STABILIZED_DEVICE_IDS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map_err(|_| PrototypeError::WinRt("audio stabilization state lock failed".to_string()))?;

    Ok(devices.contains(device_id))
}

pub(super) fn mark_device_stabilized(device_id: &str) -> Result<(), PrototypeError> {
    let mut devices = STABILIZED_DEVICE_IDS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map_err(|_| PrototypeError::WinRt("audio stabilization state lock failed".to_string()))?;

    devices.insert(device_id.to_string());
    Ok(())
}

pub(super) fn readiness_recovery_delay_ms() -> u128 {
    READINESS_RECOVERY_CONFIG.recovery_delay.as_millis()
}

fn open_with_readiness_recovery<T>(
    device_id: &str,
    has_stabilized: impl Fn(&str) -> Result<bool, PrototypeError>,
    mut mark_stabilized: impl FnMut(&str) -> Result<(), PrototypeError>,
    config: ReadinessRecoveryConfig,
    mut open_once: impl FnMut(&str, u8) -> Result<T, PrototypeError>,
    mut verify_ready: impl FnMut(&T) -> Result<PlaybackReadiness, PrototypeError>,
    mut close_session: impl FnMut(&T) -> Result<(), PrototypeError>,
) -> Result<OpenSessionOutcome<T>, PrototypeError>
where
    T: AudioConnectionSession,
{
    let max_attempts = if has_stabilized(device_id)? {
        1
    } else {
        config.max_open_attempts.max(1)
    };

    for attempt_index in 1..=max_attempts {
        let session = open_once(device_id, attempt_index)?;
        match verify_ready(&session) {
            Ok(PlaybackReadiness::Ready) => {
                mark_stabilized(device_id)?;
                return Ok(OpenSessionOutcome::Ready(session));
            }
            Ok(PlaybackReadiness::PendingVerification) => {
                return Ok(OpenSessionOutcome::PendingVerification(session));
            }
            Ok(PlaybackReadiness::OpenedButNoPlayback) => {
                info!(
                    device_id,
                    attempt_index, "audio playback recovery closing opened-but-not-ready session"
                );
                close_session(&session)?;
                if attempt_index < max_attempts {
                    if !config.recovery_delay.is_zero() {
                        info!(
                            device_id,
                            attempt_index,
                            next_attempt_index = attempt_index + 1,
                            recovery_delay_ms = config.recovery_delay.as_millis(),
                            "audio playback recovery reconnect scheduled"
                        );
                        thread::sleep(config.recovery_delay);
                    } else {
                        info!(
                            device_id,
                            attempt_index,
                            next_attempt_index = attempt_index + 1,
                            recovery_delay_ms = 0,
                            "audio playback recovery reconnect scheduled"
                        );
                    }
                }
            }
            Err(err) => {
                if let Err(close_err) = close_session(&session) {
                    return Err(PrototypeError::WinRt(format!(
                        "Playback readiness verification failed: {err}; cleanup failed: {close_err}"
                    )));
                }
                return Err(err);
            }
        }
    }

    Err(PrototypeError::WinRt(format!(
        "AudioPlaybackConnection opened without playback readiness after {max_attempts} attempt(s)"
    )))
}

pub fn open_audio_session<T>(
    device_id: &str,
    open_once: impl FnMut(&str, u8) -> Result<T, PrototypeError>,
    verify_ready: impl FnMut(&T) -> Result<PlaybackReadiness, PrototypeError>,
) -> Result<OpenSessionOutcome<T>, PrototypeError>
where
    T: AudioConnectionSession,
{
    open_with_readiness_recovery(
        device_id,
        has_stabilized_device,
        mark_device_stabilized,
        READINESS_RECOVERY_CONFIG,
        open_once,
        verify_ready,
        AudioConnectionSession::close_session,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct FakeAudioSession {
        id: &'static str,
        close_error: Option<&'static str>,
    }

    impl AudioConnectionSession for FakeAudioSession {
        fn close_session(&self) -> Result<(), PrototypeError> {
            if let Some(message) = self.close_error {
                Err(PrototypeError::WinRt(message.to_string()))
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn returns_first_ready_session_for_new_device() {
        let mut opened_attempts = Vec::new();
        let mut marked = false;

        let result = open_with_readiness_recovery(
            "device-1",
            |_| Ok(false),
            |_| {
                marked = true;
                Ok(())
            },
            ReadinessRecoveryConfig {
                max_open_attempts: 2,
                recovery_delay: Duration::ZERO,
            },
            |_, attempt_index| {
                opened_attempts.push(attempt_index);
                Ok(FakeAudioSession {
                    id: "first",
                    close_error: None,
                })
            },
            |_| Ok(PlaybackReadiness::Ready),
            |session| session.close_session(),
        );

        assert!(matches!(result, Ok(OpenSessionOutcome::Ready(session)) if session.id == "first"));
        assert_eq!(opened_attempts, vec![1]);
        assert!(marked);
    }

    #[test]
    fn opens_once_for_stabilized_device() {
        let mut opened_attempts = Vec::new();
        let result = open_with_readiness_recovery(
            "device-1",
            |_| Ok(true),
            |_| Ok(()),
            ReadinessRecoveryConfig {
                max_open_attempts: 2,
                recovery_delay: Duration::ZERO,
            },
            |_, attempt_index| {
                opened_attempts.push(attempt_index);
                Ok(FakeAudioSession {
                    id: "steady-state",
                    close_error: None,
                })
            },
            |_| Ok(PlaybackReadiness::Ready),
            |session| session.close_session(),
        );

        assert!(
            matches!(result, Ok(OpenSessionOutcome::Ready(session)) if session.id == "steady-state")
        );
        assert_eq!(opened_attempts, vec![1]);
    }

    #[test]
    fn stops_when_first_open_fails() {
        let mut opened_attempts = Vec::new();
        let result = open_with_readiness_recovery(
            "device-1",
            |_| Ok(false),
            |_| Ok(()),
            ReadinessRecoveryConfig {
                max_open_attempts: 2,
                recovery_delay: Duration::ZERO,
            },
            |_, attempt_index| -> Result<FakeAudioSession, PrototypeError> {
                opened_attempts.push(attempt_index);
                Err(PrototypeError::WinRt("first open failed".to_string()))
            },
            |_| Ok(PlaybackReadiness::Ready),
            |session| session.close_session(),
        );

        assert!(
            matches!(result, Err(PrototypeError::WinRt(message)) if message == "first open failed")
        );
        assert_eq!(opened_attempts, vec![1]);
    }

    #[test]
    fn stops_when_recovery_close_fails() {
        let mut opened_attempts = Vec::new();
        let result = open_with_readiness_recovery(
            "device-1",
            |_| Ok(false),
            |_| Ok(()),
            ReadinessRecoveryConfig {
                max_open_attempts: 2,
                recovery_delay: Duration::ZERO,
            },
            |_, attempt_index| {
                opened_attempts.push(attempt_index);
                Ok(FakeAudioSession {
                    id: if attempt_index == 1 {
                        "first"
                    } else {
                        "second"
                    },
                    close_error: Some("recovery close failed"),
                })
            },
            |_| Ok(PlaybackReadiness::OpenedButNoPlayback),
            |session| session.close_session(),
        );

        assert!(
            matches!(result, Err(PrototypeError::WinRt(message)) if message == "recovery close failed")
        );
        assert_eq!(opened_attempts, vec![1]);
    }

    #[test]
    fn returns_open_error_from_recovery_attempt_and_does_not_mark_stabilized() {
        let mut marked = false;
        let mut opened_attempts = Vec::new();

        let result = open_with_readiness_recovery(
            "device-1",
            |_| Ok(false),
            |_| {
                marked = true;
                Ok(())
            },
            ReadinessRecoveryConfig {
                max_open_attempts: 2,
                recovery_delay: Duration::ZERO,
            },
            |_, attempt_index| {
                opened_attempts.push(attempt_index);
                if attempt_index == 1 {
                    Ok(FakeAudioSession {
                        id: "first",
                        close_error: None,
                    })
                } else {
                    Err(PrototypeError::WinRt("recovery open failed".to_string()))
                }
            },
            |_| Ok(PlaybackReadiness::OpenedButNoPlayback),
            |session| session.close_session(),
        );

        assert!(
            matches!(result, Err(PrototypeError::WinRt(message)) if message == "recovery open failed")
        );
        assert_eq!(opened_attempts, vec![1, 2]);
        assert!(!marked);
    }

    #[test]
    fn retries_once_when_first_open_reaches_opened_without_playback() {
        let mut opened_attempts = Vec::new();
        let mut closed_sessions = Vec::new();
        let mut marked = false;

        let result = open_with_readiness_recovery(
            "device-1",
            |_| Ok(false),
            |_| {
                marked = true;
                Ok(())
            },
            ReadinessRecoveryConfig {
                max_open_attempts: 2,
                recovery_delay: Duration::ZERO,
            },
            |_, attempt_index| {
                opened_attempts.push(attempt_index);
                Ok(FakeAudioSession {
                    id: if attempt_index == 1 {
                        "first"
                    } else {
                        "second"
                    },
                    close_error: None,
                })
            },
            |session| {
                if session.id == "first" {
                    Ok(PlaybackReadiness::OpenedButNoPlayback)
                } else {
                    Ok(PlaybackReadiness::Ready)
                }
            },
            |session| {
                closed_sessions.push(session.id);
                session.close_session()
            },
        );

        assert!(matches!(result, Ok(OpenSessionOutcome::Ready(session)) if session.id == "second"));
        assert_eq!(opened_attempts, vec![1, 2]);
        assert_eq!(closed_sessions, vec!["first"]);
        assert!(marked);
    }

    #[test]
    fn returns_pending_verification_without_close_retry_or_marking_stabilized() {
        let mut opened_attempts = Vec::new();
        let mut closed_sessions = Vec::new();
        let mut marked = false;

        let result = open_with_readiness_recovery(
            "device-pending-verification",
            |_| Ok(false),
            |_| {
                marked = true;
                Ok(())
            },
            ReadinessRecoveryConfig {
                max_open_attempts: 3,
                recovery_delay: Duration::ZERO,
            },
            |_, attempt_index| {
                opened_attempts.push(attempt_index);
                Ok(FakeAudioSession {
                    id: "first",
                    close_error: None,
                })
            },
            |_| Ok(PlaybackReadiness::PendingVerification),
            |session| {
                closed_sessions.push(session.id);
                session.close_session()
            },
        );

        assert!(
            matches!(result, Ok(OpenSessionOutcome::PendingVerification(session)) if session.id == "first")
        );
        assert_eq!(opened_attempts, vec![1]);
        assert_eq!(closed_sessions, Vec::<&'static str>::new());
        assert!(!marked);
    }

    #[test]
    fn returns_error_and_does_not_mark_stabilized_when_all_attempts_have_no_playback() {
        let mut marked = false;

        let result = open_with_readiness_recovery(
            "device-1",
            |_| Ok(false),
            |_| {
                marked = true;
                Ok(())
            },
            ReadinessRecoveryConfig {
                max_open_attempts: 2,
                recovery_delay: Duration::ZERO,
            },
            |_, attempt_index| {
                Ok(FakeAudioSession {
                    id: if attempt_index == 1 {
                        "first"
                    } else {
                        "second"
                    },
                    close_error: None,
                })
            },
            |_| Ok(PlaybackReadiness::OpenedButNoPlayback),
            |session| session.close_session(),
        );

        assert!(
            matches!(result, Err(PrototypeError::WinRt(message)) if message.contains("opened without playback"))
        );
        assert!(!marked);
    }

    #[test]
    fn reaches_third_open_attempt_before_failing_when_three_attempts_configured() {
        let mut opened_attempts = Vec::new();

        let result = open_with_readiness_recovery(
            "device-1",
            |_| Ok(false),
            |_| Ok(()),
            ReadinessRecoveryConfig {
                max_open_attempts: 3,
                recovery_delay: Duration::ZERO,
            },
            |_, attempt_index| {
                opened_attempts.push(attempt_index);
                Ok(FakeAudioSession {
                    id: "attempt",
                    close_error: None,
                })
            },
            |_| Ok(PlaybackReadiness::OpenedButNoPlayback),
            |session| session.close_session(),
        );

        assert_eq!(opened_attempts, vec![1, 2, 3]);
        assert!(matches!(result, Err(PrototypeError::WinRt(message))
                if message.contains("opened without playback readiness after 3 attempt(s)")));
    }

    #[test]
    fn closes_session_and_returns_error_when_readiness_verifier_fails() {
        let mut closed_sessions = Vec::new();

        let result = open_with_readiness_recovery(
            "device-1",
            |_| Ok(false),
            |_| Ok(()),
            ReadinessRecoveryConfig {
                max_open_attempts: 3,
                recovery_delay: Duration::ZERO,
            },
            |_, _| {
                Ok(FakeAudioSession {
                    id: "first",
                    close_error: None,
                })
            },
            |_| Err(PrototypeError::WinRt("session probe failed".to_string())),
            |session| {
                closed_sessions.push(session.id);
                session.close_session()
            },
        );

        assert!(
            matches!(result, Err(PrototypeError::WinRt(message)) if message == "session probe failed")
        );
        assert_eq!(closed_sessions, vec!["first"]);
    }

    #[test]
    fn returns_combined_error_when_verifier_and_cleanup_both_fail() {
        let result = open_with_readiness_recovery(
            "device-1",
            |_| Ok(false),
            |_| Ok(()),
            ReadinessRecoveryConfig {
                max_open_attempts: 3,
                recovery_delay: Duration::ZERO,
            },
            |_, _| {
                Ok(FakeAudioSession {
                    id: "first",
                    close_error: Some("close after verifier failed"),
                })
            },
            |_| Err(PrototypeError::WinRt("session probe failed".to_string())),
            |session| session.close_session(),
        );

        assert!(matches!(result, Err(PrototypeError::WinRt(message))
                if message.starts_with("Playback readiness verification failed:")
                && message.contains("session probe failed")
                && message.contains("close after verifier failed")));
    }

    #[test]
    fn open_audio_session_retries_three_times_for_new_device_before_failing() {
        let mut opened_attempts = Vec::new();
        let device_id = "device-public-entry-3-attempt-regression";

        let result = open_audio_session(
            device_id,
            |_, attempt_index| {
                opened_attempts.push(attempt_index);
                Ok(FakeAudioSession {
                    id: "public-entry",
                    close_error: None,
                })
            },
            |_| Ok(PlaybackReadiness::OpenedButNoPlayback),
        );

        assert_eq!(opened_attempts, vec![1, 2, 3]);
        assert!(matches!(result, Err(PrototypeError::WinRt(message))
                if message.contains("opened without playback readiness after 3 attempt(s)")));
    }
}
