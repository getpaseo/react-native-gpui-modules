# @react-native-gpui/system

Operating system integration for react-native-gpui apps: start at login, restart the app, hide its windows from screenshots and screen sharing (privacy mode), read the user's idle time, mute and restore the system audio output, and set the Dock badge or bounce the Dock icon.

## About

This is our own module; it has no upstream library.

## Install

```sh
npm install @react-native-gpui/system
```

## Usage

```js
import {
  setLaunchAtLogin,
  getLaunchAtLogin,
  restart,
  setContentProtected,
  getIdleTime,
  setBadge,
  requestAttention,
  muteOutput,
  restoreOutput,
} from '@react-native-gpui/system';

await setLaunchAtLogin(true, { hidden: true });
await setContentProtected(true);
await restart();
const seconds = await getIdleTime(); // since the last key, click or mouse move
await setBadge(3); // the number on the Dock icon
await requestAttention(); // bounce the Dock icon
await muteOutput(); // mute default audio output (no-op if already muted)
await restoreOutput(); // restore the device muted above
```

macOS is supported first. `getIdleTime` also has a Windows implementation (`GetLastInputInfo`) that is untested, and rejects with `ERR_UNSUPPORTED` on Linux. `muteOutput` and `restoreOutput` use CoreAudio on macOS (tested), WASAPI on Windows (untested on hardware), and `wpctl` with fallback to `pactl` on Linux (untested on hardware). Start at login is written for Windows and Linux too, but only macOS has been tested; restart works on Unix, and content protection has an untested Windows implementation.

## Platforms

macOS is supported first. `getIdleTime` also has a Windows implementation that is untested and rejects with `ERR_UNSUPPORTED` on Linux; `muteOutput` and `restoreOutput` support macOS (tested), Windows (untested on hardware), and Linux (untested on hardware); start at login is written for Windows and Linux too but only macOS is tested; restart works on Unix; content protection, the badge and the bounce are macOS only for now.

## Limitations

The jump list on Windows is not tested. Elsewhere the Windows-only calls reject with `ERR_UNSUPPORTED`.

## Documentation

[docs/system.md](docs/system.md)

## License

MIT. See [LICENSE](LICENSE).
