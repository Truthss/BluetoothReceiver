use std::time::Duration;

use windows::Media::Audio::{
    AudioPlaybackConnectionOpenResultStatus, AudioPlaybackConnectionState,
};

use super::*;

#[test]
fn wait_for_opened_state_retries_until_connection_is_opened() {
    let mut attempts = 0;

    let result = wait_for_opened_state(
        || {
            attempts += 1;
            if attempts < 3 {
                Ok(AudioPlaybackConnectionState::Closed)
            } else {
                Ok(AudioPlaybackConnectionState::Opened)
            }
        },
        OpenStateWaitConfig {
            max_attempts: 5,
            poll_interval: Duration::ZERO,
        },
    );

    assert!(matches!(
        result,
        Ok(state) if state == AudioPlaybackConnectionState::Opened
    ));
    assert_eq!(attempts, 3);
}

#[test]
fn wait_for_opened_state_times_out_when_connection_never_opens() {
    let result = wait_for_opened_state(
        || Ok(AudioPlaybackConnectionState::Closed),
        OpenStateWaitConfig {
            max_attempts: 2,
            poll_interval: Duration::ZERO,
        },
    );

    assert!(
        matches!(result, Err(PrototypeError::WinRt(message)) if message.contains("did not reach Opened state"))
    );
}

