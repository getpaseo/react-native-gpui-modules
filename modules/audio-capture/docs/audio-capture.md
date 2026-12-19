# Audio capture

## The stream

`start()` opens the default input device in the format it prefers and converts what it delivers: the channels are averaged to mono, the signal is low-pass filtered and resampled to 16 kHz, and the samples become signed 16-bit PCM. The result is cut into chunks of exactly 640 samples (40 ms). Each chunk produces two events, in this order:

| Event                    | Payload                                                           |
| ------------------------ | ----------------------------------------------------------------- |
| `onMicrophoneData`       | `{ data }`: the chunk as base64 of 1280 little-endian bytes       |
| `onInputVolumeLevelData` | `{ data }`: the chunk's RMS level from 0 to 1, with 6 dB headroom |

The stream carries on across chunks, so the output does not depend on how the device sliced its callbacks. A tail shorter than 40 ms is dropped on `stop()`.

## Lifecycle

`start()` resolves when the device is running and rejects when it cannot be opened; `stop()` resolves once the device is closed and its thread has ended. Both are idempotent, and `start()` after a `stop()` opens the device again. Reloading the JavaScript context drops the module, which closes the device the same way.

## Errors

| `code`                              | Meaning                                                                         |
| ----------------------------------- | ------------------------------------------------------------------------------- |
| `E_AUDIO_CAPTURE_PERMISSION_DENIED` | Microphone access is denied, or on macOS has not been requested yet.            |
| `E_AUDIO_CAPTURE_NO_INPUT_DEVICE`   | There is no input device, or the audio service is not running.                  |
| `E_AUDIO_CAPTURE_FAILED`            | The device refused to open, or its format cannot be read; the message says why. |

`start()` rejects with these. A device that fails while capturing (for example one that is unplugged) ends capture and reports the same codes through `onCaptureError`; call `start()` again to resume. A change of default device, a missed buffer and a refused priority boost do not stop capture.

## Permission

`getPermission()` and `requestPermission()` resolve to `granted`, `denied` or `undetermined`. macOS keeps the answer per app: `requestPermission()` shows the system prompt once, and `start()` refuses to open the device until the answer is `granted`, because Core Audio would otherwise deliver silence. Windows and Linux have no per-app prompt the app can query, so both report `granted`; a refusal there surfaces when `start()` opens the device.

## Using it for dictation

A dictation engine that expects `initialize`, `toggleRecording` and the three events of Expo's two-way audio can wrap this module in a few lines: `toggleRecording(true)` calls `start()`, `toggleRecording(false)` calls `stop()`, `onMicrophoneData` and `onInputVolumeLevelData` map one to one, and `onCaptureError` maps to a `blocked` interruption.
