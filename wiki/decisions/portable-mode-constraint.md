---
title: Portable Mode Constraint
created: 2026-05-21
updated: 2026-05-21
type: decision
tags: [windows, packaging, portable, deployment]
sources: [wiki/sources/web/2026-05-21-windows-packaging-constraints.md]
status: active
---

# Decision

The project currently treats "pure green mode, no installation" as a primary product constraint.

## Meaning

For Windows architecture discussion, this maps to an unpackaged desktop application distributed in a portable or xcopy-style form.

## Consequences

- The application should not assume package identity.
- The design should avoid any feature that requires registration through MSIX or sparse/external-location packaging.
- If a target Bluetooth or media API later proves to require package identity at runtime, that becomes a product-level conflict rather than a small engineering detail.

## What this changes in design

- Deployment simplicity becomes a first-class requirement.
- System integration options must be evaluated in two layers:
  1. technically available on Windows
  2. still available when running unpackaged

## Open risk

It is not yet fully verified from official documentation that `AudioPlaybackConnection` specifically requires package identity for the intended desktop Rust scenario.
Until verified, the current best interpretation is:

- remote audio playback is officially supported on modern Windows
- portable-only mode removes fallback packaging options if runtime constraints appear later
