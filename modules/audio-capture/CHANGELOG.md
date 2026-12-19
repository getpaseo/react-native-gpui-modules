# Changelog

All notable changes to `@react-native-gpui/audio-capture` are listed here. Each version's section becomes the notes of its GitHub release.

## Unreleased

- First version.
- Capture the default microphone on macOS (Core Audio), Windows (WASAPI) and Linux (ALSA) as 16 kHz mono signed 16-bit little-endian PCM, delivered as base64 chunks of 40 ms through `onMicrophoneData`, each followed by its loudness (0 to 1) through `onInputVolumeLevelData`.
- Report the microphone permission on macOS (`getPermission`, `requestPermission`); Windows and Linux always report `granted`.
- Reject `start` with `E_AUDIO_CAPTURE_PERMISSION_DENIED`, `E_AUDIO_CAPTURE_NO_INPUT_DEVICE` or `E_AUDIO_CAPTURE_FAILED`, and report a device that fails while capturing through `onCaptureError`.
