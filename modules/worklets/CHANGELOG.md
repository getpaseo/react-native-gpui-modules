# Changelog

All notable changes to `@react-native-gpui/worklets` are listed here. Each version's section becomes the notes of its GitHub release.

## Unreleased

- Adds a frame-coalesced `requestFlush()` path on `gpui_worklets::Module` (`FrameScheduler`) so UI prop flushes defer to the next display frame, run `afterFrame` when callbacks or a pending flush ran, stop requesting frames once idle, report pending flush work to the test driver, and tear down cleanly without use-after-free.
- Creates worklet runtimes through `rngpui::activeJsEngine().makeSecondaryRuntime(...)` when the active JS engine provides it, falling back to Hermes only when `@react-native-gpui/hermes` is linked (`WORKLETS_USE_HERMES=1`), so V8-only builds compile and run with zero Hermes headers or libraries.
- Guards `UnpackerLoader`'s debug `evalWithSourceMap` path and provides a `queueMicrotask` / `HermesInternal.enqueueJob` bridge backed by `jsi::Runtime::queueMicrotask` on non-Hermes worklet runtimes.

## 0.13.0-alpha.1 - 2026-11-12

- Added a hook that runs after each frame's animation callbacks, which Reanimated uses to apply its pending updates.

## 0.13.0-alpha.0 - 2026-11-01

- First release, for `react-native-worklets` 0.13.x.
- Runs worklets on desktop, driven by the renderer's frame clock.
- Works with the npm release of `react-native-worklets`: the C++ fixes it needs for MSVC and Linux are applied to a copy in the build directory.
