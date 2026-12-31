# Changelog

All notable changes to `@react-native-gpui/screens` are listed here. Each version's section becomes the notes of its GitHub release.

## Unreleased

- Stop intercepting Escape in `RNSScreenStack` so JS focused controls, overlays, and keybindings receive Escape instead of unconditionally dismissing the top screen.
- While a module animates a layout prop, core can fold the commits that touch no screens component instead of applying each one.
- Builds against gpui-fast `e5249452`, and needs the runtime from getpaseo/react-native-gpui `a1453040` or newer.

## 4.28.0-alpha.2 - 2026-11-12

- Builds against gpui-fast `5392403`.

## 4.28.0-alpha.1 - 2026-11-05

- Builds against gpui-fast `9e455ae`, which needs Rust 1.98 or newer.

## 4.28.0-alpha.0 - 2026-11-01

- First release, for `react-native-screens` 4.28.x.
- Native stacks and screens on desktop, for React Navigation.
