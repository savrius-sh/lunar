# Lunar

Lunar is a Telegram client for the Linux desktop, written in Rust on top of TDLib, with a Qt Quick (QML) interface bridged by [cxx-qt](https://github.com/KDAB/cxx-qt).

## What it does

You log in with a QR code or a phone number. Some accounts get their login code by email; Lunar asks for the address when Telegram wants one, then for the code. After the code, Lunar asks for the cloud password if the account has one, shows its hint, and can recover a forgotten password through the recovery email. New accounts are created in Telegram's own apps: for a number without an account, Lunar says so.

The chat list shows the last message, sent and read ticks, unread counts and pinned chats, and loads more as you scroll. Tabs above it switch between all chats, your chat folders and the archive. Right-clicking a chat mutes or unmutes it. "Secret chat" on a person's profile starts an end-to-end encrypted chat; such chats show a lock, and the field waits until the other side accepts. The search button in the chat header finds messages in that chat (Enter steps to older matches, Shift+Enter to newer) and has a calendar to go to a day. A message found in global search inside a forum opens its topic. "Select" in the message menu, or Ctrl+click, starts picking several messages to copy, forward or delete together; Escape stops. In groups, typing "@" lists matching members, and an "@" button with a count goes to unread messages that mention you. A bar under the header shows the pinned message; clicking it goes there and then to the next older one, and the message menu pins and unpins. The chat header says when a person was last online, how many members a group has, and who is typing or recording; the other side sees when you type. Text you type and leave unsent stays as a draft, synced with your other devices, and the list shows it in red. The search field finds your chats, public chats and channels you have not joined, and messages. A found message opens its chat scrolled to that message.

A group with topics opens at its list of topics: each one shows its last message and unread count, and a lock or pin when it is closed or pinned. Picking a topic shows only its messages, and what you send goes there. Back, or Esc, returns to the list.

A chat opens at the first unread message, with the date above the first message of each day. Only messages that have been on screen are marked as read. Text keeps its formatting and links. Mentions and Telegram links open inside Lunar, and a link that hides its address asks before it opens. Reactions work, limited to what the chat's admins allow. Paid star reactions are displayed but never sent. Custom emoji appear in text and in reactions.

Right-clicking a message lets you reply to it, edit it if it is yours (Up in an empty field edits your last one), forward it to another chat (with a comment, if you like), copy it, copy its link or delete it. A reply shows a quote of the message it answers; clicking the quote goes there. Forwarded messages name the original author. Links get a preview card with the site, title, a few lines and a picture. Polls and quizzes can be answered, and show the results once you vote; a vote can be taken back. Bots' buttons under messages work (callbacks, links, copy), and a bot's own keyboard appears above the field. The smiley button in the message field opens emoji, recent stickers, saved GIFs and your sticker sets; a sticker or GIF is sent on click. What you type may use markdown (`**bold**`, `__italic__`, `` `code` ``, `~~strike~~`, `||spoiler||`, `[text](url)`), which goes out as formatting. Ctrl+B and Ctrl+I wrap the selection, and so do Ctrl+Shift+M (code), Ctrl+Shift+X (strike) and Ctrl+Shift+P (spoiler).

Photos, videos, GIFs, stickers, voice messages, audio, documents and albums are supported. Videos play while they download, and you can seek. Previews are frames taken from the video, because Telegram's thumbnails are small. The viewer pages through the photos and videos of an album with the arrow keys. Pictures are sized the way Telegram Desktop sizes them: shrunk to fit 430 by 430 pixels, at least 100 pixels each way, filling the bubble to its edges with the time over the corner when there is no caption. Round video messages play inside the chat. GIFs, video messages, videos up to 10 MB and animated stickers also play by themselves, silent and looping; a switch in the storage settings turns that off. Voice messages show their waveform. With nothing typed, the send button records one; without a microphone it says so. Clicking a download in progress cancels it. Files can be pasted from the clipboard (a copied picture too) or dropped onto the chat; Lunar asks before it sends them.

In channels and groups Lunar checks your rights. If you cannot post, the message field is replaced by the reason or a Join button. At the end of a channel you have read, it offers the next channel with unread posts.

Clicking an avatar or a title opens the profile of a user, bot, group or channel. A user's profile can add them to your contacts or remove them.

The side menu holds your profile, contacts, the call log and settings. Your profile can be edited: name, bio, username and photo. In contacts, the plus button adds someone by phone number and right-clicking removes a contact. Lunar cannot make calls yet. Settings cover:

- notifications: Lunar's own switch, Telegram's defaults, and the chats with settings of their own;
- privacy, two-step verification and blocked users;
- storage, with clearing and cache limits;
- devices, background mode and the tray icon;
- night mode and language.

Notifications follow Telegram's own notification settings. A chat has one notification at a time, which lists its newest messages. Clicking it opens the chat. Where the notification server offers a reply field (KDE Plasma, swaync), an answer typed there is sent to the chat.

The interface is in English and Ukrainian.

## Building

Get an `api_id` and `api_hash` at <https://my.telegram.org> (API development tools). Copy `api.env.example` to `api.env` at the root of the repository and fill them in. `api.env` is ignored by git. The build bakes the keys into the binary, so people who run a built binary have nothing to configure. Then:

```bash
cargo run
```

The keys are XOR-masked with a key that changes on every build. That keeps them out of `strings` output, but it is obfuscation rather than encryption. `LUNAR_API_ID` and `LUNAR_API_HASH` in the environment override the baked-in keys.

You need Rust and Qt 6: `qt6-base`, `qt6-declarative`, `qt6-multimedia` and `qt6-imageformats`. With `qt6-tools`, translations are compiled; without it the build is English only. With `ffmpeg`, Lunar can animate custom emoji, take video preview frames, draw the waveform of voice messages you record, and play WEBM stickers and GIFs in the picker (as small animated WebPs, which costs far less than a video decoder per cell); without it, those fall back to still images and a flat waveform. With `qt6-lottie`, animated TGS stickers play; without it they show their still preview. TDLib (`libtdjson` 1.8.61) is downloaded by `tdlib-rs` during the first build.

Session data lives in `~/.local/share/lunar` and settings in `~/.config/lunar/Lunar.conf`.

## Development

### Live QML

```bash
LUNAR_QML_DIR=crates/lunar/qml cargo run
```

This loads QML from `crates/lunar/qml/` instead of from the binary, and reloads the interface in the same window whenever a `.qml` file is saved. The login and the chat list survive a reload, because `TgClient` lives in `Main.qml`, which is never reloaded. Changes to Rust, `Main.qml` or translations still need a rebuild.

When stderr is not a terminal, Qt sends QML errors to journald. Set `QT_FORCE_STDERR_LOGGING=1` to see them in the console.

### Translations

Strings in QML are written in English and wrapped in `qsTr()`. Each translation is `crates/lunar/i18n/lunar_<code>.ts`. The build compiles it with `lrelease` and embeds it, and the language menu lists whatever it finds. Rust never produces interface text: it passes codes (message kinds, login steps, TDLib error codes) and QML translates them. Qt's own texts, such as the text field's context menu, come from Qt's translations installed with Qt (`qt_<code>.qm` and `qtdeclarative_<code>.qm`) and switch with the language.

To add a language, for example Polish:

```bash
cd crates/lunar
/usr/lib/qt6/bin/lupdate qml -ts i18n/lunar_pl.ts -source-language en -target-language pl
/usr/lib/qt6/bin/linguist i18n/lunar_pl.ts
cargo build
```

After changing strings, refresh every file from `crates/lunar` with `/usr/lib/qt6/bin/lupdate qml -ts i18n/*.ts`.

### Tests

```bash
cargo test --workspace
```

## Architecture

The repository is a Cargo workspace with three crates:

| Crate | Contents |
|---|---|
| `crates/lunar-tg` | Everything that talks to TDLib, the local video streaming server and the baked-in API keys. No Qt. Its build script downloads `libtdjson`. |
| `crates/lunar-notify` | Desktop notifications over D-Bus. No Qt or TDLib. |
| `crates/lunar` | The application: QML, the cxx-qt bridges, icons, translations. It depends on the other two. |

The root `Cargo.toml` holds the shared version and dependency versions. `cargo run` at the root builds and starts the app.

```
QML  ──invokables──►  TgClient, MessageModel (cxx-qt)  ──Command──►  lunar-tg  ──►  TDLib
     ◄──properties──                                   ◄──Event────
```

### lunar-tg

TDLib's receive loop runs on its own thread and a tokio task processes updates, keeping the state of chats. The rest of the program never sees TDLib types. It sends `Command`s and receives `Event`s: login steps, chat list changes, profile data, search results and so on.

An open chat is a `ChatHandle`. While it exists, the chat is open in TDLib and its `ChatEvent`s (history pages, new, edited and deleted messages, file progress, reactions, rights) go to one listener. Dropping the handle closes the chat.

Video streaming lives in `stream.rs`. It is an HTTP server on 127.0.0.1, with a random token in every URL. When the player asks for a byte range, the server asks TDLib to download a few megabytes from that point and passes the bytes on as they arrive. It keeps about 30 seconds of playback ahead, so a closed or abandoned video stops downloading.

When the app quits, `Backend::shutdown` closes TDLib and waits for it, up to three seconds, so its databases are written out.

Preview frames come from `ffmpeg`. Lunar fetches the first megabyte of the video, adds the last megabyte when the MP4 index sits at the end, and caches the frame in `~/.local/share/lunar/frames`. Converted custom emoji are cached in `~/.local/share/lunar/emoji`, and unpacked TGS stickers in `~/.local/share/lunar/lottie`.

### lunar (the app)

`bridge.rs` defines `TgClient`. It holds the login state and is the model behind the chat list. It keeps every known chat and shows those of the selected list (all chats, a folder, the archive); a changed chat updates its row in place or moves it. Everything else the pages need (profile, contacts, settings, search results, storage, two-step verification) arrives as JSON properties, filled by `load…()` calls. Events from TDLib threads are queued onto the Qt thread.

`messages.rs` defines `MessageModel`, the history of one chat, newest first, for a bottom-to-top `ListView`. Messages of one album share a row. The model opens a chat at its first unread message, or around a given message, and loads older and newer pages as you scroll. Messages are marked as read only when `ChatPage` reports them on screen.

`clipboard.rs` reads files and pictures from the clipboard through a small C++ helper (`include/clipboard.h`), since cxx-qt-lib has no `QClipboard`.

`Main.qml` holds the window, the tray icon and `TgClient`. `App.qml` holds the theme and settings, and switches between the login page and the main screen. The main screen has the chat list on the left and one `ChatPage` on the right; below 720 px wide only one of them is visible. Menu sections open in a modal window (`SectionPage.qml`). Icons are SVG paths drawn by `Icon.qml`.

On startup Lunar writes `~/.local/share/applications/lunar.desktop` and its icon, so that Wayland compositors and panels can show it. With background mode on, closing the window hides it to the tray. Launch at login uses `~/.config/autostart`. Only one Lunar runs per data folder, since TDLib locks its database: launching it again shows the running window instead. The two find each other through `instance.sock` in the data folder (`instance.rs`).

## What's next

- Voice and video calls. Telegram calls need its tgcalls library (WebRTC underneath) built and bound, which is a project of its own.
- Animated custom emoji in the TGS format (only WebM ones animate now).

## License

GPL-3.0, see `LICENSE`.
