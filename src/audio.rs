use std::{
    cell::RefCell,
    collections::HashMap,
    io::Write,
    thread,
    time::{Duration, Instant},
};

use windows::Media::Audio::{
    AudioPlaybackConnection, AudioPlaybackConnectionOpenResult,
    AudioPlaybackConnectionOpenResultStatus, AudioPlaybackConnectionState,
};
use windows::{
    Foundation::TypedEventHandler,
    core::{HSTRING, IInspectable},
};

use crate::diagnostics::PrototypeError;
use tracing::{debug, info, warn};

#[path = "audio/session_probe.rs"]
mod session_probe;
#[path = "audio/stabilization.rs"]
mod stabilization;

const DEFAULT_SESSION_PROBE_CONFIG: session_probe::SessionProbeConfig =
    session_probe::SessionProbeConfig {
        sample_count: 6,
        sample_interval: Duration::from_millis(150),
    };

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOpenAttemptMetrics {
    pub attempt_index: u8,
    pub baseline_probe_ms: u128,
    pub create_connection_ms: u128,
    pub start_async_ms: u128,
    pub open_async_ms: u128,
    pub wait_opened_ms: u128,
    pub total_until_opened_ms: u128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOpenMetrics {
    pub attempt_count: u8,
    pub recovery_count: u8,
    pub recovery_delay_ms: u128,
    pub readiness_probe_ms: Option<u128>,
    pub returned_pending_verification: bool,
    pub attempts: Vec<AudioOpenAttemptMetrics>,
}

pub struct AudioSessionHandle {
    connection: AudioPlaybackConnection,
    device_id: String,
    attempt_index: u8,
    endpoint_activity_baseline: session_probe::EndpointActivityBaseline,
    state_changed_token: Option<i64>,
    cleanup_mode: CleanupMode,
    open_metrics: AudioOpenMetrics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CleanupMode {
    Full,
    SessionOnly,
}

struct PreparedAudioConnection {
    connection: AudioPlaybackConnection,
    device_id: String,
    state_changed_token: i64,
}

thread_local! {
    static PREPARED_AUDIO_CONNECTIONS: RefCell<HashMap<String, PreparedAudioConnection>> =
        RefCell::new(HashMap::new());
}

pub enum AudioOpenOutcome {
    Ready(AudioSessionHandle),
    PendingVerification(AudioSessionHandle),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioPlaybackVerificationStatus {
    StreamingReady,
    PendingVerification,
    Closed,
}

impl stabilization::AudioConnectionSession for AudioSessionHandle {
    fn close_session(&self) -> Result<(), PrototypeError> {
        self.close()
    }
}

#[derive(Debug, Clone, Copy)]
struct OpenStateWaitConfig {
    max_attempts: u32,
    poll_interval: Duration,
}

impl Default for OpenStateWaitConfig {
    fn default() -> Self {
        Self {
            max_attempts: 20,
            poll_interval: Duration::from_millis(100),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ReadyWaitConfig {
    timeout: Duration,
    poll_interval: Duration,
}

impl Default for ReadyWaitConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(2),
            poll_interval: Duration::from_millis(50),
        }
    }
}

impl AudioSessionHandle {
    pub fn current_state(&self) -> Result<AudioPlaybackConnectionState, PrototypeError> {
        self.connection.State().map_err(|err| {
            PrototypeError::WinRt(format!("AudioPlaybackConnection::State failed: {err}"))
        })
    }

    pub fn close(&self) -> Result<(), PrototypeError> {
        info!(
            device_id = self.device_id.as_str(),
            "closing audio playback connection"
        );
        match self.cleanup_mode {
            CleanupMode::Full => remove_handler_then_close(&self.connection, self.state_changed_token),
            CleanupMode::SessionOnly => close_connection_only(&self.connection),
        }
    }

    pub fn playback_verification_status(
        &self,
    ) -> Result<AudioPlaybackVerificationStatus, PrototypeError> {
        if self.current_state()? != AudioPlaybackConnectionState::Opened {
            return Ok(AudioPlaybackVerificationStatus::Closed);
        }

        let readiness = verify_playback_readiness(self)?;
        map_playback_readiness_to_verification_status(self.device_id.as_str(), readiness)
    }

    pub fn open_metrics(&self) -> &AudioOpenMetrics {
        &self.open_metrics
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReadinessLogEvidence {
    probe_executed: bool,
    probe_verdict: Option<session_probe::SessionProbeVerdict>,
    matching_session_count: Option<u32>,
    active_matching_session_count: Option<u32>,
    active_endpoint_session_count: Option<u32>,
    new_active_endpoint_session_count: Option<u32>,
}

fn map_playback_readiness_to_verification_status(
    device_id: &str,
    readiness: stabilization::PlaybackReadiness,
) -> Result<AudioPlaybackVerificationStatus, PrototypeError> {
    match readiness {
        stabilization::PlaybackReadiness::Ready => {
            stabilization::mark_device_stabilized(device_id)?;
            Ok(AudioPlaybackVerificationStatus::StreamingReady)
        }
        stabilization::PlaybackReadiness::PendingVerification
        | stabilization::PlaybackReadiness::OpenedButNoPlayback => {
            Ok(AudioPlaybackVerificationStatus::PendingVerification)
        }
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

fn run_close_sequence(
    mut remove_handler: impl FnMut() -> Result<(), PrototypeError>,
    mut close_connection: impl FnMut() -> Result<(), PrototypeError>,
) -> Result<(), PrototypeError> {
    let remove_error = remove_handler().err();
    let close_error = close_connection().err();

    match (remove_error, close_error) {
        (None, None) => Ok(()),
        (Some(remove_error), None) => Err(remove_error),
        (None, Some(close_error)) => Err(close_error),
        (Some(remove_error), Some(close_error)) => Err(PrototypeError::WinRt(format!(
            "AudioPlaybackConnection cleanup failed: remove_state_changed={remove_error}; close={close_error}"
        ))),
    }
}

fn remove_handler_then_close(
    connection: &AudioPlaybackConnection,
    state_changed_token: Option<i64>,
) -> Result<(), PrototypeError> {
    run_close_sequence(
        || {
            if let Some(token) = state_changed_token {
                connection.RemoveStateChanged(token).map_err(|err| {
                    PrototypeError::WinRt(format!(
                        "AudioPlaybackConnection::RemoveStateChanged failed: {err}"
                    ))
                })?;
            }
            Ok(())
        },
        || {
            connection.Close().map_err(|err| {
                PrototypeError::WinRt(format!("AudioPlaybackConnection::Close failed: {err}"))
            })
        },
    )
}

fn close_without_handler_cleanup(connection: &AudioPlaybackConnection) {
    let _ = connection.Close();
}

fn close_connection_only(connection: &AudioPlaybackConnection) -> Result<(), PrototypeError> {
    connection.Close().map_err(|err| {
        PrototypeError::WinRt(format!("AudioPlaybackConnection::Close failed: {err}"))
    })
}

fn attempt_label_for_index(attempt_index: u8) -> &'static str {
    if attempt_index == 1 {
        "initial"
    } else {
        "recovery"
    }
}

fn create_audio_connection(device_id: &str) -> Result<AudioPlaybackConnection, PrototypeError> {
    let id = HSTRING::from(device_id);
    AudioPlaybackConnection::TryCreateFromId(&id).map_err(|err| {
        PrototypeError::WinRt(format!(
            "AudioPlaybackConnection::TryCreateFromId failed: {err}"
        ))
    })
}

fn register_state_changed_handler(
    device_id: &str,
    attempt_index: u8,
    attempt_label: &str,
    connection: &AudioPlaybackConnection,
) -> Result<i64, PrototypeError> {
    let device_id = device_id.to_string();
    let attempt_label = attempt_label.to_string();
    let handler =
        TypedEventHandler::<AudioPlaybackConnection, IInspectable>::new(move |sender, _args| {
            if let Some(connection) = sender.as_ref() {
                match connection.State() {
                    Ok(state) => {
                        info!(
                            device_id = device_id.as_str(),
                            attempt_index,
                            attempt_label = attempt_label.as_str(),
                            ?state,
                            "audio playback connection state changed"
                        );
                    }
                    Err(err) => {
                        warn!(
                            device_id = device_id.as_str(),
                            attempt_index,
                            attempt_label = attempt_label.as_str(),
                            error = %err,
                            "audio playback connection state changed read failed"
                        );
                    }
                }
            } else {
                warn!(
                    device_id = device_id.as_str(),
                    attempt_index,
                    attempt_label = attempt_label.as_str(),
                    "audio playback connection state changed without sender"
                );
            }
            Ok(())
        });

    connection.StateChanged(&handler).map_err(|err| {
        PrototypeError::WinRt(format!(
            "AudioPlaybackConnection::StateChanged registration failed: {err}"
        ))
    })
}

fn log_stage_finished(device_id: &str, attempt_label: &str, stage: &str, started_at: Instant) {
    info!(
        device_id,
        attempt_label,
        stage,
        elapsed_ms = started_at.elapsed().as_millis(),
        "audio playback connection stage completed"
    );
}

fn start_audio_connection(
    device_id: &str,
    attempt_label: &str,
    connection: &AudioPlaybackConnection,
) -> Result<u128, PrototypeError> {
    let stage_started_at = Instant::now();
    info!(
        device_id,
        attempt_label, "starting audio playback connection"
    );
    let start_action = connection.StartAsync().map_err(|err| {
        PrototypeError::WinRt(format!("AudioPlaybackConnection::StartAsync failed: {err}"))
    })?;
    pollster::block_on(start_action).map_err(|err| {
        PrototypeError::WinRt(format!("AudioPlaybackConnection::StartAsync failed: {err}"))
    })?;
    log_stage_finished(device_id, attempt_label, "StartAsync", stage_started_at);
    Ok(stage_started_at.elapsed().as_millis())
}

fn log_state_after_start(
    device_id: &str,
    attempt_label: &str,
    connection: &AudioPlaybackConnection,
) -> Result<(), PrototypeError> {
    let current_state = connection.State().map_err(|err| {
        PrototypeError::WinRt(format!(
            "AudioPlaybackConnection::State failed after start: {err}"
        ))
    })?;
    info!(
        device_id,
        attempt_label,
        ?current_state,
        "audio playback connection state after start"
    );
    Ok(())
}

fn open_audio_connection(
    device_id: &str,
    attempt_label: &str,
    connection: &AudioPlaybackConnection,
) -> Result<u128, PrototypeError> {
    let stage_started_at = Instant::now();
    info!(
        device_id,
        attempt_label, "opening audio playback connection"
    );
    let open_operation = connection.OpenAsync().map_err(|err| {
        PrototypeError::WinRt(format!("AudioPlaybackConnection::OpenAsync failed: {err}"))
    })?;
    let open_result = pollster::block_on(open_operation).map_err(|err| {
        PrototypeError::WinRt(format!("AudioPlaybackConnection::OpenAsync failed: {err}"))
    })?;
    log_stage_finished(device_id, attempt_label, "OpenAsync", stage_started_at);

    let (status, extended_error) = describe_open_result(&open_result)?;
    info!(
        device_id,
        attempt_label,
        ?status,
        extended_error,
        "audio playback connection open completed"
    );
    map_open_result_status(status, &extended_error).inspect_err(|err| {
        warn!(device_id, error = %err, "audio playback connection open was not successful");
    })?;
    Ok(stage_started_at.elapsed().as_millis())
}

fn wait_for_opened_state(
    mut read_state: impl FnMut() -> Result<AudioPlaybackConnectionState, PrototypeError>,
    config: OpenStateWaitConfig,
) -> Result<AudioPlaybackConnectionState, PrototypeError> {
    let mut last_state = None;
    let started_at = Instant::now();

    for attempt in 0..config.max_attempts {
        let state = read_state()?;
        last_state = Some(state);
        debug!(
            attempt = attempt + 1,
            max_attempts = config.max_attempts,
            ?state,
            elapsed_ms = started_at.elapsed().as_millis(),
            "audio playback connection open-state poll"
        );
        if state == AudioPlaybackConnectionState::Opened {
            info!(
                attempts = attempt + 1,
                elapsed_ms = started_at.elapsed().as_millis(),
                "audio playback connection reached opened state"
            );
            return Ok(state);
        }

        if attempt + 1 < config.max_attempts {
            thread::sleep(config.poll_interval);
        }
    }

    Err(PrototypeError::WinRt(format!(
        "AudioPlaybackConnection did not reach Opened state before timeout \
         (last_state={:?}, attempts={}, elapsed_ms={})",
        last_state.unwrap_or(AudioPlaybackConnectionState::Closed),
        config.max_attempts,
        started_at.elapsed().as_millis()
    )))
}

fn wait_until_audio_connection_opened(
    connection: &AudioPlaybackConnection,
) -> Result<(AudioPlaybackConnectionState, u128), PrototypeError> {
    let started_at = Instant::now();
    let state = wait_for_opened_state(
        || {
            connection.State().map_err(|err| {
                PrototypeError::WinRt(format!(
                    "AudioPlaybackConnection::State failed after open: {err}"
                ))
            })
        },
        OpenStateWaitConfig::default(),
    )?;
    Ok((state, started_at.elapsed().as_millis()))
}

fn wait_until_ready(
    mut is_ready: impl FnMut() -> Result<bool, PrototypeError>,
    config: ReadyWaitConfig,
) -> Result<bool, PrototypeError> {
    let started_at = Instant::now();

    loop {
        if is_ready()? {
            return Ok(true);
        }

        if started_at.elapsed() >= config.timeout {
            return Ok(false);
        }

        let remaining = config.timeout.saturating_sub(started_at.elapsed());
        if config.poll_interval.is_zero() {
            continue;
        }
        let sleep_for = config.poll_interval.min(remaining);
        thread::sleep(sleep_for);
    }
}

fn open_audio_connection_once(
    device_id: &str,
    attempt_index: u8,
) -> Result<(AudioSessionHandle, AudioOpenAttemptMetrics), PrototypeError> {
    let attempt_label = attempt_label_for_index(attempt_index);
    let full_started_at = Instant::now();
    info!(
        device_id,
        attempt_label, "creating audio playback connection"
    );

    let baseline_started_at = Instant::now();
    let endpoint_activity_baseline = session_probe::read_endpoint_activity_baseline()?;
    let baseline_probe_ms = baseline_started_at.elapsed().as_millis();

    let create_started_at = Instant::now();
    let connection = create_audio_connection(device_id)?;
    let create_connection_ms = create_started_at.elapsed().as_millis();
    log_stage_finished(
        device_id,
        attempt_label,
        "TryCreateFromId",
        create_started_at,
    );

    let state_changed_token =
        register_state_changed_handler(device_id, attempt_index, attempt_label, &connection)
            .inspect_err(|_| close_without_handler_cleanup(&connection))
            .map(Some)?;
    let (current_state, start_async_ms, open_async_ms, wait_opened_ms) =
        match (|| -> Result<(AudioPlaybackConnectionState, u128, u128, u128), PrototypeError> {
            let start_async_ms = start_audio_connection(device_id, attempt_label, &connection)?;
        log_state_after_start(device_id, attempt_label, &connection)?;
            let open_async_ms = open_audio_connection(device_id, attempt_label, &connection)?;
            let (current_state, wait_opened_ms) = wait_until_audio_connection_opened(&connection)?;
            Ok((current_state, start_async_ms, open_async_ms, wait_opened_ms))
        })() {
        Ok(metrics) => metrics,
        Err(error) => {
            if let Err(cleanup_error) = remove_handler_then_close(&connection, state_changed_token)
            {
                warn!(
                    device_id,
                    attempt_index,
                    attempt_label,
                    error = %cleanup_error,
                    "audio playback connection cleanup after setup failure failed"
                );
            }
            return Err(error);
        }
    };
    info!(
        device_id,
        attempt_label,
        ?current_state,
        total_elapsed_ms = full_started_at.elapsed().as_millis(),
        "audio playback connection ready"
    );

    let attempt_metrics = AudioOpenAttemptMetrics {
        attempt_index,
        baseline_probe_ms,
        create_connection_ms,
        start_async_ms,
        open_async_ms,
        wait_opened_ms,
        total_until_opened_ms: full_started_at.elapsed().as_millis(),
    };

    Ok((
        AudioSessionHandle {
            connection,
            device_id: device_id.to_string(),
            attempt_index,
            endpoint_activity_baseline,
            state_changed_token,
            cleanup_mode: CleanupMode::Full,
            open_metrics: AudioOpenMetrics {
                attempt_count: 0,
                recovery_count: 0,
                recovery_delay_ms: 0,
                readiness_probe_ms: None,
                returned_pending_verification: false,
                attempts: Vec::new(),
            },
        },
        attempt_metrics,
    ))
}

fn prepare_audio_connection(device_id: &str) -> Result<PreparedAudioConnection, PrototypeError> {
    let started_at = Instant::now();
    info!(device_id, "preparing audio playback connection");
    trace_prepare_breadcrumb(device_id, "prepare:start");

    trace_prepare_breadcrumb(device_id, "prepare:before_create");
    let connection = create_audio_connection(device_id)?;
    trace_prepare_breadcrumb(device_id, "prepare:after_create");
    let state_changed_token =
        register_state_changed_handler(device_id, 0, "prepared", &connection)
            .inspect_err(|_| close_without_handler_cleanup(&connection))?;
    trace_prepare_breadcrumb(device_id, "prepare:after_register_handler");

    let prepare_result = (|| -> Result<(), PrototypeError> {
        trace_prepare_breadcrumb(device_id, "prepare:before_start");
        let _ = start_audio_connection(device_id, "prepared", &connection)?;
        trace_prepare_breadcrumb(device_id, "prepare:after_start");
        log_state_after_start(device_id, "prepared", &connection)?;
        trace_prepare_breadcrumb(device_id, "prepare:after_state_log");
        let _ = open_audio_connection(device_id, "prepared", &connection)?;
        trace_prepare_breadcrumb(device_id, "prepare:after_open");
        let _ = wait_until_audio_connection_opened(&connection)?;
        trace_prepare_breadcrumb(device_id, "prepare:after_wait_opened");
        Ok(())
    })();

    if let Err(err) = prepare_result {
        if let Err(cleanup_err) = remove_handler_then_close(&connection, Some(state_changed_token)) {
            warn!(
                device_id,
                error = %cleanup_err,
                "prepared audio playback connection cleanup failed after prepare error"
            );
        }
        return Err(err);
    }

    info!(
        device_id,
        total_elapsed_ms = started_at.elapsed().as_millis(),
        "prepared audio playback connection ready"
    );
    trace_prepare_breadcrumb(device_id, "prepare:done");

    Ok(PreparedAudioConnection {
        connection,
        device_id: device_id.to_string(),
        state_changed_token,
    })
}

fn trace_prepare_breadcrumb(device_id: &str, step: &str) {
    if std::env::var_os("BLUETOOTH_RECEIVER_PERF_TRACE").is_none() {
        return;
    }

    let _ = std::fs::create_dir_all("target/perf");
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("target/perf/perf-trace.log")
    else {
        return;
    };
    let _ = writeln!(file, "{device_id}:{step}");
}

fn dispose_prepared_audio_connection(prepared: PreparedAudioConnection) {
    info!(
        device_id = prepared.device_id.as_str(),
        "disposing prepared audio playback connection"
    );
    if let Err(err) = remove_handler_then_close(&prepared.connection, Some(prepared.state_changed_token))
    {
        warn!(
            device_id = prepared.device_id.as_str(),
            error = %err,
            "prepared audio playback connection dispose failed"
        );
    }
}

fn open_prepared_audio_connection_once(
    prepared: PreparedAudioConnection,
    attempt_index: u8,
) -> Result<(AudioSessionHandle, AudioOpenAttemptMetrics), PrototypeError> {
    let device_id = prepared.device_id.as_str();
    let attempt_label = "prepared";
    let full_started_at = Instant::now();
    info!(
        device_id,
        attempt_index,
        attempt_label,
        "opening prepared audio playback connection"
    );

    let baseline_started_at = Instant::now();
    let endpoint_activity_baseline = session_probe::read_endpoint_activity_baseline()?;
    let baseline_probe_ms = baseline_started_at.elapsed().as_millis();

    let (current_state, wait_opened_ms) = wait_until_audio_connection_opened(&prepared.connection)?;

    info!(
        device_id,
        attempt_index,
        attempt_label,
        ?current_state,
        total_elapsed_ms = full_started_at.elapsed().as_millis(),
        "prepared audio playback connection opened"
    );

    let attempt_metrics = AudioOpenAttemptMetrics {
        attempt_index,
        baseline_probe_ms,
        create_connection_ms: 0,
        start_async_ms: 0,
        open_async_ms: 0,
        wait_opened_ms,
        total_until_opened_ms: full_started_at.elapsed().as_millis(),
    };

    Ok((
        AudioSessionHandle {
            connection: prepared.connection,
            device_id: prepared.device_id,
            attempt_index,
            endpoint_activity_baseline,
            state_changed_token: Some(prepared.state_changed_token),
            cleanup_mode: CleanupMode::Full,
            open_metrics: AudioOpenMetrics {
                attempt_count: 0,
                recovery_count: 0,
                recovery_delay_ms: 0,
                readiness_probe_ms: None,
                returned_pending_verification: false,
                attempts: Vec::new(),
            },
        },
        attempt_metrics,
    ))
}

pub fn clear_prepared_audio_connections() {
    PREPARED_AUDIO_CONNECTIONS.with(|registry| {
        let stale = registry
            .borrow_mut()
            .drain()
            .map(|(_, prepared)| prepared)
            .collect::<Vec<_>>();
        for prepared in stale {
            dispose_prepared_audio_connection(prepared);
        }
    });
}

pub fn rebuild_prepared_audio_connections(device_ids: &[String]) {
    clear_prepared_audio_connections();
    PREPARED_AUDIO_CONNECTIONS.with(|registry| {
        let mut registry = registry.borrow_mut();
        for device_id in device_ids {
            match prepare_audio_connection(device_id) {
                Ok(prepared) => {
                    registry.insert(device_id.clone(), prepared);
                }
                Err(err) => {
                    warn!(
                        device_id = device_id.as_str(),
                        error = %err,
                        "prepared audio playback connection failed"
                    );
                }
            }
        }
    });
}

pub fn prepared_audio_connections_ready() -> Result<bool, PrototypeError> {
    PREPARED_AUDIO_CONNECTIONS.with(|registry| {
        let registry = registry.borrow();
        if registry.is_empty() {
            return Ok(true);
        }

        for prepared in registry.values() {
            let state = prepared.connection.State().map_err(|err| {
                PrototypeError::WinRt(format!(
                    "AudioPlaybackConnection::State failed for prepared connection: {err}"
                ))
            })?;
            if state != AudioPlaybackConnectionState::Opened {
                return Ok(false);
            }
        }

        Ok(true)
    })
}

pub fn wait_for_prepared_audio_connections_ready(
    timeout: Duration,
) -> Result<bool, PrototypeError> {
    let started_at = Instant::now();
    let ready = wait_until_ready(
        prepared_audio_connections_ready,
        ReadyWaitConfig {
            timeout,
            ..ReadyWaitConfig::default()
        },
    )?;
    info!(
        ready,
        elapsed_ms = started_at.elapsed().as_millis(),
        timeout_ms = timeout.as_millis(),
        "prepared audio connection readiness wait finished"
    );
    Ok(ready)
}

fn build_readiness_log_evidence(
    current_state: AudioPlaybackConnectionState,
    probe_evidence: Option<session_probe::SessionProbeEvidence>,
) -> ReadinessLogEvidence {
    if current_state != AudioPlaybackConnectionState::Opened {
        return ReadinessLogEvidence {
            probe_executed: false,
            probe_verdict: None,
            matching_session_count: None,
            active_matching_session_count: None,
            active_endpoint_session_count: None,
            new_active_endpoint_session_count: None,
        };
    }

    match probe_evidence {
        Some(evidence) => ReadinessLogEvidence {
            probe_executed: true,
            probe_verdict: Some(evidence.verdict),
            matching_session_count: Some(evidence.snapshot.matching_session_count),
            active_matching_session_count: Some(evidence.snapshot.active_matching_session_count),
            active_endpoint_session_count: Some(
                evidence.endpoint_snapshot.active_process_ids.len() as u32,
            ),
            new_active_endpoint_session_count: Some(evidence.new_active_endpoint_session_count),
        },
        None => ReadinessLogEvidence {
            probe_executed: true,
            probe_verdict: None,
            matching_session_count: None,
            active_matching_session_count: None,
            active_endpoint_session_count: None,
            new_active_endpoint_session_count: None,
        },
    }
}

fn evaluate_opened_state_with_probe_verdict(
    current_state: AudioPlaybackConnectionState,
    probe_verdict: session_probe::SessionProbeVerdict,
) -> stabilization::PlaybackReadiness {
    if current_state != AudioPlaybackConnectionState::Opened {
        return stabilization::PlaybackReadiness::OpenedButNoPlayback;
    }

    match probe_verdict {
        session_probe::SessionProbeVerdict::ActiveMatchingSession => {
            stabilization::PlaybackReadiness::Ready
        }
        session_probe::SessionProbeVerdict::EndpointActiveWithoutProcessMatch => {
            stabilization::PlaybackReadiness::Ready
        }
        session_probe::SessionProbeVerdict::MatchingSessionInactive => {
            stabilization::PlaybackReadiness::OpenedButNoPlayback
        }
        session_probe::SessionProbeVerdict::NoMatchingProcessSession => {
            stabilization::PlaybackReadiness::PendingVerification
        }
    }
}

fn evaluate_playback_readiness_with_session_probe(
    current_state: AudioPlaybackConnectionState,
    mut read_session_snapshot: impl FnMut() -> Result<
        Option<session_probe::SessionProbeEvidence>,
        PrototypeError,
    >,
) -> Result<
    (
        stabilization::PlaybackReadiness,
        Option<session_probe::SessionProbeEvidence>,
    ),
    PrototypeError,
> {
    if current_state != AudioPlaybackConnectionState::Opened {
        return Ok((stabilization::PlaybackReadiness::OpenedButNoPlayback, None));
    }

    let probe_evidence = read_session_snapshot()?;
    let readiness = match probe_evidence {
        Some(ref evidence) => {
            evaluate_opened_state_with_probe_verdict(current_state, evidence.verdict)
        }
        None => stabilization::PlaybackReadiness::PendingVerification,
    };
    Ok((readiness, probe_evidence))
}

fn verify_playback_readiness(
    handle: &AudioSessionHandle,
) -> Result<stabilization::PlaybackReadiness, PrototypeError> {
    let started_at = Instant::now();
    let current_state = handle.current_state()?;
    let (readiness, probe_evidence) =
        evaluate_playback_readiness_with_session_probe(current_state, || {
            session_probe::wait_for_render_session_probe(
                std::process::id(),
                &handle.endpoint_activity_baseline,
                DEFAULT_SESSION_PROBE_CONFIG,
            )
            .map(Some)
        })?;
    let readiness_log_evidence = build_readiness_log_evidence(current_state, probe_evidence);
    info!(
        device_id = handle.device_id.as_str(),
        attempt_index = handle.attempt_index,
        attempt_label = attempt_label_for_index(handle.attempt_index),
        verifier = "current-process-session",
        probe_executed = readiness_log_evidence.probe_executed,
        probe_verdict = ?readiness_log_evidence.probe_verdict,
        matching_session_count = ?readiness_log_evidence.matching_session_count,
        active_matching_session_count = ?readiness_log_evidence.active_matching_session_count,
        active_endpoint_session_count = ?readiness_log_evidence.active_endpoint_session_count,
        new_active_endpoint_session_count = ?readiness_log_evidence.new_active_endpoint_session_count,
        ?current_state,
        ?readiness,
        elapsed_ms = started_at.elapsed().as_millis(),
        "audio playback readiness evaluated"
    );
    Ok(readiness)
}

pub fn open_audio_session(device_id: &str) -> Result<AudioOpenOutcome, PrototypeError> {
    let attempt_metrics = std::sync::Mutex::new(Vec::new());
    let readiness_probe_ms = std::sync::Mutex::new(None);
    let mut prepared_connection = PREPARED_AUDIO_CONNECTIONS.with(|registry| {
        registry.borrow_mut().remove(device_id)
    });
    let open_outcome = stabilization::open_audio_session(
        device_id,
        |device_id, attempt_index| {
            let (handle, metrics) = if attempt_index == 1 {
                if let Some(prepared) = prepared_connection.take() {
                    open_prepared_audio_connection_once(prepared, attempt_index)?
                } else {
                    open_audio_connection_once(device_id, attempt_index)?
                }
            } else {
                open_audio_connection_once(device_id, attempt_index)?
            };
            attempt_metrics
                .lock()
                .map_err(|_| PrototypeError::WinRt("audio attempt metrics lock failed".to_string()))?
                .push(metrics);
            Ok(handle)
        },
        |handle| {
            let started_at = Instant::now();
            let readiness = verify_playback_readiness(handle)?;
            *readiness_probe_ms
                .lock()
                .map_err(|_| {
                    PrototypeError::WinRt("audio readiness metrics lock failed".to_string())
                })? = Some(started_at.elapsed().as_millis());
            Ok(readiness)
        },
    )?;

    let attempts = attempt_metrics
        .into_inner()
        .map_err(|_| PrototypeError::WinRt("audio attempt metrics extraction failed".to_string()))?;
    let readiness_probe_ms = readiness_probe_ms
        .into_inner()
        .map_err(|_| {
            PrototypeError::WinRt("audio readiness metrics extraction failed".to_string())
        })?;
    let recovery_count = attempts.len().saturating_sub(1) as u8;
    let recovery_delay_ms =
        recovery_count as u128 * stabilization::readiness_recovery_delay_ms();

    let attach_metrics = |mut handle: AudioSessionHandle, returned_pending_verification: bool| {
        handle.open_metrics = AudioOpenMetrics {
            attempt_count: attempts.len() as u8,
            recovery_count,
            recovery_delay_ms,
            readiness_probe_ms,
            returned_pending_verification,
            attempts: attempts.clone(),
        };
        handle
    };

    Ok(match open_outcome {
        stabilization::OpenSessionOutcome::Ready(handle) => {
            AudioOpenOutcome::Ready(attach_metrics(handle, false))
        }
        stabilization::OpenSessionOutcome::PendingVerification(handle) => {
            AudioOpenOutcome::PendingVerification(attach_metrics(handle, true))
        }
    })
}

#[cfg(test)]
#[path = "audio/tests.rs"]
mod tests;
