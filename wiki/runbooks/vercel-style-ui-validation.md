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
2. Confirm the first viewport shows `BluetoothReceiver`, `LOCAL AUDIO SINK`, current state, and status detail.
3. Confirm no mojibake text appears in visible UI labels.
4. Confirm the background is near-white and the primary action is ink black.
5. Confirm the top area contains one large, subtle mesh-gradient atmosphere.
6. Confirm device rows use `Recent`, `Paired`, or `Not paired` markers.
7. Confirm diagnostics render as readable rows with severity, title, detail, and action.
8. Confirm disabled actions look disabled but remain readable.
9. Confirm the close-to-tray behavior still works when the tray runtime is active.

## Behavior Smoke

1. Click `Refresh`.
2. If a paired phone is available, confirm the app reaches `Ready`.
3. Click `Connect` on a paired device.
4. Confirm the state changes to `Streaming` or a diagnostic appears.
5. Click `Disconnect` while streaming.
6. Confirm the app returns to retry-ready state.
7. Click `Retry` and confirm it still uses the previous device path.

## Failure Notes

- If the UI launches but labels are garbled, inspect source-file encoding and font fallback order before changing rendering logic.
- If the UI clips at 460x580, reduce vertical spacing before increasing the window again.
- If behavior changes, inspect `src/app.rs` action wiring before changing `src/control.rs`.
