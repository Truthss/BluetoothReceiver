# Windows Remote Audio Playback Evidence

Date: 2026-05-21
Topic: Windows Bluetooth audio sink / remote audio playback feasibility

## Source 1

- Title: Enable audio playback from remote Bluetooth-connected devices
- URL: https://learn.microsoft.com/en-us/windows/apps/develop/media-playback/enable-remote-audio-playback
- Why it matters: Official end-to-end guidance for turning a Windows machine into a Bluetooth audio receiver.

Key facts captured:

- Windows provides `AudioPlaybackConnection` for remote Bluetooth audio playback.
- The documented scenario explicitly includes configuring a PC to behave like a Bluetooth speaker.
- The OS Bluetooth stack handles incoming audio data and routes it to local audio endpoints such as built-in speakers or wired headphones.
- The app is responsible for enabling the underlying Bluetooth A2DP sink scenario.
- A typical control flow is:
  1. Enumerate compatible devices.
  2. Create a connection with `TryCreateFromId`.
  3. Enable it with `StartAsync`.
  4. Open it with `OpenAsync`.
  5. Monitor `StateChanged`.
  6. Release resources with `Dispose`.

## Source 2

- Title: AudioPlaybackConnection Class (Windows.Media.Audio)
- URL: https://learn.microsoft.com/en-us/uwp/api/windows.media.audio.audioplaybackconnection?view=winrt-26100
- Why it matters: Defines API surface and minimum Windows version.

Key facts captured:

- `AudioPlaybackConnection` represents a connection that allows a remote device to stream audio to a Windows device.
- Minimum OS requirement is Windows 10, version 2004 (`10.0.19041.0`).
- Relevant members include `GetDeviceSelector`, `TryCreateFromId`, `StartAsync`, `OpenAsync`, `Close`, `Dispose`, and `StateChanged`.

## Source 3

- Title: Support for Windows Runtime APIs in desktop apps
- URL: https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/winrt-api-desktop-app-support
- Why it matters: Constrains how much of the Bluetooth pairing flow a classic desktop app can own.

Key facts captured:

- Most WinRT APIs can be used in desktop apps, but some APIs are unsupported or require package identity.
- The article explicitly lists `DeviceInformationPairing.PairAsync` as an unsupported method in desktop apps.
- This means a desktop Rust app may be able to control remote audio playback, but fully owning the Windows pairing UI/flow is likely constrained unless the app model changes or the system settings flow is used.

## Working interpretation

- A Windows-only Rust app can plausibly own device discovery, audio-playback-connection lifecycle, connection status, and local audio routing UX.
- The highest-risk requirement in "full-process control" is Bluetooth pairing itself, not audio reception.
- MVP scope should probably treat pairing and audio connection as separate capability decisions instead of assuming both are equally controllable.
