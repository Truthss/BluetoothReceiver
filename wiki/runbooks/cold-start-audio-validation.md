# Cold Start Audio Validation

1. Fully quit BluetoothReceiver.
2. On the phone, keep a media app playing audible audio.
3. Start BluetoothReceiver.
4. Click `Refresh`.
5. Connect the paired phone.
6. Do not manually disconnect during the first 10 seconds (this is an operator observation window, not an internal timeout value).
7. Confirm one of these outcomes:
   - probe evidence later becomes active and the app auto-promotes from `Connecting` to `Streaming`
   - app stays in `Connecting` with `Confirm Audio`; audio is already audible; clicking `Confirm Audio` moves to `Streaming`

Readiness is inferred from the current process render-session probe (`verifier="current-process-session"`), not from directly measuring human-audible output.
The 10-second step above is intentionally longer than the internal pending-verification timeout (5 seconds) so manual observation can cover both auto-promotion and timeout/manual-confirm branches.

Current readiness mapping (must match implementation):

- `matching_session_count > 0 && active_matching_session_count > 0` => `Ready`
- `matching_session_count > 0 && active_matching_session_count == 0` => `OpenedButNoPlayback`
- `matching_session_count == 0` => `PendingVerification` (stay in `Connecting`; wait for later positive evidence or user `Confirm Audio`)

`OpenedButNoPlayback` recovery scope:

- Automatic reconnect is triggered only in the initial open/recovery loop when readiness is `OpenedButNoPlayback` from `probe_verdict=Some(MatchingSessionInactive)`.
- For sessions already returned as `PendingVerification`, there is no automatic reconnect loop in this stage; control flow continues with wait, timeout, close handling, or explicit `Confirm Audio`.

Failure signature:
- readiness evaluates to `OpenedButNoPlayback` repeatedly and recovery exhausts the 3-attempt budget
- or a pending-verification session times out / ends / fails confirmation and returns to retry-ready state
- UI must not claim `Streaming` when probe evidence is zero-match (`NoMatchingProcessSession`)

Expected log patterns:

Honest zero-match probe (opened, but no matching process session yet):

```text
audio playback readiness evaluated verifier="current-process-session"
probe_executed=true
probe_verdict=Some(NoMatchingProcessSession)
matching_session_count=Some(0)
active_matching_session_count=Some(0)
readiness=PendingVerification
audio session opened with pending playback verification
```

Non-probed race (state not opened when readiness evaluated):

```text
audio playback readiness evaluated verifier="current-process-session"
probe_executed=false
probe_verdict=None
matching_session_count=None
active_matching_session_count=None
readiness=OpenedButNoPlayback
```

Recovery path after true `OpenedButNoPlayback` (`MatchingSessionInactive`):

```text
audio playback readiness evaluated verifier="current-process-session"
matching_session_count=Some(1)
active_matching_session_count=Some(0)
probe_verdict=Some(MatchingSessionInactive)
readiness=OpenedButNoPlayback
audio playback recovery closing opened-but-not-ready session
audio playback recovery reconnect scheduled attempt_index=1 next_attempt_index=2 recovery_delay_ms=500
audio playback readiness evaluated verifier="current-process-session"
matching_session_count=Some(1)
active_matching_session_count=Some(0)
probe_verdict=Some(MatchingSessionInactive)
readiness=OpenedButNoPlayback
audio playback recovery closing opened-but-not-ready session
audio playback recovery reconnect scheduled attempt_index=2 next_attempt_index=3 recovery_delay_ms=500
```

3-attempt budget exhausted signal:

```text
AudioPlaybackConnection opened without playback readiness after 3 attempt(s)
```

Pending-verification failure branch observable signals (control status text):

- `Audio session verification timed out. Returned to retry-ready state.`
- `Audio session ended before verification. Returned to retry-ready state.`
- `Audio session verification failed: ... Returned to retry-ready state.`
- `Playback confirmation failed: ... Returned to retry-ready state.`
- `Pending audio session is already closed. Returned to retry-ready state.`

Manual acceptance criteria:

- Correct result A: pending verification later reports active matching session (`readiness=Ready`), and the app automatically transitions from `Connecting` to `Streaming`.
- Correct result B: app remains `Connecting` with `Confirm Audio`; audio is already audible; user clicks `Confirm Audio` and app enters `Streaming`.
- Forbidden result: when probe shows zero-match (`probe_verdict=Some(NoMatchingProcessSession)` and `matching_session_count=Some(0)`), the app must not directly claim `Streaming` without later positive evidence or explicit user confirmation.
