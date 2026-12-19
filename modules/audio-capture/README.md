# @react-native-gpui/audio-capture

Microphone capture for react-native-gpui apps: open the default input device and receive its audio as 16 kHz mono 16-bit PCM in small chunks, with the loudness of each chunk, ready to stream to a speech recognizer.

## About

This is our own module; it has no upstream library. Its sample-rate conversion is adapted from [GPUI Kit](https://github.com/longbridge/gpui-component) (Apache License 2.0); see [NOTICE](NOTICE).

## Install

```sh
npm install @react-native-gpui/audio-capture
```

## Usage

```js
import audioCapture from '@react-native-gpui/audio-capture';

if ((await audioCapture.requestPermission()) !== 'granted') {
  throw new Error('Allow microphone access in the system settings');
}

const chunks = audioCapture.onMicrophoneData(({ data }) => send(data));
const levels = audioCapture.onInputVolumeLevelData(({ data }) => meter(data));
const failures = audioCapture.onCaptureError(({ code }) => report(code));

await audioCapture.start();
// ...
await audioCapture.stop();

chunks.remove();
levels.remove();
failures.remove();
```

On macOS the app's `Info.plist` must carry `NSMicrophoneUsageDescription`, and a sandboxed or hardened-runtime app needs the `com.apple.security.device.audio-input` entitlement. Without them the system refuses the microphone without asking.

## Platforms

The audio pipeline and the capture lifecycle are unit tested on macOS, Windows and Linux in CI. Capture from a real microphone has not been tried on any platform yet: macOS (Core Audio) is the first to verify, then Windows (WASAPI) and Linux (ALSA). On Linux the app links `libasound`; building needs `libasound2-dev` (Debian, Ubuntu) or `alsa-lib-devel` (Fedora).

## Limitations

- Capture follows the system's default input device when it starts. Choosing another device is not supported.
- Capture only; there is no playback.

## Documentation

[docs/audio-capture.md](docs/audio-capture.md)

## License

MIT. See [LICENSE](LICENSE). The adapted sample-rate conversion is Apache License 2.0; see [NOTICE](NOTICE) and [LICENSE-APACHE](LICENSE-APACHE).
