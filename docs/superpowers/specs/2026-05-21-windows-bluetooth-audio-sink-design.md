# BluetoothReceiver Design

Date: 2026-05-21
Status: approved for planning
Scope: concept and architecture only, no implementation in this session

## 1. Problem

Build a lightweight Rust desktop application that lets an Android phone send media audio to a Windows PC over Bluetooth, with the audio played through the PC's local output devices.

The product should feel like a green, portable desktop tool:

- Windows-only
- no installer
- no third-party drivers
- no hardware-specific dependency
- no custom Bluetooth stack

## 2. Goals

- Support Windows 10 version 2004+ and Windows 11
- Support Android first
- Support media audio only
- Use Windows system pairing instead of app-owned pairing
- Keep the application portable and unpackaged
- Let the Rust app control discovery, session setup, connection state, and diagnostics
- Validate early whether the portable app can actually drive the required Windows Bluetooth audio path

## 3. Non-Goals

- iPhone support in the first release
- phone-call or headset-call audio
- replacing the Windows Bluetooth stack
- bundling or requiring third-party kernel drivers
- requiring a specific Bluetooth adapter model
- deep UI design in this phase

## 4. Key Constraints

### Product constraints

- Distribution must remain green and portable
- No installation should be required
- No dependency on third-party drivers is acceptable
- The first release may rely on Windows system settings for pairing

### Platform constraints

- Microsoft documents remote Bluetooth audio playback through `Windows.Media.Audio.AudioPlaybackConnection`
- Documented minimum OS baseline is Windows 10 version 2004 (`10.0.19041.0`)
- Desktop WinRT support has limits, and some pairing APIs such as `DeviceInformationPairing.PairAsync` are not supported in desktop apps
- Unpackaged apps do not have package identity, which narrows available Windows integration options

## 5. Recommended Approach

### Mainline

Use the Windows native Bluetooth audio sink path and keep the Rust application as the control layer.

High-level behavior:

1. The user pairs the Android device in Windows settings
2. The application probes runtime capability and compatibility
3. The application discovers candidate devices that can participate in the remote audio playback scenario
4. The application creates and manages the remote audio playback connection
5. Windows handles the actual Bluetooth transport and local audio playback

### Why this is the mainline

- It matches the desired user outcome most closely
- It uses documented Windows capabilities instead of inventing a parallel transport path
- It respects the no-driver and no-special-hardware constraint
- It leaves room for a later productized tool if the capability probe succeeds

### Fallback shape

If the portable-app constraint blocks enough control at runtime, the product should degrade to a "Bluetooth audio receiving assistant" rather than pretending to be a full receiver controller.

That assistant shape would still provide:

- environment checks
- device visibility
- system-guided recovery
- actionable diagnostics

## 6. System Architecture

The application should be split into a small set of focused units:

- `app-shell`
  - owns window, tray presence, user commands, startup, and shutdown
- `capability-probe`
  - checks OS baseline, Bluetooth availability, API availability, and runtime constraints
- `device-discovery`
  - enumerates compatible remote devices and filters them for the intended scenario
- `audio-connection`
  - creates, starts, opens, closes, and disposes the remote audio playback connection
- `session-state`
  - is the single source of truth for the current lifecycle state
- `diagnostics`
  - translates technical failures into user-readable status, logs, and recovery hints

### Boundary rules

- UI code must not call Windows Bluetooth/media APIs directly
- Windows API wrappers must not write UI state directly
- Session changes must flow through `session-state`
- Errors must be normalized through `diagnostics`

## 7. Session State Model

Recommended lifecycle states:

- `Unsupported`
  - the current machine or runtime shape cannot support the scenario
- `NeedsPairing`
  - no suitable paired device is available yet
- `Ready`
  - requirements are satisfied and a candidate device can be used
- `Connecting`
  - the app is creating or opening a remote audio playback session
- `Streaming`
  - a remote audio playback session is active
- `RecoverableError`
  - the previous action failed but the environment may recover through retry, re-pairing, or toggling Bluetooth
- `TerminalError`
  - the environment fundamentally violates product constraints for this build

### State transitions

- startup -> `Unsupported` or `NeedsPairing` or `Ready`
- `Ready` -> `Connecting`
- `Connecting` -> `Streaming` on success
- `Connecting` -> `RecoverableError` on retriable failure
- `Streaming` -> `Ready` on normal disconnect
- any active state -> `Unsupported` or `TerminalError` if a hard capability check fails later

## 8. Error Handling and Compatibility Strategy

The product should treat many failures as compatibility outcomes rather than generic crashes.

The first responsibility at startup is to determine whether the machine is even eligible for the scenario:

1. OS version is high enough
2. a Bluetooth adapter exists and is enabled
3. required WinRT capability paths are reachable
4. at least one usable paired device can be identified
5. a remote audio playback connection can be created and opened

If a check fails, the app should expose a concrete user-facing state such as:

- Windows version too old
- Bluetooth adapter missing
- Bluetooth disabled
- no paired compatible device found
- runtime API unavailable in portable mode
- connection failed, re-pair and retry

The key principle is:

> incompatibility should be reported as a diagnosis, not disguised as an exception

## 9. Validation Strategy

This project should validate the expensive unknowns before investing in polish.

### Layer 1: static capability checks

Validate at startup:

- Windows build baseline
- Bluetooth adapter presence
- Bluetooth enabled status
- reachable WinRT capability surface
- device candidate visibility

### Layer 2: session-level manual verification

Prove the core path on a real machine:

1. pair an Android phone in Windows settings
2. discover the device from the app
3. establish the remote audio playback session
4. play media on the phone
5. hear audio on the PC
6. disconnect and verify state recovery

### Layer 3: state and recovery regression

Once the core path works, verify:

- Bluetooth off at launch
- paired-but-unusable device
- mid-session disconnect
- reconnect behavior
- multiple nearby Bluetooth devices

## 10. Milestones

### Milestone 1: capability validation prototype

Goal:

- determine whether a portable Rust desktop app can reliably drive the required Windows Bluetooth audio path

Expected output:

- capability probe
- device discovery
- remote audio playback session attempt
- basic status and diagnostics

### Milestone 2: usable lightweight tool

Goal:

- turn a successful technical path into a small daily-use utility

Expected output:

- stable retry flow
- better disconnect handling
- recent-device memory
- tray-oriented experience
- clearer end-user diagnostics

## 11. Success and Failure Criteria

### Success

A portable Rust app on Windows 10 2004+ / Windows 11 can consistently:

- detect the environment
- discover a paired Android device
- open the remote audio playback scenario
- keep the session understandable and recoverable for the user

### Partial success

The app can detect and partially control the scenario, but the portable constraint weakens direct session control.

If that happens, the product should be reframed as a receiving assistant instead of a full controller.

### Failure

The documented Windows capability cannot be turned into a stable portable-app flow under the current constraints.

If that happens, the project should not continue pretending the current product shape is viable. The product decision must be revisited:

- relax portable-only distribution
- accept a reduced assistant-style product
- or abandon the Bluetooth-first approach

## 12. Known Risks

- Official Windows documentation supports the remote audio playback scenario, but the portable/unpackaged runtime path is still the main unresolved technical risk
- OEM Bluetooth stacks or adapter variations may behave differently even when Windows version checks pass
- Session control may be good enough for a tool but still weaker than a fully packaged Windows app

## 13. References

- `wiki/queries/windows-a2dp-sink-feasibility.md`
- `wiki/decisions/portable-mode-constraint.md`
- `wiki/sources/web/2026-05-21-windows-remote-audio-playback.md`
- `wiki/sources/web/2026-05-21-windows-packaging-constraints.md`

