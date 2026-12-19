# Changelog

All notable changes to `@react-native-gpui/notifications` are listed here. Each version's section becomes the notes of its GitHub release.

## Unreleased

- Show, remove and receive taps on notifications through the GPUI runtime's system notification API, so they work on Linux and Windows as well as macOS.
- A tap carries the `data` and actions the notification was posted with, for as long as the app runs.
- A subtitle is shown as the first line of the body. Text input actions are plain buttons, `silent` is honoured only by an unbundled macOS build, and `dismiss` events are not delivered, because the system notification API has none of them.
- `getDisplayed` lists the notifications the app posted that were not since tapped or removed.
- Permission is reported on macOS only; on Linux and Windows it is `granted`.
- The module now depends on `react-native-gpui`.

## 0.0.1 - 2026-11-12

- First version.
- Show notifications with a title, subtitle, body, data and actions, including text input actions.
- Schedule notifications at a time, repeating hourly, daily, weekly or monthly, and cancel or list them.
- Report permission status, request permission and open the notification settings.
- Deliver `delivered`, `press`, `action` and `dismiss` events, and bring the app to the front on a tap.
- macOS only.
