---
title: Windows Native A2DP Sink Mainline
created: 2026-05-21
updated: 2026-05-21
type: decision
tags: [architecture, windows, bluetooth, a2dp]
sources: [docs/superpowers/specs/2026-05-21-windows-bluetooth-audio-sink-design.md, wiki/queries/windows-a2dp-sink-feasibility.md]
status: active
---

# Decision

The project should use the Windows native Bluetooth audio sink path as the primary architecture.

## Chosen shape

- Windows system settings perform pairing
- the Rust app acts as the control layer
- Windows handles Bluetooth transport and local playback

## Why this was chosen

- best matches the requested user experience
- respects the no-driver and no-special-hardware constraint
- aligns with Microsoft documentation for remote audio playback
- avoids building a parallel transport approach too early

## Rejected alternatives

### Assistant-only first

Not chosen as the mainline because it gives up too much control before the core path is even validated.

### Non-Bluetooth transport fallback

Not chosen as the mainline because it changes the product definition away from "phone audio over Bluetooth to PC".

## Consequence

All early engineering work should be framed as proving or disproving whether this mainline is viable under the portable-app constraint.
