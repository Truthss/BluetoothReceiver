use std::{collections::HashSet, thread, time::Duration};

use windows::Win32::{
    Foundation::RPC_E_CHANGED_MODE,
    Media::Audio::{
        AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        MMDeviceEnumerator, eMultimedia, eRender,
    },
    System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    },
};
use windows::core::Interface;

use crate::diagnostics::PrototypeError;

#[derive(Debug, Clone, Copy)]
pub(super) struct SessionProbeConfig {
    pub(super) sample_count: u8,
    pub(super) sample_interval: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SessionProbeVerdict {
    ActiveMatchingSession,
    EndpointActiveWithoutProcessMatch,
    MatchingSessionInactive,
    NoMatchingProcessSession,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SessionProbeSnapshot {
    pub(super) matching_session_count: u32,
    pub(super) active_matching_session_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SessionProbeEvidence {
    pub(super) verdict: SessionProbeVerdict,
    pub(super) snapshot: SessionProbeSnapshot,
    pub(super) endpoint_snapshot: EndpointActivitySnapshot,
    pub(super) new_active_endpoint_session_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EndpointActivityBaseline {
    pub(super) active_process_ids: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EndpointActivitySnapshot {
    pub(super) active_process_ids: Vec<u32>,
}

pub(super) fn classify_session_probe_snapshot(
    snapshot: &SessionProbeSnapshot,
) -> SessionProbeVerdict {
    if snapshot.active_matching_session_count > 0 {
        SessionProbeVerdict::ActiveMatchingSession
    } else if snapshot.matching_session_count > 0 {
        SessionProbeVerdict::MatchingSessionInactive
    } else {
        SessionProbeVerdict::NoMatchingProcessSession
    }
}

fn session_probe_verdict_priority(verdict: SessionProbeVerdict) -> u8 {
    match verdict {
        SessionProbeVerdict::NoMatchingProcessSession => 0,
        SessionProbeVerdict::MatchingSessionInactive => 1,
        SessionProbeVerdict::EndpointActiveWithoutProcessMatch => 2,
        SessionProbeVerdict::ActiveMatchingSession => 3,
    }
}

fn choose_stronger_probe_evidence(
    current: Option<SessionProbeEvidence>,
    candidate: SessionProbeEvidence,
) -> SessionProbeEvidence {
    match current {
        Some(current_evidence)
            if session_probe_verdict_priority(current_evidence.verdict)
                >= session_probe_verdict_priority(candidate.verdict) =>
        {
            current_evidence
        }
        _ => candidate,
    }
}

pub(super) fn read_current_process_render_session_snapshot(
    process_id: u32,
) -> Result<SessionProbeSnapshot, PrototypeError> {
    let com_initialized = initialize_com_for_probe()?;
    let result = read_render_session_probe_snapshot_impl(process_id)
        .map(|snapshot| snapshot.process_snapshot);
    if com_initialized {
        unsafe {
            CoUninitialize();
        }
    }
    result
}

pub(super) fn read_endpoint_activity_baseline() -> Result<EndpointActivityBaseline, PrototypeError>
{
    let com_initialized = initialize_com_for_probe()?;
    let result = read_render_session_probe_snapshot_impl(std::process::id()).map(|snapshot| {
        EndpointActivityBaseline {
            active_process_ids: snapshot.endpoint_snapshot.active_process_ids,
        }
    });
    if com_initialized {
        unsafe {
            CoUninitialize();
        }
    }
    result
}

pub(super) fn wait_for_render_session_probe(
    process_id: u32,
    baseline: &EndpointActivityBaseline,
    config: SessionProbeConfig,
) -> Result<SessionProbeEvidence, PrototypeError> {
    let sample_count = config.sample_count.max(1);
    let mut strongest_evidence: Option<SessionProbeEvidence> = None;

    for sample_index in 0..sample_count {
        let snapshot = read_render_session_probe_snapshot(process_id)?;
        let verdict = classify_render_session_probe_snapshot(
            &snapshot.process_snapshot,
            baseline,
            &snapshot.endpoint_snapshot,
        );
        let new_active_endpoint_session_count =
            new_active_endpoint_session_count(baseline, &snapshot.endpoint_snapshot);
        let evidence = SessionProbeEvidence {
            verdict,
            snapshot: snapshot.process_snapshot,
            endpoint_snapshot: snapshot.endpoint_snapshot,
            new_active_endpoint_session_count,
        };
        let evidence_verdict = evidence.verdict;
        strongest_evidence = Some(choose_stronger_probe_evidence(strongest_evidence, evidence));
        if matches!(
            evidence_verdict,
            SessionProbeVerdict::ActiveMatchingSession
                | SessionProbeVerdict::EndpointActiveWithoutProcessMatch
                | SessionProbeVerdict::NoMatchingProcessSession
        ) || sample_index + 1 >= sample_count
        {
            if let Some(strongest) = strongest_evidence {
                return Ok(strongest);
            }
        }

        if !config.sample_interval.is_zero() {
            thread::sleep(config.sample_interval);
        }
    }

    Err(PrototypeError::WinRt(
        "session probe sampling ended without snapshot".to_string(),
    ))
}

pub(super) fn classify_render_session_probe_snapshot(
    process_snapshot: &SessionProbeSnapshot,
    baseline: &EndpointActivityBaseline,
    endpoint_snapshot: &EndpointActivitySnapshot,
) -> SessionProbeVerdict {
    if process_snapshot.active_matching_session_count > 0 {
        return SessionProbeVerdict::ActiveMatchingSession;
    }

    if new_active_endpoint_session_count(baseline, endpoint_snapshot) > 0 {
        return SessionProbeVerdict::EndpointActiveWithoutProcessMatch;
    }

    if process_snapshot.matching_session_count > 0 {
        SessionProbeVerdict::MatchingSessionInactive
    } else {
        SessionProbeVerdict::NoMatchingProcessSession
    }
}

pub(super) fn new_active_endpoint_session_count(
    baseline: &EndpointActivityBaseline,
    snapshot: &EndpointActivitySnapshot,
) -> u32 {
    let baseline_ids = baseline
        .active_process_ids
        .iter()
        .copied()
        .collect::<HashSet<_>>();
    snapshot
        .active_process_ids
        .iter()
        .filter(|process_id| !baseline_ids.contains(process_id))
        .count() as u32
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RenderSessionProbeSnapshot {
    process_snapshot: SessionProbeSnapshot,
    endpoint_snapshot: EndpointActivitySnapshot,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_stronger_probe_evidence_prefers_higher_verdict_priority() {
        let no_matching = SessionProbeEvidence {
            verdict: SessionProbeVerdict::NoMatchingProcessSession,
            snapshot: SessionProbeSnapshot {
                matching_session_count: 0,
                active_matching_session_count: 0,
            },
            endpoint_snapshot: EndpointActivitySnapshot {
                active_process_ids: Vec::new(),
            },
            new_active_endpoint_session_count: 0,
        };
        let inactive_matching = SessionProbeEvidence {
            verdict: SessionProbeVerdict::MatchingSessionInactive,
            snapshot: SessionProbeSnapshot {
                matching_session_count: 2,
                active_matching_session_count: 0,
            },
            endpoint_snapshot: EndpointActivitySnapshot {
                active_process_ids: Vec::new(),
            },
            new_active_endpoint_session_count: 0,
        };
        let active_matching = SessionProbeEvidence {
            verdict: SessionProbeVerdict::ActiveMatchingSession,
            snapshot: SessionProbeSnapshot {
                matching_session_count: 1,
                active_matching_session_count: 1,
            },
            endpoint_snapshot: EndpointActivitySnapshot {
                active_process_ids: vec![100],
            },
            new_active_endpoint_session_count: 1,
        };

        let strongest = choose_stronger_probe_evidence(Some(no_matching), inactive_matching);
        assert_eq!(
            strongest.verdict,
            SessionProbeVerdict::MatchingSessionInactive
        );

        let strongest = choose_stronger_probe_evidence(Some(strongest), active_matching);
        assert_eq!(
            strongest.verdict,
            SessionProbeVerdict::ActiveMatchingSession
        );
    }

    #[test]
    fn choose_stronger_probe_evidence_keeps_inactive_over_later_no_matching() {
        let inactive_matching = SessionProbeEvidence {
            verdict: SessionProbeVerdict::MatchingSessionInactive,
            snapshot: SessionProbeSnapshot {
                matching_session_count: 3,
                active_matching_session_count: 0,
            },
            endpoint_snapshot: EndpointActivitySnapshot {
                active_process_ids: Vec::new(),
            },
            new_active_endpoint_session_count: 0,
        };
        let no_matching = SessionProbeEvidence {
            verdict: SessionProbeVerdict::NoMatchingProcessSession,
            snapshot: SessionProbeSnapshot {
                matching_session_count: 0,
                active_matching_session_count: 0,
            },
            endpoint_snapshot: EndpointActivitySnapshot {
                active_process_ids: Vec::new(),
            },
            new_active_endpoint_session_count: 0,
        };

        let strongest = choose_stronger_probe_evidence(Some(inactive_matching), no_matching);
        assert_eq!(
            strongest.verdict,
            SessionProbeVerdict::MatchingSessionInactive
        );
        assert_eq!(strongest.snapshot.matching_session_count, 3);
        assert_eq!(strongest.snapshot.active_matching_session_count, 0);
    }

    #[test]
    fn classify_render_session_probe_snapshot_uses_new_endpoint_activity_as_ready_signal() {
        let verdict = classify_render_session_probe_snapshot(
            &SessionProbeSnapshot {
                matching_session_count: 0,
                active_matching_session_count: 0,
            },
            &EndpointActivityBaseline {
                active_process_ids: vec![10],
            },
            &EndpointActivitySnapshot {
                active_process_ids: vec![10, 3916],
            },
        );

        assert_eq!(
            verdict,
            SessionProbeVerdict::EndpointActiveWithoutProcessMatch
        );
    }

    #[test]
    fn classify_render_session_probe_snapshot_keeps_no_match_pending_without_new_endpoint_activity()
    {
        let verdict = classify_render_session_probe_snapshot(
            &SessionProbeSnapshot {
                matching_session_count: 0,
                active_matching_session_count: 0,
            },
            &EndpointActivityBaseline {
                active_process_ids: vec![3916],
            },
            &EndpointActivitySnapshot {
                active_process_ids: vec![3916],
            },
        );

        assert_eq!(verdict, SessionProbeVerdict::NoMatchingProcessSession);
    }
}

fn initialize_com_for_probe() -> Result<bool, PrototypeError> {
    let status = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if status.is_ok() {
        return Ok(true);
    }

    if status == RPC_E_CHANGED_MODE {
        return Ok(false);
    }

    Err(PrototypeError::WinRt(format!(
        "CoInitializeEx failed for session probe: {status}"
    )))
}

fn read_render_session_probe_snapshot(
    process_id: u32,
) -> Result<RenderSessionProbeSnapshot, PrototypeError> {
    let com_initialized = initialize_com_for_probe()?;
    let result = read_render_session_probe_snapshot_impl(process_id);
    if com_initialized {
        unsafe {
            CoUninitialize();
        }
    }
    result
}

fn read_render_session_probe_snapshot_impl(
    process_id: u32,
) -> Result<RenderSessionProbeSnapshot, PrototypeError> {
    let device_enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(|err| {
            PrototypeError::WinRt(format!(
                "CoCreateInstance(MMDeviceEnumerator) failed: {err}"
            ))
        })?;

    let default_render_endpoint =
        unsafe { device_enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) }.map_err(
            |err| PrototypeError::WinRt(format!("GetDefaultAudioEndpoint failed: {err}")),
        )?;

    let session_manager: IAudioSessionManager2 =
        unsafe { default_render_endpoint.Activate(CLSCTX_ALL, None) }.map_err(|err| {
            PrototypeError::WinRt(format!(
                "IMMDevice::Activate(IAudioSessionManager2) failed: {err}"
            ))
        })?;

    let session_enumerator = unsafe { session_manager.GetSessionEnumerator() }
        .map_err(|err| PrototypeError::WinRt(format!("GetSessionEnumerator failed: {err}")))?;
    let session_count = unsafe { session_enumerator.GetCount() }
        .map_err(|err| PrototypeError::WinRt(format!("GetCount failed: {err}")))?;

    let mut matching_session_count = 0u32;
    let mut active_matching_session_count = 0u32;
    let mut active_process_ids = Vec::new();

    for index in 0..session_count {
        let session_control = unsafe { session_enumerator.GetSession(index) }
            .map_err(|err| PrototypeError::WinRt(format!("GetSession({index}) failed: {err}")))?;
        let session_control2: IAudioSessionControl2 = session_control.cast().map_err(|err| {
            PrototypeError::WinRt(format!(
                "IAudioSessionControl::cast::<IAudioSessionControl2> failed: {err}"
            ))
        })?;

        let session_process_id = unsafe { session_control2.GetProcessId() }.map_err(|err| {
            PrototypeError::WinRt(format!(
                "IAudioSessionControl2::GetProcessId failed at index {index}: {err}"
            ))
        })?;

        let state = unsafe { session_control2.GetState() }.map_err(|err| {
            PrototypeError::WinRt(format!(
                "IAudioSessionControl::GetState failed at index {index}: {err}"
            ))
        })?;
        if state == AudioSessionStateActive {
            active_process_ids.push(session_process_id);
        }

        if session_process_id == process_id {
            matching_session_count += 1;
            if state == AudioSessionStateActive {
                active_matching_session_count += 1;
            }
        }
    }
    active_process_ids.sort_unstable();
    active_process_ids.dedup();

    Ok(RenderSessionProbeSnapshot {
        process_snapshot: SessionProbeSnapshot {
            matching_session_count,
            active_matching_session_count,
        },
        endpoint_snapshot: EndpointActivitySnapshot { active_process_ids },
    })
}
