# Changelog

All notable changes to `@react-native-gpui/system` are listed here. Each version's section becomes the notes of its GitHub release.

## Unreleased

- Add `muteOutput()` and `restoreOutput()` to temporarily mute the system's default audio output with ref-counted claims, exact device-ID restore, and automatic restore on module teardown or app exit (macOS CoreAudio tested; Windows WASAPI and Linux `wpctl`/`pactl` written, not tested on hardware yet).

## 0.0.2 - 2026-11-24

- Builds on Windows: the jump list's `windows` crate is now a dependency.

## 0.0.1 - 2026-11-12

- First version.
- Start the app at login, optionally hidden, and query the setting.
- Restart the app, with the same or new arguments.
- `setBadge()` and `getBadge()` for the number or text on the Dock icon, and `requestAttention()` and `cancelAttention()` to bounce it (macOS).
- `getIdleTime()` reports the seconds since the user last used the keyboard, mouse or trackpad in the session (macOS and Windows).
- `setJumpList(tasks)` sets the tasks in the Windows jump list, each starting the app with arguments (not tested yet).
- Content protection: hide every window of the app from screenshots, recordings and screen sharing (macOS; Windows through `SetWindowDisplayAffinity`, not tested yet).
