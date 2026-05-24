# Wiki Log

> Chronological record of wiki activity
> Format: `## [YYYY-MM-DD] action | subject`

## [2026-05-21] create | Wiki initialized
- Project: BluetoothReceiver
- Domain: Project knowledge wiki for BluetoothReceiver
- Location: E:\Git\BluetoothReceiver\wiki

## [2026-05-21] ingest | Windows remote audio playback docs
- Added source note: `wiki/sources/web/2026-05-21-windows-remote-audio-playback.md`
- Captured Microsoft documentation about `AudioPlaybackConnection`, A2DP sink enablement, and desktop WinRT limitations

## [2026-05-21] create | Windows A2DP sink feasibility query
- Added query page: `wiki/queries/windows-a2dp-sink-feasibility.md`
- Linked the query from `wiki/index.md`

## [2026-05-21] ingest | Windows packaging constraint docs
- Added source note: `wiki/sources/web/2026-05-21-windows-packaging-constraints.md`
- Captured package identity and unpackaged deployment constraints from Microsoft packaging docs

## [2026-05-21] create | Portable mode constraint decision
- Added decision page: `wiki/decisions/portable-mode-constraint.md`
- Linked the decision from `wiki/index.md`

## [2026-05-21] create | Initial design spec
- Added spec: `docs/superpowers/specs/2026-05-21-windows-bluetooth-audio-sink-design.md`
- Recorded the approved concept, architecture, validation, milestones, and success criteria

## [2026-05-21] create | Windows Bluetooth audio receiver MVP feature
- Added feature page: `wiki/features/windows-bluetooth-audio-receiver-mvp.md`
- Linked the feature from `wiki/index.md`

## [2026-05-21] create | Windows native A2DP sink mainline decision
- Added decision page: `wiki/decisions/windows-native-a2dp-sink-mainline.md`
- Linked the decision from `wiki/index.md`

## [2026-05-21] create | Milestone 1 prototype implementation plan
- Added implementation plan: `docs/superpowers/plans/2026-05-21-bluetooth-audio-sink-prototype.md`
- Plan scope is limited to capability-validation prototype work

## [2026-05-21] create | Milestone 1 validation runbook
- Added runbook page: `wiki/runbooks/milestone-1-validation.md`
- Linked the runbook from `wiki/index.md`

## [2026-05-21] refactor | Receiver control orchestration
- Added `src/control.rs` to own probe, connect, polling, close, and recovery orchestration
- Reduced `src/app.rs` to rendering and forwarding user actions
- Added `tests/control_tests.rs` so control-layer lifecycle behavior runs without egui or real WinRT calls

## [2026-05-22] create | Milestone 2 validation runbook
- Added runbook page: `wiki/runbooks/milestone-2-validation.md`
- Linked the runbook from `wiki/index.md`
- Covers retry, disconnect recovery, recent-device memory, tray behavior, and final verification commands

## [2026-05-22] implement | Milestone 2 usable lightweight tool
- Added stable retry flow, disconnect recovery diagnostics, recent-device memory, and tray-oriented window behavior
- Verified with `cargo test`, `cargo check`, and executable smoke launch

## [2026-05-22] plan | Vercel-style utility console UI
- Added validation runbook for the pure Rust egui console redesign.
- Validation covers static checks, visual smoke, action behavior, diagnostics, and tray regression.

## [2026-05-24] plan | One-click connection workbench UI
- Planned the Vercel-style console redesign as a two-zone one-click connection workbench.
- The implementation keeps Bluetooth, audio, retry, recent-device persistence, and tray behavior unchanged.
- Validation now checks recommendation priority, primary action clarity, feedback line behavior, diagnostics, narrow layout, and streaming controls.
