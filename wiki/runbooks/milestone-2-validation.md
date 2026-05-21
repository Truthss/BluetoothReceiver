---
title: Milestone 2 Validation
created: 2026-05-22
updated: 2026-05-22
type: runbook
tags: [validation, bluetooth, milestone-2, tray, retry]
sources: [docs/superpowers/specs/2026-05-21-windows-bluetooth-audio-sink-design.md]
status: active
---

# Milestone 2 Validation

## Preconditions

- Windows 10 version 2004+ or Windows 11.
- Bluetooth adapter enabled.
- Android phone paired in Windows settings.
- Milestone 1 validation has succeeded at least once on this PC.
- App built from the current branch with `cargo build`.

## Static Verification

1. Run `cargo test`.
2. Run `cargo check`.
3. Confirm both commands pass before manual Bluetooth validation.

## Manual Validation

1. Launch the app with `cargo run`.
2. Click `Refresh`.
3. Confirm the app shows `Ready` when the paired Android phone is visible.
4. Click `Connect` on the Android phone.
5. Start media playback on the phone and confirm audio plays from the PC.
6. Stop Bluetooth on the phone during streaming.
7. Confirm the app returns to a retry-ready state and shows a user-readable diagnostic.
8. Click `Retry` after turning Bluetooth back on.
9. Confirm the app reconnects without restarting.
10. Close the window.
11. Confirm the process remains running and the window is hidden.
12. Use the tray entry to show the window again.
13. Exit from the tray entry.
14. Relaunch the app.
15. Confirm the previous phone appears as the recent device.

## Failure Notes

- If tray creation fails but hide-on-close works, record this as a tray integration defect, not a Bluetooth transport defect.
- If retry fails after Bluetooth is restored, capture the diagnostic text and Windows Bluetooth pairing state.
- If recent-device memory is missing, inspect `%LOCALAPPDATA%\BluetoothReceiver\recent-device.txt`.
