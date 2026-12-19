# @react-native-gpui/notifications

Desktop notifications for react-native-gpui apps: show a notification, schedule one for a time or on a daily, weekly or monthly repeat, cancel and list them, ask for permission, and receive taps and action presses as events.

## About

This is our own module; it has no upstream library.

## Install

```sh
npm install @react-native-gpui/notifications
```

## Usage

```js
import notifications from '@react-native-gpui/notifications';

await notifications.requestPermission();

await notifications.schedule(
  { id: 'standup', title: 'Stand-up', body: 'Starts in five minutes' },
  { timestamp: Date.now() + 60_000, repeat: 'daily' },
);

notifications.onEvent(event => {
  if (event.type === 'press') openNote(event.notification.data?.noteId);
});
```

Scheduled notifications live in the running app and are not kept across a restart. On macOS, actions, taps and permissions need the app to run as a bundle; an unbundled debug binary posts plain notifications only.

## Platforms

macOS, Linux and Windows, through the GPUI runtime's system notification API. macOS is tested, through `UNUserNotificationCenter` (the app has to run as a bundle for actions, taps and permissions; an unbundled debug binary posts plain notifications). Linux and Windows are not tested yet.

## Limitations

Scheduled notifications live in the running app and are not kept across a restart. `data` comes back on a tap only while the app that posted the notification is still running. Text input actions, silent notifications and dismissal events are not available through the system notification API.

## Documentation

[docs/notifications.md](docs/notifications.md)

## License

MIT. See [LICENSE](LICENSE).
