---
title: Windows Bluetooth Audio Receiver MVP
created: 2026-05-21
updated: 2026-05-21
type: feature
tags: [windows, bluetooth, audio, mvp, rust]
sources: [docs/superpowers/specs/2026-05-21-windows-bluetooth-audio-sink-design.md, wiki/queries/windows-a2dp-sink-feasibility.md, wiki/decisions/portable-mode-constraint.md]
status: active
---

# Summary

The approved MVP is a Windows-only, portable Rust application that helps a paired Android phone stream media audio to a PC through the Windows native Bluetooth audio path.

## Confirmed scope

- Windows 10 version 2004+ and Windows 11
- Android first
- media audio only
- Windows system pairing
- no third-party drivers
- no hardware-specific dependency
- portable distribution

## Product shape

The app is not the Bluetooth stack itself.

Its job is to:

- probe compatibility
- discover compatible devices
- manage the remote audio playback session
- expose connection state
- guide recovery when the environment is unsupported or unstable

## Primary risk

The largest unresolved issue is whether the documented Windows remote audio playback capability remains sufficiently controllable from an unpackaged portable desktop app.

## Related pages

- [[queries/windows-a2dp-sink-feasibility]]
- [[decisions/portable-mode-constraint]]

## Canonical design

The detailed design lives in:

- `docs/superpowers/specs/2026-05-21-windows-bluetooth-audio-sink-design.md`
