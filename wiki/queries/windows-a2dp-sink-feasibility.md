---
title: Windows A2DP Sink Feasibility
created: 2026-05-21
updated: 2026-05-21
type: query
tags: [windows, bluetooth, audio, a2dp, feasibility]
sources: [wiki/sources/web/2026-05-21-windows-remote-audio-playback.md]
status: active
---

# Conclusion

As of 2026-05-21, official Microsoft documentation indicates that Windows does support an app-managed remote Bluetooth audio playback scenario through `Windows.Media.Audio.AudioPlaybackConnection`.

This makes the project direction technically plausible on modern Windows versions, but it does **not** imply that a Rust desktop app can freely replace the entire Bluetooth pairing flow.

## What is confirmed

- A Windows machine can behave like a Bluetooth speaker for a remote audio source.
- The OS Bluetooth stack performs the low-level audio transport and local endpoint playback.
- The application can enable, open, monitor, and release an audio playback connection for compatible remote devices.
- The minimum documented OS baseline for this API is Windows 10 version 2004 (`10.0.19041.0`).

## What remains constrained

- Classic desktop app support for Bluetooth pairing is limited.
- Microsoft documentation for desktop WinRT support explicitly marks `DeviceInformationPairing.PairAsync` as unsupported in desktop apps.
- Because of that, "full-process control" should be interpreted carefully:
  - strong control over connection lifecycle looks realistic
  - fully app-owned pairing UX may require packaging or fallback to Windows system pairing surfaces

## Architecture implication

The project should evaluate at least two boundaries separately:

1. Pairing ownership:
   - system-assisted pairing
   - app-initiated pairing where supported by app model
2. Audio sink control:
   - discovery
   - enable/disable
   - open/close
   - connection-state monitoring
   - local playback selection UX

## Open questions

- Is the supported PC baseline allowed to start at Windows 10 version 2004 / Windows 11 only?
- Must first release support both Android and iPhone as audio sources?
- Is MSIX packaging acceptable if it unlocks needed Windows capabilities later?
