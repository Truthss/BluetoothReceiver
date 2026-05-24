---
title: Vercel-Style UI Validation
created: 2026-05-22
updated: 2026-05-22
type: runbook
tags: [validation, ui, egui, vercel-style]
sources: [DESIGN.md, docs/superpowers/plans/2026-05-22-vercel-style-utility-console-ui.md]
status: active
---

# Vercel-Style UI Validation

## Static Verification

1. Run `rtk powershell -NoProfile -Command "cargo fmt --check"`.
2. Run `rtk powershell -NoProfile -Command "cargo check"`.
3. Run `rtk powershell -NoProfile -Command "cargo test"`.

All three commands must pass before manual UI validation.

## Visual Smoke

1. Launch the app with `rtk powershell -NoProfile -Command "cargo run"`.
2. Confirm the default window opens as a two-zone workbench at about `720 x 520`.
3. Confirm the left connection panel shows `BluetoothReceiver`, `LOCAL AUDIO SINK`, current state, recommended target, primary action, feedback line, and secondary actions.
4. Confirm the right device workspace shows the recommended device first when a paired recommended device exists.
5. Confirm other paired devices remain readable and connectable when the app is `Ready`.
6. Confirm unpaired devices are not connectable and do not appear as the recommended target.
7. Confirm diagnostics appear only when diagnostic entries exist.
8. Confirm disabled connect states explain why the action is unavailable, especially while the audio path is preparing.
9. Confirm `Streaming` uses `Disconnect` as the primary action and keeps `Hide` secondary when the tray runtime is active.
10. Confirm the mesh atmosphere is subtle, shell-scale, and not repeated inside buttons, badges, or device rows.
11. Confirm no mojibake text appears in visible UI labels.

## Behavior Smoke

1. Click `Refresh`.
2. If a paired phone is available, confirm the app reaches `Ready`.
3. Confirm the left panel primary action changes to `Connect <device name>` for the recommended paired device.
4. Click the primary connect action.
5. Confirm the feedback line changes to a connecting, preparing, streaming, or failure message.
6. Confirm the state changes to `Streaming` or a diagnostic appears.
7. Click `Disconnect` while streaming.
8. Confirm the app returns to retry-ready state.
9. Click `Retry` if the UI enters `Recoverable Error`.
10. Confirm retry still uses the previous device path when a previous device is available.
11. Resize the window below the wide threshold and confirm the connection panel stacks above the device workspace.

## Failure Notes

- If the UI launches but labels are garbled, inspect source-file encoding and font fallback order before changing rendering logic.
- If the UI clips at 460x580, reduce vertical spacing before increasing the window again.
- If behavior changes, inspect `src/app.rs` action wiring before changing `src/control.rs`.