#[test]
fn map_open_result_status_returns_ok_for_success() {
    assert!(
        map_open_result_status(AudioPlaybackConnectionOpenResultStatus::Success, "S_OK").is_ok()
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

#[test]
fn classify_session_probe_snapshot_returns_no_matching_when_counts_are_zero() {
    let verdict =
        session_probe::classify_session_probe_snapshot(&session_probe::SessionProbeSnapshot {
            matching_session_count: 0,
            active_matching_session_count: 0,
        });

    assert_eq!(
        verdict,
        session_probe::SessionProbeVerdict::NoMatchingProcessSession
    );
}

#[test]
fn classify_session_probe_snapshot_returns_matching_inactive_when_active_count_is_zero() {
    let verdict =
        session_probe::classify_session_probe_snapshot(&session_probe::SessionProbeSnapshot {
            matching_session_count: 2,
            active_matching_session_count: 0,
        });

    assert_eq!(
        verdict,
        session_probe::SessionProbeVerdict::MatchingSessionInactive
    );
}

#[test]
fn classify_session_probe_snapshot_returns_active_matching_when_any_active_exists() {
    let verdict =
        session_probe::classify_session_probe_snapshot(&session_probe::SessionProbeSnapshot {
            matching_session_count: 2,
            active_matching_session_count: 1,
        });

    assert_eq!(
        verdict,
        session_probe::SessionProbeVerdict::ActiveMatchingSession
    );
}

#[test]
fn evaluate_opened_state_with_probe_verdict_requires_active_process_session() {
    let readiness = evaluate_opened_state_with_probe_verdict(
        AudioPlaybackConnectionState::Opened,
        session_probe::SessionProbeVerdict::MatchingSessionInactive,
    );

    assert_eq!(
        readiness,
        stabilization::PlaybackReadiness::OpenedButNoPlayback
    );
}

#[test]
fn evaluate_opened_state_with_probe_verdict_marks_ready_when_process_session_is_active() {
    let readiness = evaluate_opened_state_with_probe_verdict(
        AudioPlaybackConnectionState::Opened,
        session_probe::SessionProbeVerdict::ActiveMatchingSession,
    );

    assert_eq!(readiness, stabilization::PlaybackReadiness::Ready);
}

#[test]
fn evaluate_playback_readiness_with_session_probe_short_circuits_when_state_is_not_opened() {
    let mut probe_called = false;
    let (readiness, probe_evidence) = evaluate_playback_readiness_with_session_probe(
        AudioPlaybackConnectionState::Closed,
        || {
            probe_called = true;
            Ok(Some(session_probe::SessionProbeEvidence {
                verdict: session_probe::SessionProbeVerdict::ActiveMatchingSession,
                snapshot: session_probe::SessionProbeSnapshot {
                    matching_session_count: 1,
                    active_matching_session_count: 1,
                },
                endpoint_snapshot: session_probe::EndpointActivitySnapshot {
                    active_process_ids: vec![100],
                },
                new_active_endpoint_session_count: 1,
            }))
        },
    )
    .expect("state-only fallback should not fail");

    assert_eq!(
        readiness,
        stabilization::PlaybackReadiness::OpenedButNoPlayback
    );
    assert!(
        !probe_called,
        "probe should not run when state is not Opened"
    );
    assert!(probe_evidence.is_none());
}

#[test]
fn build_readiness_log_evidence_marks_probe_skipped_when_state_is_not_opened() {
    let evidence = build_readiness_log_evidence(AudioPlaybackConnectionState::Closed, None);

    assert!(!evidence.probe_executed);
    assert!(evidence.probe_verdict.is_none());
    assert!(evidence.matching_session_count.is_none());
    assert!(evidence.active_matching_session_count.is_none());
    assert!(evidence.active_endpoint_session_count.is_none());
    assert!(evidence.new_active_endpoint_session_count.is_none());
}

#[test]
fn build_readiness_log_evidence_marks_probe_executed_without_snapshot_for_opened_state() {
    let evidence = build_readiness_log_evidence(AudioPlaybackConnectionState::Opened, None);

    assert!(evidence.probe_executed);
    assert!(evidence.probe_verdict.is_none());
    assert!(evidence.matching_session_count.is_none());
    assert!(evidence.active_matching_session_count.is_none());
    assert!(evidence.active_endpoint_session_count.is_none());
    assert!(evidence.new_active_endpoint_session_count.is_none());
}

#[test]
fn build_readiness_log_evidence_includes_probe_snapshot_when_available() {
    let probe_evidence = session_probe::SessionProbeEvidence {
        verdict: session_probe::SessionProbeVerdict::ActiveMatchingSession,
        snapshot: session_probe::SessionProbeSnapshot {
            matching_session_count: 2,
            active_matching_session_count: 1,
        },
        endpoint_snapshot: session_probe::EndpointActivitySnapshot {
            active_process_ids: vec![100, 3916],
        },
        new_active_endpoint_session_count: 1,
    };
    let evidence =
        build_readiness_log_evidence(AudioPlaybackConnectionState::Opened, Some(probe_evidence));

    assert!(evidence.probe_executed);
    assert_eq!(
        evidence.probe_verdict,
        Some(session_probe::SessionProbeVerdict::ActiveMatchingSession)
    );
    assert_eq!(evidence.matching_session_count, Some(2));
    assert_eq!(evidence.active_matching_session_count, Some(1));
    assert_eq!(evidence.active_endpoint_session_count, Some(2));
    assert_eq!(evidence.new_active_endpoint_session_count, Some(1));
}

#[test]
fn evaluate_opened_state_with_probe_verdict_returns_pending_verification_for_no_matching_process_session()
 {
    let readiness = evaluate_opened_state_with_probe_verdict(
        AudioPlaybackConnectionState::Opened,
        session_probe::SessionProbeVerdict::NoMatchingProcessSession,
    );

    assert_eq!(
        readiness,
        stabilization::PlaybackReadiness::PendingVerification
    );
}

#[test]
fn evaluate_opened_state_with_probe_verdict_marks_endpoint_fallback_ready() {
    let readiness = evaluate_opened_state_with_probe_verdict(
        AudioPlaybackConnectionState::Opened,
        session_probe::SessionProbeVerdict::EndpointActiveWithoutProcessMatch,
    );

    assert_eq!(readiness, stabilization::PlaybackReadiness::Ready);
}

#[test]
fn evaluate_opened_state_with_probe_verdict_returns_opened_but_no_playback_for_non_opened_state() {
    let readiness = evaluate_opened_state_with_probe_verdict(
        AudioPlaybackConnectionState::Closed,
        session_probe::SessionProbeVerdict::ActiveMatchingSession,
    );

    assert_eq!(
        readiness,
        stabilization::PlaybackReadiness::OpenedButNoPlayback
    );
}

#[test]
fn map_playback_readiness_to_verification_status_marks_device_stabilized_when_ready() {
    let device_id = "audio-tests-later-ready-stabilized-mark";
    assert!(
        !stabilization::has_stabilized_device(device_id)
            .expect("stabilized lookup should succeed before mark")
    );

    let status = map_playback_readiness_to_verification_status(
        device_id,
        stabilization::PlaybackReadiness::Ready,
    )
    .expect("ready status mapping should succeed");

    assert_eq!(status, AudioPlaybackVerificationStatus::StreamingReady);
    assert!(
        stabilization::has_stabilized_device(device_id)
            .expect("stabilized lookup should succeed after mark")
    );
}

#[test]
fn close_cleanup_reports_remove_error_when_close_succeeds() {
    let result = run_close_sequence(
        || Err(PrototypeError::WinRt("remove failed".to_string())),
        || Ok(()),
    );

    assert!(matches!(result, Err(PrototypeError::WinRt(message)) if message == "remove failed"));
}

#[test]
fn close_cleanup_reports_close_error_when_remove_succeeds() {
    let result = run_close_sequence(
        || Ok(()),
        || Err(PrototypeError::WinRt("close failed".to_string())),
    );

    assert!(matches!(result, Err(PrototypeError::WinRt(message)) if message == "close failed"));
}

#[test]
fn close_cleanup_reports_combined_error_when_remove_and_close_both_fail() {
    let result = run_close_sequence(
        || Err(PrototypeError::WinRt("remove failed".to_string())),
        || Err(PrototypeError::WinRt("close failed".to_string())),
    );

    assert!(matches!(
        result,
        Err(PrototypeError::WinRt(message))
            if message.contains("remove failed") && message.contains("close failed")
    ));
}

#[test]
fn close_cleanup_always_runs_close_even_when_remove_fails() {
    let mut close_called = false;
    let _ = run_close_sequence(
        || Err(PrototypeError::WinRt("remove failed".to_string())),
        || {
            close_called = true;
            Ok(())
        },
    );

    assert!(close_called, "Close should still run after remove failure");
}

#[test]
fn wait_until_ready_returns_true_after_predicate_eventually_matches() {
    let mut attempts = 0;

    let ready = wait_until_ready(
        || {
            attempts += 1;
            Ok(attempts >= 3)
        },
        ReadyWaitConfig {
            timeout: Duration::from_millis(10),
            poll_interval: Duration::ZERO,
        },
    )
    .expect("eventual readiness should succeed");

    assert!(ready);
    assert_eq!(attempts, 3);
}

#[test]
fn wait_until_ready_returns_false_when_timeout_expires() {
    let ready = wait_until_ready(
        || Ok(false),
        ReadyWaitConfig {
            timeout: Duration::ZERO,
            poll_interval: Duration::ZERO,
        },
    )
    .expect("timeout should not error");

    assert!(!ready);
}

#[test]
fn prepared_connection_setup_does_not_call_open_async_before_user_connect() {
    let audio_source = include_str!("../audio.rs");
    let prepare_start = audio_source
        .find("fn prepare_audio_connection(")
        .expect("prepare_audio_connection should exist");
    let trace_start = audio_source
        .find("fn trace_prepare_breadcrumb(")
        .expect("trace_prepare_breadcrumb should follow prepare_audio_connection");
    let prepare_body = &audio_source[prepare_start..trace_start];

    assert!(
        prepare_body.contains("start_audio_connection(device_id, \"prepared\", &connection)"),
        "prepared setup should still call StartAsync through start_audio_connection"
    );
    assert!(
        !prepare_body.contains("open_audio_connection(device_id, \"prepared\", &connection)"),
        "prepared setup must not call OpenAsync before the user connect action"
    );
    assert!(
        !prepare_body.contains("wait_until_audio_connection_opened(&connection)"),
        "prepared setup must not wait for Opened before the user connect action"
    );
}
