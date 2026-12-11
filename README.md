# Lunar – Telegram client for Linux

Lunar is an unofficial [Telegram][telegram] client for the Linux desktop, written in Rust on top of [TDLib][tdlib], with a Qt Quick interface.

The source code is published under GPLv3, the license is available [here](LICENSE).

## Features

* Login by QR code or phone number, cloud password and its recovery
* Chat folders, archive, forum topics, secret chats
* Replies, edits, forwards, reactions, pinned messages, mentions, polls, bot buttons
* Photos, videos, albums, voice messages and files; stickers, GIFs and custom emoji
* Search across chats and inside a chat, jump to a date
* Group and channel administration: info, permissions, admins, members, invite link
* Drafts synced with your other devices
* Optionally keeps messages that others delete, marked as deleted
* Profile, contacts, notifications, privacy, two-step verification, storage and devices
* Tray icon and background mode
* English and Ukrainian

Calls are not supported yet.

## Building

You need Rust and Qt 6 (`qt6-base`, `qt6-declarative`, `qt6-multimedia`, `qt6-imageformats`). Optional: `qt6-tools` for translations, `ffmpeg` for animated emoji, stickers, GIFs and video previews, `qt6-lottie` for TGS stickers. TDLib 1.8.61 is downloaded during the first build.

1. Get `api_id` and `api_hash` at <https://my.telegram.org>.
2. Copy `api.env.example` to `api.env` and fill them in.
3. Run `cargo run`.

The keys are baked into the binary. `LUNAR_API_ID` and `LUNAR_API_HASH` in the environment override them.

Data is kept in `~/.local/share/lunar`, settings in `~/.config/lunar/Lunar.conf`.

## Development

* `LUNAR_QML_DIR=crates/lunar/qml cargo run` reloads the interface whenever a `.qml` file is saved.
* `cargo test --workspace` runs the tests.
* Translations are in `crates/lunar/i18n`. Refresh them from `crates/lunar` with `lupdate qml -ts i18n/*.ts`.

The workspace has three crates: `lunar-tg` wraps TDLib (its types never leave this crate), `lunar-notify` shows desktop notifications over D-Bus, and `lunar` is the Qt Quick app.

## Third-party

* [TDLib][tdlib] ([Boost Software License](https://github.com/tdlib/td/blob/master/LICENSE_1_0.txt))
* [tdlib-rs](https://github.com/FedericoBruzzone/tdlib-rs) (MIT or Apache 2.0)
* Qt 6 ([LGPL](https://doc.qt.io/qt-6/lgpl.html))
* [cxx-qt](https://github.com/KDAB/cxx-qt) (MIT or Apache 2.0)
* FFmpeg ([LGPL](https://www.ffmpeg.org/legal.html)), optional

[telegram]: https://telegram.org
[tdlib]: https://github.com/tdlib/td
