---
id: desktop-notifications
title: Notifications
---

`@react-native-gpui/notifications` shows desktop notifications and schedules them for later, including daily, weekly and monthly repeats. Taps on a notification, and on its actions, arrive as events with the data it was posted with, and bring the app to the front. It works on macOS, Linux and Windows.

```shell
npm install @react-native-gpui/notifications
```

```js
import notifications from '@react-native-gpui/notifications';

if ((await notifications.requestPermission()) === 'granted') {
  await notifications.show({ title: 'Saved', body: 'Your note is synced.' });
}

await notifications.schedule(
  {
    id: 'reminder-1',
    title: 'Stand-up',
    body: 'Starts in five minutes',
    data: { noteId: '42' },
    actions: [{ id: 'snooze', title: 'Remind me in 5 minutes' }],
  },
  { timestamp: Date.now() + 60_000, repeat: 'daily' },
);

const subscription = notifications.onEvent(event => {
  if (event.type === 'action' && event.actionId === 'snooze') {
    // event.notification.data.noteId
  }
});
```

## Showing

`show(request)` posts a notification now and resolves with its id; without an `id` one is generated. A request has these fields, all optional:

| Field      | Description                                                                            |
| ---------- | -------------------------------------------------------------------------------------- |
| `id`       | Replaces a notification with the same id, and names it in the events about it.         |
| `title`    | The first line.                                                                        |
| `subtitle` | The first line of the body.                                                            |
| `body`     | The message.                                                                           |
| `silent`   | Skips the sound, in an unbundled macOS build only.                                     |
| `data`     | A map of strings handed back on events, kept until the app quits.                      |
| `actions`  | Buttons, each `{id, title}`. `input` is accepted, and the action stays a plain button. |

## Scheduling

`schedule(request, {timestamp, repeat})` fires at `timestamp`, in milliseconds since the epoch. `repeat` is `hourly`, `daily`, `weekly` or `monthly`; repeats keep the local time of day, and a monthly one keeps its day of the month, using the last day of shorter months. A time in the past rejects, except for a repeating trigger, which starts at its next occurrence.

Scheduled notifications are held by the running app. They are not kept across a restart, so schedule them again at launch. Notifications are not posted while the app is not running.

| Call                   | Effect                                               |
| ---------------------- | ---------------------------------------------------- |
| `cancel(id)`           | Cancels the scheduled and removes the delivered one  |
| `cancelScheduled(id?)` | One scheduled notification, or all                   |
| `cancelDisplayed(id?)` | One delivered notification, or all                   |
| `cancelAll()`          | Everything                                           |
| `getScheduled()`       | Scheduled notifications, soonest first               |
| `getDisplayed()`       | Notifications posted and not since tapped or removed |

## Permission

`getPermission()` resolves with `granted`, `denied` or `notDetermined`; `requestPermission()` asks once and resolves with the answer. `openSettings()` opens the system's notification settings. Only a bundled macOS app has a permission to report; on Linux and Windows both resolve with `granted`, and `openSettings()` does nothing.

## Events

`onEvent(listener)` receives `{type, notification, actionId?, input?}` and returns a subscription with `remove()`.

| `type`      | When                                                     |
| ----------- | -------------------------------------------------------- |
| `delivered` | A notification was posted.                               |
| `press`     | The notification was tapped. The app comes to the front. |
| `action`    | An action was tapped; `actionId` names it.               |
| `dismiss`   | Not delivered: the system does not report dismissals.    |

`getInitialEvent()` resolves with the tap that launched the app, once, or `null`.

The system reports a tap by the notification's `id` alone. The module keeps what it posted, so `event.notification` carries the `data` and actions of the notification, until the app quits. A tap on a notification from an earlier run arrives with its `id` only. Use ids that name what to open, such as an agent id, when a tap has to work after a restart.

## Platforms

Notifications go through the system notification API of the GPUI runtime: `UNUserNotificationCenter` on macOS, D-Bus on Linux and toasts on Windows. It posts a title, a body and buttons, and reports taps. Removing a notification is best-effort: Linux cannot take one back once it is shown, so it leaves the notification shade on its own; subtitles are folded into the body, and text input actions, silent notifications and dismissals are not available through it.

On macOS the center requires the app to run as a bundle, and a bundled app is asked for permission by its first notification. An unbundled debug binary posts through AppleScript instead: no actions, taps or `data` on events, `getPermission` reports `granted`, `getDisplayed` is empty, and `silent` is honoured.
