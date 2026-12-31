# Changelog

All notable changes to `@react-native-gpui/async-storage` are listed here. Each version's section becomes the notes of its GitHub release.

## Unreleased

- Drop `serde_json`'s unused `preserve_order` feature. (Upstream `gpui` and `http_client` in `gpui-fast` still enable it via Cargo feature unification, so removing `IndexMap` from `serde_json::Value::Object` globally requires dropping it there too.)

## 3.1.0-alpha.1 - 2026-11-27

- First release, for `@react-native-async-storage/async-storage` 3.1.x: the default storage, named storages created with `createAsyncStorage`, and the legacy API, kept in redb databases.
