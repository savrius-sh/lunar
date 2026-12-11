//! `MessageModel`: the history of one open chat, newest message first.
//!
//! QML:
//!     MessageModel { id: messages; Component.onCompleted: open(chatId) }
//!     ListView { model: messages; verticalLayoutDirection: ListView.BottomToTop }
//!     messages.loadOlder(); messages.loadNewer(); messages.markRead(id); messages.send(text)
//!
//! Messages of one album are one row: `album` holds their media as JSON.
//!
//! A chat with unread messages opens at the first of them (`firstUnreadId`; the
//! `positionAt` signal says which row to show) and loads newer pages as the view
//! scrolls down, until `newerComplete`. Messages are marked read only through
//! `markRead`, i.e. once the view has shown them.
//!
//! Roles: messageId, kind (see `tg::MessageKind`), text, date, isOutgoing, senderId, senderName, sendState
//! (0 sent, 1 sending, 2 failed), senderAvatarId / Path / Mini, and media roles
//! (see `MEDIA_ROLES`).
//! Destroying the model closes the chat in TDLib.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;

        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        type QList_QUrl = cxx_qt_lib::QList<cxx_qt_lib::QUrl>;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QAbstractListModel]
        #[qproperty(i64, chat_id, cxx_name = "chatId", READ, NOTIFY)]
        /// The forum topic shown (see `openTopic`); 0 for the whole chat.
        #[qproperty(i32, topic_id, cxx_name = "topicId", READ, NOTIFY)]
        /// A forum's topics as JSON: [{id, name, color: "#rrggbb", isGeneral,
        /// isPinned, isClosed, unread, mentions, lastMessage, lastSender, date}];
        /// "" until `loadTopics` is answered.
        #[qproperty(QString, topics, READ, NOTIFY)]
        /// Who is on the other side, as JSON: {kind: "user", presence, lastSeen}
        /// (presence as in the profile), {kind: "bot" | "me"}, {kind: "group",
        /// members} or {kind: "channel", subscribers}; "" until known.
        #[qproperty(QString, peer, READ, NOTIFY)]
        /// Who is typing (or recording, sending…) now, as JSON [{name, action}];
        /// see `ChatEvent::Action` for the actions.
        #[qproperty(QString, typing, READ, NOTIFY)]
        /// Pinned messages, newest first, as JSON [{id, sender, kind, text}]; "" for none.
        #[qproperty(QString, pinned, READ, NOTIFY)]
        /// Unread messages that mention the user.
        #[qproperty(i32, mentions, READ, NOTIFY)]
        /// Messages found in this chat, newest first: JSON [id]; "" for no search.
        #[qproperty(QString, found, READ, NOTIFY)]
        /// How many messages match in all (more than `found` may hold).
        #[qproperty(i32, found_total, cxx_name = "foundTotal", READ, NOTIFY)]
        /// A bot's keyboard for the field: JSON rows of button texts; "" for none.
        #[qproperty(QString, keyboard, READ, NOTIFY)]
        /// Members for the "@" being typed, as JSON [{id, name, username}].
        #[qproperty(QString, members, READ, NOTIFY)]
        /// The sticker picker's tabs as JSON [{id, title, imageId, imagePath}]:
        /// id "0" recent stickers, "-1" saved GIFs, then sticker sets (ids are
        /// strings: they do not fit a JavaScript number); "" until loaded.
        #[qproperty(QString, picker_tabs, cxx_name = "pickerTabs", READ, NOTIFY)]
        /// The open picker tab's items as JSON [{fileId, filePath, imageId,
        /// imagePath, mini, animated, lottie, outline, width, height, emoji,
        /// duration}].
        #[qproperty(QString, picker_items, cxx_name = "pickerItems", READ, NOTIFY)]
        #[qproperty(bool, loading, READ, NOTIFY)]
        #[qproperty(bool, complete, READ, NOTIFY)]
        #[qproperty(bool, newer_complete, cxx_name = "newerComplete", READ, NOTIFY)]
        #[qproperty(i64, first_unread_id, cxx_name = "firstUnreadId", READ, NOTIFY)]
        /// Our messages up to this id were read by the other side (two checkmarks).
        #[qproperty(i64, read_outbox_id, cxx_name = "readOutboxId", READ, NOTIFY)]
        #[qproperty(QString, error_text, cxx_name = "errorText", READ, NOTIFY)]
        /// What the user may do here, as JSON: {kind: "private" | "group" | "channel",
        /// canSend, canSendMedia, canJoin, isForum, restriction: "" | "readonly"
        /// | "restricted" | "banned" | "left"}; "" until known.
        #[qproperty(QString, access)]
        /// Grows each time a custom emoji's picture arrives: bindings that call
        /// `emojiImage()` depend on it to update.
        #[qproperty(i32, emoji_revision, cxx_name = "emojiRevision")]
        type MessageModel = super::MessageModelRust;
    }

    impl cxx_qt::Threading for MessageModel {}

    extern "RustQt" {
        /// Starts showing a chat: loads its newest messages and follows new ones.
        #[qinvokable]
        fn open(self: Pin<&mut MessageModel>, chat_id: i64);
        /// Shows a chat around one of its messages (found by search); `focusAt`
        /// follows. 0 is like `open()`.
        #[qinvokable]
        #[cxx_name = "openAt"]
        fn open_at(self: Pin<&mut MessageModel>, chat_id: i64, message_id: i64);
        /// Shows one topic of the open forum; 0 goes back to the whole chat.
        #[qinvokable]
        #[cxx_name = "openTopic"]
        fn open_topic(self: Pin<&mut MessageModel>, topic_id: i32);
        /// Votes for the options given as "0,2"; "" takes the vote back.
        #[qinvokable]
        fn vote(self: Pin<&mut MessageModel>, message_id: i64, options: &QString);
        /// Presses a bot's callback button; `botAnswer` may follow.
        #[qinvokable]
        #[cxx_name = "pressButton"]
        fn press_button(self: Pin<&mut MessageModel>, message_id: i64, data: &QString);
        /// Searches this chat (or topic); "" ends the search.
        #[qinvokable]
        #[cxx_name = "searchChat"]
        fn search_chat(self: Pin<&mut MessageModel>, query: &QString);
        /// Goes to the first message of the day containing `unix`.
        #[qinvokable]
        #[cxx_name = "jumpToDate"]
        fn jump_to_date(self: Pin<&mut MessageModel>, unix: i64);
        /// Opens a forum topic of a chat at a message (search results).
        #[qinvokable]
        #[cxx_name = "openTopicAt"]
        fn open_topic_at(self: Pin<&mut MessageModel>, chat_id: i64, topic_id: i32, message_id: i64);
        /// Goes to the oldest unread mention.
        #[qinvokable]
        #[cxx_name = "nextMention"]
        fn next_mention(self: Pin<&mut MessageModel>);
        /// Members for the word being typed, "@" included ("@" alone: recent
        /// ones); "" clears them.
        #[qinvokable]
        #[cxx_name = "searchMembers"]
        fn search_members(self: Pin<&mut MessageModel>, query: &QString);
        /// Loads the picker's tabs (once) and shows `tab`.
        #[qinvokable]
        #[cxx_name = "showPickerTab"]
        fn show_picker_tab(self: Pin<&mut MessageModel>, tab: &QString);
        #[qinvokable]
        #[cxx_name = "sendSticker"]
        fn send_sticker(self: Pin<&mut MessageModel>, file_id: i32, width: i32, height: i32, emoji: &QString, reply_to: i64);
        #[qinvokable]
        #[cxx_name = "sendGif"]
        fn send_gif(self: Pin<&mut MessageModel>, file_id: i32, width: i32, height: i32, duration: i32, reply_to: i64);
        /// Pins (`pin` true, for everyone) or unpins a message.
        #[qinvokable]
        #[cxx_name = "pinMessage"]
        fn pin_message(self: Pin<&mut MessageModel>, message_id: i64, pin: bool);
        /// Tells the other side the user is typing; call it as they type.
        #[qinvokable]
        #[cxx_name = "sendTyping"]
        fn send_typing(self: Pin<&mut MessageModel>);
        /// Forgets typing that was not renewed for 6 seconds; call it now and then.
        #[qinvokable]
        #[cxx_name = "pruneTyping"]
        fn prune_typing(self: Pin<&mut MessageModel>);
        /// Keeps typed text (markdown) as the chat's draft; "" drops it.
        #[qinvokable]
        #[cxx_name = "saveDraft"]
        fn save_draft(self: Pin<&mut MessageModel>, text: &QString, reply_to: i64);
        /// Asks for a message's text as markdown; `editTextReady` follows.
        #[qinvokable]
        #[cxx_name = "loadEditText"]
        fn load_edit_text(self: Pin<&mut MessageModel>, message_id: i64);
        /// Replaces a message's text (or caption) with `text` (markdown).
        #[qinvokable]
        #[cxx_name = "editMessage"]
        fn edit_message(self: Pin<&mut MessageModel>, message_id: i64, text: &QString);
        /// Our newest sent message that has text, to edit with the Up key; 0 if none.
        #[qinvokable]
        #[cxx_name = "lastOwnMessage"]
        fn last_own_message(self: &MessageModel) -> i64;
        /// Asks for the forum's topics; `topics` follows.
        #[qinvokable]
        #[cxx_name = "loadTopics"]
        fn load_topics(self: Pin<&mut MessageModel>);
        /// Loads the page before the oldest loaded message; no-op while loading.
        #[qinvokable]
        #[cxx_name = "loadOlder"]
        fn load_older(self: Pin<&mut MessageModel>);
        /// Loads the page after the newest loaded message; no-op once `newerComplete`.
        #[qinvokable]
        #[cxx_name = "loadNewer"]
        fn load_newer(self: Pin<&mut MessageModel>);
        /// Shows the newest messages again, dropping what is loaded (after opening at
        /// the first unread message, far from the end).
        #[qinvokable]
        #[cxx_name = "jumpToLatest"]
        fn jump_to_latest(self: Pin<&mut MessageModel>);
        /// The view has shown messages up to this one: mark them read.
        #[qinvokable]
        #[cxx_name = "markRead"]
        fn mark_read(self: Pin<&mut MessageModel>, message_id: i64);
        /// Rows `from` to `to` are on screen: TDLib refreshes their reactions and
        /// view counters (changes made on other devices) while they are.
        #[qinvokable]
        #[cxx_name = "markSeen"]
        fn mark_seen(self: Pin<&mut MessageModel>, from: i32, to: i32);
        /// Puts the emoji under a message, or takes it back if it is the user's.
        #[qinvokable]
        /// `custom_id`: a custom emoji's id as a string ("" for an ordinary emoji).
        fn react(self: Pin<&mut MessageModel>, message_id: i64, emoji: &QString, custom_id: &QString);
        /// A custom emoji's picture (local path; may be animated WebP), "" while
        /// not ready or when it has none. Depend on `emojiRevision`.
        #[qinvokable]
        #[cxx_name = "emojiImage"]
        fn emoji_image(self: &MessageModel, custom_id: &QString) -> QString;
        /// The ordinary emoji a custom emoji stands for, "" while unknown.
        #[qinvokable]
        #[cxx_name = "emojiFallback"]
        fn emoji_fallback(self: &MessageModel, custom_id: &QString) -> QString;
        /// Asks which emoji a message takes: answered by `reactionsAvailable`.
        #[qinvokable]
        #[cxx_name = "loadReactions"]
        fn load_reactions(self: Pin<&mut MessageModel>, message_id: i64);
        /// Asks what the context menu may offer for a message: answered by `menuReady`.
        #[qinvokable]
        #[cxx_name = "loadMenu"]
        fn load_menu(self: Pin<&mut MessageModel>, message_id: i64);
        /// Deletes the message and the rest of its album; `revoke`: for everyone.
        #[qinvokable]
        #[cxx_name = "deleteMessage"]
        fn delete_message(self: Pin<&mut MessageModel>, message_id: i64, revoke: bool);
        /// Deletes messages by id ("1,2,3"); `revoke` wherever that is allowed.
        #[qinvokable]
        #[cxx_name = "deleteMessages"]
        fn delete_messages(self: Pin<&mut MessageModel>, message_ids: &QString, revoke: bool);
        /// Joins the open group or channel; `access` follows.
        #[qinvokable]
        fn join(self: Pin<&mut MessageModel>);
        /// Sends a text message, as an answer to `reply_to` unless it is 0. Markdown
        /// (`**bold**`, `__italic__`, `` `code` ``, `[text](url)`) becomes formatting.
        /// Blank text is ignored.
        #[qinvokable]
        fn send(self: Pin<&mut MessageModel>, text: &QString, reply_to: i64);
        /// Sends local files (a FileDialog's selectedFiles) with an optional caption;
        /// several photos / videos go out as albums.
        #[qinvokable]
        #[cxx_name = "sendFiles"]
        fn send_files(self: Pin<&mut MessageModel>, files: &QList_QUrl, caption: &QString, reply_to: i64);
        /// Local files on the clipboard (copied files, or a copied picture saved
        /// as a file), one path per line; "" when it holds none.
        #[qinvokable]
        #[cxx_name = "clipboardFiles"]
        fn clipboard_files(self: &MessageModel) -> QString;
        /// Sends local files given as paths, one per line (`clipboardFiles`, drops).
        #[qinvokable]
        #[cxx_name = "sendPaths"]
        fn send_paths(self: Pin<&mut MessageModel>, paths: &QString, caption: &QString, reply_to: i64);
        /// Sends a recorded voice message: a file:// URL, its length in ms.
        #[qinvokable]
        #[cxx_name = "sendVoice"]
        fn send_voice(self: Pin<&mut MessageModel>, url: &QUrl, duration_ms: i64, reply_to: i64);
        /// Where to record the next voice message: a new file:// URL under
        /// Lunar's data folder.
        #[qinvokable]
        #[cxx_name = "voiceFileUrl"]
        fn voice_file_url(self: &MessageModel) -> QString;
        /// A downloaded TGS sticker as a Lottie JSON file path; "" if it cannot be read.
        #[qinvokable]
        #[cxx_name = "lottiePath"]
        fn lottie_path(self: &MessageModel, tgs_path: &QString) -> QString;
        /// Stops a download (fileId role).
        #[qinvokable]
        #[cxx_name = "cancelDownload"]
        fn cancel_download(self: Pin<&mut MessageModel>, file_id: i32);
        /// Forwards messages of the open chat to another chat, with an optional
        /// comment sent just before them.
        #[qinvokable]
        fn forward(self: Pin<&mut MessageModel>, message_ids: &QString, to_chat_id: i64, comment: &QString);
        /// Starts downloading a file (fileId / thumbId roles); rows update as it goes.
        #[qinvokable]
        fn download(self: Pin<&mut MessageModel>, file_id: i32);
        /// An address the media player can play the file from while it downloads.
        #[qinvokable]
        #[cxx_name = "streamUrl"]
        fn stream_url(self: &MessageModel, file_id: i32, duration: i32) -> QString;
    }

    extern "RustQt" {
        /// After opening at the first unread message: the row to bring into view.
        #[qsignal]
        #[cxx_name = "positionAt"]
        fn position_at(self: Pin<&mut MessageModel>, row: i32);
        /// After `openAt()`: the row holding the message to bring into view.
        #[qsignal]
        #[cxx_name = "focusAt"]
        fn focus_at(self: Pin<&mut MessageModel>, row: i32, message_id: i64);
        /// After opening: the draft left in this chat, as markdown.
        #[qsignal]
        #[cxx_name = "draftReady"]
        fn draft_ready(self: Pin<&mut MessageModel>, text: &QString);
        /// After `loadEditText()`: the message's text as markdown.
        /// A bot answered a pressed button: a note (`alert`: one to confirm) or a link.
        #[qsignal]
        #[cxx_name = "botAnswer"]
        fn bot_answer(self: Pin<&mut MessageModel>, text: &QString, alert: bool, url: &QString);
        #[qsignal]
        #[cxx_name = "editTextReady"]
        fn edit_text_ready(self: Pin<&mut MessageModel>, message_id: i64, text: &QString);
        /// After `loadMenu()`: {canDelete, canDeleteForAll, canEdit, link} as JSON.
        #[qsignal]
        #[cxx_name = "menuReady"]
        fn menu_ready(self: Pin<&mut MessageModel>, message_id: i64, menu: &QString);
        /// Emoji a message takes, as a JSON array, after `loadReactions()`.
        #[qsignal]
        #[cxx_name = "reactionsAvailable"]
        fn reactions_available(self: Pin<&mut MessageModel>, message_id: i64, emojis: &QString);
    }

    unsafe extern "RustQt" {
        #[inherit]
        #[qsignal]
        #[cxx_name = "dataChanged"]
        fn data_changed(self: Pin<&mut MessageModel>, top_left: &QModelIndex, bottom_right: &QModelIndex, roles: &QList_i32);
        #[inherit]
        fn index(self: &MessageModel, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
    }

    // QAbstractListModel plumbing.
    extern "RustQt" {
        #[inherit]
        #[cxx_name = "beginInsertRows"]
        unsafe fn begin_insert_rows(self: Pin<&mut MessageModel>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endInsertRows"]
        unsafe fn end_insert_rows(self: Pin<&mut MessageModel>);
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        unsafe fn begin_remove_rows(self: Pin<&mut MessageModel>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        unsafe fn end_remove_rows(self: Pin<&mut MessageModel>);

        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &MessageModel, parent: &QModelIndex) -> i32;
        #[qinvokable]
        #[cxx_override]
        fn data(self: &MessageModel, index: &QModelIndex, role: i32) -> QVariant;
        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &MessageModel) -> QHash_i32_QByteArray;
    }
}

use core::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QUrl, QVariant};

use lunar_tg::{self as tg, ChatEvent, ChatHandle, FileState, Media, MessageRow, ReplyPreview};
use std::collections::{HashMap, HashSet};

// Qt::UserRole is 256.
const ROLE_ID: i32 = 256;
const ROLE_TEXT: i32 = 257;
const ROLE_DATE: i32 = 258;
const ROLE_OUTGOING: i32 = 259;
const ROLE_SENDER_ID: i32 = 260;
const ROLE_SENDER_NAME: i32 = 261;
const ROLE_SEND_STATE: i32 = 262;
const ROLE_KIND: i32 = 263;
// Media; all empty / 0 for messages without any. See `tg::Media`.
const ROLE_FILE_ID: i32 = 264;
const ROLE_FILE_PATH: i32 = 265;
const ROLE_FILE_SIZE: i32 = 266;
const ROLE_FILE_DOWNLOADED: i32 = 267;
const ROLE_FILE_DOWNLOADING: i32 = 268;
const ROLE_THUMB_ID: i32 = 269;
const ROLE_THUMB_PATH: i32 = 270;
const ROLE_MINI: i32 = 271;
const ROLE_MEDIA_WIDTH: i32 = 272;
const ROLE_MEDIA_HEIGHT: i32 = 273;
const ROLE_DURATION: i32 = 274;
const ROLE_FILE_NAME: i32 = 275;
const ROLE_ANIMATED: i32 = 276;
// The sender's picture (groups show it next to messages).
const ROLE_SENDER_AVATAR_ID: i32 = 277;
const ROLE_SENDER_AVATAR_PATH: i32 = 278;
const ROLE_SENDER_AVATAR_MINI: i32 = 279;
// Albums: the media of every message in it as a JSON array ("" for a single
// message), and the oldest message's id (the row covers firstMessageId..messageId).
const ROLE_ALBUM: i32 = 280;
const ROLE_FIRST_ID: i32 = 281;
/// The text as rich text with links and formatting; "" when plain.
const ROLE_HTML: i32 = 282;
/// Reactions under the group (its caption message), JSON [{emoji, customId, count,
/// chosen, paid}]; see `reaction_key_json`.
const ROLE_REACTIONS: i32 = 283;
/// The message reactions go to: the one with the caption, else the oldest.
const ROLE_CAPTION_ID: i32 = 284;
/// Date of the row above (the next older one), 0 for the oldest loaded row: the
/// view puts a day separator where the day changes.
const ROLE_PREV_DATE: i32 = 285;
/// {id, sender, kind, text} of the message the row answers, "" for none; id 0
/// when it cannot be shown (deleted, another chat).
const ROLE_REPLY: i32 = 286;
/// Who wrote the forwarded original, "" when not forwarded.
const ROLE_FORWARD: i32 = 287;
/// Voice messages: loudness values 0–31, comma-separated; "" for none.
const ROLE_WAVEFORM: i32 = 288;
/// A TGS sticker: animated with Qt Lottie when it is installed (`lottiePath`).
const ROLE_LOTTIE: i32 = 289;
/// Changed after it was sent ("edited" by the time).
const ROLE_EDITED: i32 = 290;
/// Deleted for good, shown from Lunar's copy.
const ROLE_DELETED: i32 = 294;
/// A link's preview card as JSON {url, site, title, description, photoId,
/// photoPath, mini}; "" for none.
const ROLE_LINK: i32 = 291;
/// A poll as JSON {options: [{text, voters, percent, chosen}], total, anonymous,
/// multiple, quiz, correct, closed}; "" for none.
const ROLE_POLL: i32 = 292;
/// A bot's buttons as JSON rows [[{text, kind, value}]], kind "callback", "url",
/// "copy" or "other"; "" for none.
const ROLE_BUTTONS: i32 = 293;

const MEDIA_ROLES: [(i32, &str); 13] = [
    (ROLE_FILE_ID, "fileId"),
    (ROLE_FILE_PATH, "filePath"),
    (ROLE_FILE_SIZE, "fileSize"),
    (ROLE_FILE_DOWNLOADED, "fileDownloaded"),
    (ROLE_FILE_DOWNLOADING, "fileDownloading"),
    (ROLE_THUMB_ID, "thumbId"),
    (ROLE_THUMB_PATH, "thumbPath"),
    (ROLE_MINI, "mini"),
    (ROLE_MEDIA_WIDTH, "mediaWidth"),
    (ROLE_MEDIA_HEIGHT, "mediaHeight"),
    (ROLE_DURATION, "duration"),
    (ROLE_FILE_NAME, "fileName"),
    (ROLE_ANIMATED, "animated"),
];

/// One row of the view: a message, or the messages of one album (oldest first).
#[derive(Clone)]
struct Group {
    items: Vec<MessageRow>,
}

impl Group {
    fn album_id(&self) -> i64 {
        self.items[0].album_id
    }

    fn oldest(&self) -> &MessageRow {
        &self.items[0]
    }

    fn newest(&self) -> &MessageRow {
        self.items.last().unwrap()
    }

    /// The album's text sits on one of its messages (usually the first).
    fn caption(&self) -> &MessageRow {
        self.items.iter().find(|m| !m.text.is_empty()).unwrap_or(self.oldest())
    }
}

/// Newest first, like the rows: consecutive messages of one album become one group.
fn group(messages: Vec<MessageRow>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for message in messages {
        match groups.last_mut() {
            Some(last) if message.album_id != 0 && last.album_id() == message.album_id => {
                last.items.insert(0, message);
            }
            _ => groups.push(Group { items: vec![message] }),
        }
    }
    groups
}

#[derive(Default)]
pub struct MessageModelRust {
    chat_id: i64,
    topic_id: i32,
    topics: QString,
    peer: QString,
    typing: QString,
    pinned: QString,
    picker_tabs: QString,
    mentions: i32,
    found: QString,
    found_total: i32,
    search_query: String,
    keyboard: QString,
    members: QString,
    member_query: Option<String>,
    picker_items: QString,
    picker_tab: i64,
    tabs: Vec<tg::PickerTab>,
    items: Vec<tg::PickerItem>,
    /// Small animations of picker files, by file id: "" while being made (or
    /// when they could not be).
    previews: HashMap<i32, String>,
    /// Who acts now: sender id, name, action, since when.
    actions: Vec<(i64, String, &'static str, std::time::Instant)>,
    /// When `sendTyping` last told TDLib.
    typing_sent: Option<std::time::Instant>,
    loading: bool,
    complete: bool,
    newer_complete: bool,
    first_unread_id: i64,
    read_outbox_id: i64,
    loading_newer: bool,
    /// Messages up to this id are read; `markRead` sends only what goes past it.
    read_up_to: i64,
    error_text: QString,
    access: QString,
    emoji_revision: i32,
    /// Newest first: row 0 sits at the bottom of a BottomToTop ListView.
    rows: Vec<Group>,
    chat: Option<ChatHandle>,
    /// What messages answer, by the answering message's id.
    replies: HashMap<i64, ReplyPreview>,
    /// Already asked for (`ChatHandle::load_reply`), answered or not.
    asked_replies: HashSet<i64>,
}

impl qobject::MessageModel {
    fn open(self: Pin<&mut Self>, chat_id: i64) {
        self.open_at(chat_id, 0);
    }

    fn open_topic(mut self: Pin<&mut Self>, topic_id: i32) {
        if self.chat.is_none() || self.topic_id == topic_id {
            return;
        }
        let chat_id = self.chat_id;
        self.as_mut().show(chat_id, topic_id, 0);
    }

    fn search_chat(mut self: Pin<&mut Self>, query: &QString) {
        let query = query.to_string();
        self.as_mut().rust_mut().search_query = query.clone();
        if query.trim().is_empty() {
            self.as_mut().put_found(QString::default(), 0);
        } else if let Some(chat) = &self.chat {
            chat.search(query);
        }
    }

    fn put_found(mut self: Pin<&mut Self>, found: QString, total: i32) {
        if self.found != found {
            self.as_mut().rust_mut().found = found;
            self.as_mut().found_changed();
        }
        if self.found_total != total {
            self.as_mut().rust_mut().found_total = total;
            self.as_mut().found_total_changed();
        }
    }

    fn jump_to_date(self: Pin<&mut Self>, unix: i64) {
        if let Some(chat) = &self.chat {
            chat.jump_to_date(unix as i32);
        }
    }

    fn open_topic_at(mut self: Pin<&mut Self>, chat_id: i64, topic_id: i32, message_id: i64) {
        if self.chat.is_none() || self.chat_id != chat_id {
            self.as_mut().set_access(QString::default());
            self.as_mut().put_peer(String::new());
            self.as_mut().put_topics(QString::default());
        }
        self.as_mut().show(chat_id, topic_id, message_id);
    }

    fn vote(self: Pin<&mut Self>, message_id: i64, options: &QString) {
        let options: Vec<i32> = options.to_string().split(',').filter_map(|o| o.trim().parse().ok()).collect();
        if let Some(chat) = &self.chat {
            chat.vote(message_id, options);
        }
    }

    fn press_button(self: Pin<&mut Self>, message_id: i64, data: &QString) {
        if let Some(chat) = &self.chat {
            chat.press_button(message_id, data.to_string());
        }
    }

    fn next_mention(self: Pin<&mut Self>) {
        if let Some(chat) = &self.chat {
            chat.next_mention();
        }
    }

    fn search_members(mut self: Pin<&mut Self>, query: &QString) {
        let query = query.to_string();
        if query.is_empty() && self.member_query.is_none() {
            return;
        }
        if query.is_empty() {
            self.as_mut().rust_mut().member_query = None;
            self.as_mut().put_members(QString::default());
            return;
        }
        let name = query.trim_start_matches('@').to_string();
        if let Some(chat) = &self.chat {
            chat.search_members(name.clone());
        }
        self.as_mut().rust_mut().member_query = Some(name);
    }

    fn put_members(mut self: Pin<&mut Self>, members: QString) {
        if self.members != members {
            self.as_mut().rust_mut().members = members;
            self.as_mut().members_changed();
        }
    }

    fn put_mentions(mut self: Pin<&mut Self>, count: i32) {
        if self.mentions != count {
            self.as_mut().rust_mut().mentions = count;
            self.as_mut().mentions_changed();
        }
    }

    fn show_picker_tab(mut self: Pin<&mut Self>, tab: &QString) {
        let Ok(tab) = tab.to_string().parse::<i64>() else { return };
        let Some(chat) = &self.chat else { return };
        if self.tabs.is_empty() {
            chat.load_picker_tabs();
        }
        chat.load_picker_items(tab);
        if self.picker_tab != tab {
            self.as_mut().rust_mut().picker_tab = tab;
            self.as_mut().rust_mut().items.clear();
            self.as_mut().publish_picker();
        }
    }

    fn send_sticker(self: Pin<&mut Self>, file_id: i32, width: i32, height: i32, emoji: &QString, reply_to: i64) {
        if let Some(chat) = &self.chat {
            chat.send_sticker(file_id, width, height, emoji.to_string(), reply_to);
        }
    }

    fn send_gif(self: Pin<&mut Self>, file_id: i32, width: i32, height: i32, duration: i32, reply_to: i64) {
        if let Some(chat) = &self.chat {
            chat.send_gif(file_id, width, height, duration, reply_to);
        }
    }

    /// Re-sends the picker's JSON (after loading, or a picture arrived).
    fn publish_picker(mut self: Pin<&mut Self>) {
        // Downloaded WEBM stickers and GIFs: ask for their small animation.
        let wanted: Vec<(i32, String)> = self
            .items
            .iter()
            .filter(|i| i.animated && !i.lottie && !i.file.path.is_empty() && i.preview.is_empty())
            .filter(|i| !self.previews.contains_key(&i.file.id))
            .map(|i| (i.file.id, i.file.path.clone()))
            .collect();
        for (id, path) in wanted {
            self.as_mut().rust_mut().previews.insert(id, String::new());
            if let Some(chat) = &self.chat {
                chat.picker_preview(id, path);
            }
        }
        let tabs: Vec<serde_json::Value> = self
            .tabs
            .iter()
            .map(|t| serde_json::json!({ "id": t.id.to_string(), "title": t.title, "imageId": t.image.id, "imagePath": t.image.path }))
            .collect();
        let items: Vec<serde_json::Value> = self
            .items
            .iter()
            .map(|i| {
                serde_json::json!({
                    "fileId": i.file_id, "filePath": i.file.path, "imageId": i.image.id, "imagePath": i.image.path, "mini": i.mini,
                    "animated": i.animated, "lottie": i.lottie, "outline": i.outline, "preview": i.preview,
                    "width": i.width, "height": i.height, "emoji": i.emoji, "duration": i.duration,
                })
            })
            .collect();
        let tabs = if tabs.is_empty() { QString::default() } else { QString::from(&serde_json::Value::Array(tabs).to_string()) };
        let items = QString::from(&serde_json::Value::Array(items).to_string());
        if self.picker_tabs != tabs {
            self.as_mut().rust_mut().picker_tabs = tabs;
            self.as_mut().picker_tabs_changed();
        }
        if self.picker_items != items {
            self.as_mut().rust_mut().picker_items = items;
            self.as_mut().picker_items_changed();
        }
    }

    fn pin_message(self: Pin<&mut Self>, message_id: i64, pin: bool) {
        if let Some(chat) = &self.chat {
            chat.pin(message_id, pin);
        }
    }

    fn send_typing(mut self: Pin<&mut Self>) {
        // TDLib's action lasts about 5 s: once every 4 is enough.
        if self.typing_sent.is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(4)) {
            return;
        }
        if let Some(chat) = &self.chat {
            chat.typing();
        }
        self.as_mut().rust_mut().typing_sent = Some(std::time::Instant::now());
    }

    fn prune_typing(mut self: Pin<&mut Self>) {
        let before = self.actions.len();
        self.as_mut().rust_mut().actions.retain(|a| a.3.elapsed() < std::time::Duration::from_secs(6));
        if self.actions.len() != before {
            self.as_mut().publish_typing();
        }
    }

    fn publish_typing(mut self: Pin<&mut Self>) {
        let items: Vec<serde_json::Value> =
            self.actions.iter().map(|(_, name, action, _)| serde_json::json!({ "name": name, "action": action })).collect();
        let json = if items.is_empty() { String::new() } else { serde_json::Value::Array(items).to_string() };
        let json = QString::from(&json);
        if self.typing != json {
            self.as_mut().rust_mut().typing = json;
            self.as_mut().typing_changed();
        }
    }

    fn put_peer(mut self: Pin<&mut Self>, json: String) {
        let json = QString::from(&json);
        if self.peer != json {
            self.as_mut().rust_mut().peer = json;
            self.as_mut().peer_changed();
        }
    }

    fn save_draft(self: Pin<&mut Self>, text: &QString, reply_to: i64) {
        if let Some(chat) = &self.chat {
            chat.save_draft(text.to_string(), reply_to);
        }
    }

    fn load_edit_text(self: Pin<&mut Self>, message_id: i64) {
        if let Some(chat) = &self.chat {
            chat.load_edit_text(message_id);
        }
    }

    fn edit_message(self: Pin<&mut Self>, message_id: i64, text: &QString) {
        if let Some(chat) = &self.chat {
            chat.edit(message_id, text.to_string());
        }
    }

    fn last_own_message(&self) -> i64 {
        self.rows
            .iter()
            .flat_map(|g| g.items.iter().rev())
            .find(|m| m.is_outgoing && m.state == tg::SendState::Sent && m.kind == tg::MessageKind::Text)
            .map_or(0, |m| m.id)
    }

    fn load_topics(self: Pin<&mut Self>) {
        if let Some(chat) = &self.chat {
            chat.load_topics();
        }
    }

    fn open_at(mut self: Pin<&mut Self>, chat_id: i64, message_id: i64) {
        if self.chat.is_some() && self.chat_id == chat_id {
            // Already showing it: only move to the message.
            if message_id != 0 {
                if let Some((at, _)) = self.find(message_id) {
                    self.as_mut().focus_at(at as i32, message_id);
                } else if let Some(chat) = &self.chat {
                    chat.load_around(message_id);
                    self.as_mut().set_loading(true);
                }
            }
            return;
        }
        // Kept when only the topic changes, so a forum stays one.
        self.as_mut().set_access(QString::default());
        self.as_mut().put_peer(String::new());
        self.as_mut().put_topics(QString::default());
        self.as_mut().show(chat_id, 0, message_id);
    }

    fn put_topics(mut self: Pin<&mut Self>, topics: QString) {
        if self.topics != topics {
            self.as_mut().rust_mut().topics = topics;
            self.as_mut().topics_changed();
        }
    }

    /// Opens the chat (or one of its topics) afresh, at `message_id` unless it is 0.
    fn show(mut self: Pin<&mut Self>, chat_id: i64, topic_id: i32, message_id: i64) {
        let Some(backend) = tg::backend() else { return };
        self.as_mut().clear();
        self.as_mut().rust_mut().actions.clear();
        if !self.pinned.is_empty() {
            self.as_mut().rust_mut().pinned = QString::default();
            self.as_mut().pinned_changed();
        }
        self.as_mut().rust_mut().typing_sent = None;
        self.as_mut().publish_typing();
        self.as_mut().put_mentions(0);
        self.as_mut().rust_mut().search_query.clear();
        self.as_mut().put_found(QString::default(), 0);
        if !self.keyboard.is_empty() {
            self.as_mut().rust_mut().keyboard = QString::default();
            self.as_mut().keyboard_changed();
        }
        self.as_mut().rust_mut().member_query = None;
        self.as_mut().put_members(QString::default());
        self.as_mut().set_complete(false);
        self.as_mut().set_newer_complete(true);
        self.as_mut().set_first_unread(0);
        self.as_mut().set_read_outbox(0);
        self.as_mut().set_error(String::new());
        self.as_mut().rust_mut().loading_newer = false;
        self.as_mut().rust_mut().read_up_to = 0;
        self.as_mut().rust_mut().replies.clear();
        self.as_mut().rust_mut().asked_replies.clear();

        // Chat events come from TDLib threads; queue them onto the Qt thread.
        // If this object is gone by then, queue() fails and the event is dropped.
        let qt_thread = self.qt_thread();
        let handle = backend.open_chat(chat_id, topic_id, move |event| {
            let _ = qt_thread.queue(move |model| model.apply(event));
        });
        // Replacing the old handle closes the previous chat.
        self.as_mut().rust_mut().chat = Some(handle);
        self.as_mut().rust_mut().chat_id = chat_id;
        self.as_mut().chat_id_changed();
        if self.topic_id != topic_id {
            self.as_mut().rust_mut().topic_id = topic_id;
            self.as_mut().topic_id_changed();
        }

        // `Opened` decides where to start.
        if let Some(chat) = &self.chat {
            chat.load_pinned();
            chat.load_keyboard();
            if message_id != 0 {
                chat.load_around(message_id);
            } else {
                chat.load_initial();
            }
        }
        self.as_mut().set_loading(true);
    }

    fn react(self: Pin<&mut Self>, message_id: i64, emoji: &QString, custom_id: &QString) {
        let key = match custom_id.to_string().parse::<i64>() {
            Ok(id) if id != 0 => tg::ReactionKey::Custom(id),
            _ => tg::ReactionKey::Emoji(emoji.to_string()),
        };
        let chosen = self
            .find(message_id)
            .map(|(g, i)| &self.rows[g].items[i])
            .is_some_and(|m| m.reactions.iter().any(|r| r.key == key && r.chosen));
        if let Some(chat) = &self.chat {
            chat.react(message_id, key, !chosen);
        }
    }

    fn emoji_image(&self, custom_id: &QString) -> QString {
        let id = custom_id.to_string().parse().unwrap_or(0);
        QString::from(&tg::custom_emoji(id).1)
    }

    fn emoji_fallback(&self, custom_id: &QString) -> QString {
        let id = custom_id.to_string().parse().unwrap_or(0);
        QString::from(&tg::custom_emoji(id).0)
    }

    fn load_reactions(self: Pin<&mut Self>, message_id: i64) {
        if let Some(chat) = &self.chat {
            chat.load_reactions(message_id);
        }
    }

    fn load_menu(self: Pin<&mut Self>, message_id: i64) {
        if let Some(chat) = &self.chat {
            chat.load_menu(message_id);
        }
    }

    fn delete_message(self: Pin<&mut Self>, message_id: i64, revoke: bool) {
        let Some((g, _)) = self.find(message_id) else { return };
        let ids: Vec<i64> = self.rows[g].items.iter().map(|m| m.id).collect();
        if let Some(chat) = &self.chat {
            chat.delete(ids, revoke);
        }
    }

    fn delete_messages(self: Pin<&mut Self>, message_ids: &QString, revoke: bool) {
        let ids: Vec<i64> = message_ids.to_string().split(',').filter_map(|id| id.trim().parse().ok()).collect();
        if let (Some(chat), false) = (&self.chat, ids.is_empty()) {
            chat.delete(ids, revoke);
        }
    }

    fn join(self: Pin<&mut Self>) {
        if let Some(chat) = &self.chat {
            chat.join();
        }
    }

    fn load_newer(mut self: Pin<&mut Self>) {
        if self.loading_newer || self.newer_complete || self.loading {
            return;
        }
        let Some(newest) = self.rows.first().map(|g| g.newest().id) else { return };
        let Some(chat) = &self.chat else { return };
        chat.load_newer(newest);
        self.as_mut().rust_mut().loading_newer = true;
    }

    fn jump_to_latest(mut self: Pin<&mut Self>) {
        if self.newer_complete {
            return;
        }
        self.as_mut().clear();
        self.as_mut().set_complete(false);
        self.as_mut().set_newer_complete(true);
        self.as_mut().rust_mut().loading_newer = false;
        self.as_mut().set_loading(false);
        self.load_older();
    }

    fn mark_read(mut self: Pin<&mut Self>, message_id: i64) {
        // Pending messages have temporary ids; only real ones count.
        let sent = self.find(message_id).is_some_and(|(g, i)| self.rows[g].items[i].state == tg::SendState::Sent);
        if message_id <= self.read_up_to || !sent {
            return;
        }
        if let Some(chat) = &self.chat {
            chat.view(message_id);
        }
        self.as_mut().rust_mut().read_up_to = message_id;
    }

    fn mark_seen(self: Pin<&mut Self>, from: i32, to: i32) {
        let (from, to) = (from.min(to).max(0) as usize, from.max(to).max(0) as usize);
        let ids: Vec<i64> = self
            .rows
            .iter()
            .skip(from)
            .take(to + 1 - from)
            .flat_map(|g| g.items.iter())
            .filter(|m| m.state == tg::SendState::Sent)
            .map(|m| m.id)
            .collect();
        if let Some(chat) = &self.chat {
            chat.seen(ids);
        }
    }

    fn load_older(mut self: Pin<&mut Self>) {
        if self.loading || self.complete {
            return;
        }
        let Some(chat) = &self.chat else { return };
        // Message ids grow within a chat, so the last row holds the oldest one.
        chat.load_history(self.rows.last().map_or(0, |g| g.oldest().id));
        self.as_mut().set_loading(true);
    }

    fn send(mut self: Pin<&mut Self>, text: &QString, reply_to: i64) {
        let text = text.to_string();
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        // The new message goes at the end, so show the end.
        self.as_mut().jump_to_latest();
        if let Some(chat) = &self.chat {
            chat.send_text(text.to_owned(), reply_to);
            self.as_mut().set_error(String::new());
        }
    }

    fn send_files(mut self: Pin<&mut Self>, files: &QList<QUrl>, caption: &QString, reply_to: i64) {
        let paths: Vec<String> = files.iter().filter_map(|url| url.to_local_file()).map(|p| p.to_string()).collect();
        if paths.is_empty() {
            return;
        }
        self.as_mut().jump_to_latest();
        if let Some(chat) = &self.chat {
            chat.send_files(paths, caption.to_string().trim().to_owned(), reply_to);
            self.as_mut().set_error(String::new());
        }
    }

    fn clipboard_files(&self) -> QString {
        QString::from(&crate::clipboard::files().join("\n"))
    }

    fn send_paths(mut self: Pin<&mut Self>, paths: &QString, caption: &QString, reply_to: i64) {
        let paths: Vec<String> = paths.to_string().lines().filter(|p| !p.is_empty()).map(str::to_owned).collect();
        if paths.is_empty() {
            return;
        }
        self.as_mut().jump_to_latest();
        if let Some(chat) = &self.chat {
            chat.send_files(paths, caption.to_string().trim().to_owned(), reply_to);
            self.as_mut().set_error(String::new());
        }
    }

    fn send_voice(mut self: Pin<&mut Self>, url: &QUrl, duration_ms: i64, reply_to: i64) {
        let Some(path) = url.to_local_file() else { return };
        // Shorter is a slip of the finger, not a message.
        if duration_ms < 700 {
            let _ = std::fs::remove_file(path.to_string());
            return;
        }
        self.as_mut().jump_to_latest();
        if let Some(chat) = &self.chat {
            chat.send_voice(path.to_string(), ((duration_ms + 500) / 1000) as i32, reply_to);
        }
    }

    fn lottie_path(&self, tgs_path: &QString) -> QString {
        QString::from(&tg::lottie_json(&tgs_path.to_string()).unwrap_or_default())
    }

    fn voice_file_url(&self) -> QString {
        let dir = tg::data_dir().join("voice");
        let _ = std::fs::create_dir_all(&dir);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        QString::from(&format!("file://{}", dir.join(format!("{stamp}.ogg")).display()))
    }

    fn cancel_download(self: Pin<&mut Self>, file_id: i32) {
        if let Some(chat) = &self.chat {
            if file_id != 0 {
                chat.cancel_download(file_id);
            }
        }
    }

    /// `message_ids`: comma-separated (an album is several messages).
    fn forward(self: Pin<&mut Self>, message_ids: &QString, to_chat_id: i64, comment: &QString) {
        let ids: Vec<i64> = message_ids.to_string().split(',').filter_map(|id| id.trim().parse().ok()).collect();
        if ids.is_empty() || to_chat_id == 0 {
            return;
        }
        if let Some(backend) = tg::backend() {
            backend.send(tg::Command::Forward { from_chat_id: self.chat_id, message_ids: ids, to_chat_id, comment: comment.to_string() });
        }
    }

    /// Asks for the quotes of answers that have none yet.
    fn want_replies(mut self: Pin<&mut Self>, messages: &[MessageRow]) {
        for message in messages.iter().filter(|m| m.has_reply) {
            if self.as_mut().rust_mut().asked_replies.insert(message.id) {
                if let Some(chat) = &self.chat {
                    chat.load_reply(message.id);
                }
            }
        }
    }

    fn stream_url(&self, file_id: i32, duration: i32) -> QString {
        QString::from(&lunar_tg::stream::url(file_id, duration))
    }

    fn download(self: Pin<&mut Self>, file_id: i32) {
        if file_id == 0 {
            return;
        }
        if let Some(chat) = &self.chat {
            chat.download(file_id);
        }
    }

    fn apply(mut self: Pin<&mut Self>, event: ChatEvent) {
        match event {
            ChatEvent::Opened { messages, first_unread, last_read, read_outbox, older_complete, newer_complete, focus } => {
                self.as_mut().rust_mut().read_up_to = last_read;
                self.as_mut().set_read_outbox(read_outbox);
                self.as_mut().set_loading(false);
                if messages.is_empty() {
                    // Nothing unread: start from the newest messages.
                    self.load_older();
                    return;
                }
                self.as_mut().clear();
                self.as_mut().want_replies(&messages);
                self.as_mut().push_older(messages);
                self.as_mut().set_complete(older_complete);
                self.as_mut().set_newer_complete(newer_complete);
                self.as_mut().set_first_unread(first_unread);
                if focus != 0 {
                    // The message may be gone; then the nearest loaded row.
                    let at = self.find(focus).map(|(g, _)| g).or_else(|| self.rows.iter().position(|g| g.oldest().id <= focus));
                    self.as_mut().focus_at(at.unwrap_or(0) as i32, focus);
                } else if let Some((at, _)) = self.find(first_unread) {
                    self.as_mut().position_at(at as i32);
                }
            }
            ChatEvent::Newer { messages, complete } => {
                self.as_mut().rust_mut().loading_newer = false;
                self.as_mut().want_replies(&messages);
                let newest = self.rows.first().map_or(0, |g| g.newest().id);
                self.as_mut().push_newer(messages.into_iter().filter(|m| m.id > newest).collect());
                self.as_mut().set_newer_complete(complete);
            }
            ChatEvent::History { messages, complete } => {
                // Keep only rows older than what is loaded (a new message may have
                // arrived while the page was on its way).
                self.as_mut().want_replies(&messages);
                let oldest = self.rows.last().map_or(i64::MAX, |g| g.oldest().id);
                self.as_mut().push_older(messages.into_iter().filter(|m| m.id < oldest).collect());
                self.as_mut().set_complete(complete);
                self.as_mut().set_loading(false);
            }
            ChatEvent::Added(message) => {
                // Far from the end (opened at an unread message): it arrives with
                // the newer pages instead.
                if !self.newer_complete {
                    return;
                }
                self.as_mut().want_replies(std::slice::from_ref(&message));
                if let Some(at) = self.find(message.id) {
                    self.replace_item(at, message);
                } else {
                    self.push_newer(vec![message]);
                }
            }
            ChatEvent::Replaced { old_id, message } => {
                // The quote was asked for under the temporary id: keep it under
                // the server's, or ask again if it has not come yet.
                let preview = self.as_mut().rust_mut().replies.remove(&old_id);
                // A failed lookup for the pending message is not the answer.
                if let Some(preview) = preview.filter(|p| p.kind != tg::MessageKind::Deleted) {
                    self.as_mut().rust_mut().replies.insert(message.id, preview);
                    self.as_mut().rust_mut().asked_replies.insert(message.id);
                } else {
                    self.as_mut().want_replies(std::slice::from_ref(&message));
                }
                if let Some(at) = self.find(old_id) {
                    self.replace_item(at, message);
                }
            }
            ChatEvent::Edited { id, kind, text, html, media, link, poll } => {
                if let Some(at) = self.find(id) {
                    let mut message = self.rows[at.0].items[at.1].clone();
                    message.link = link;
                    message.poll = poll;
                    message.kind = kind;
                    message.text = text;
                    message.html = html;
                    message.media = media;
                    self.replace_item(at, message);
                }
            }
            ChatEvent::Buttons { id, buttons } => {
                if let Some(at) = self.find(id) {
                    let mut message = self.rows[at.0].items[at.1].clone();
                    message.buttons = buttons;
                    self.replace_item(at, message);
                }
            }
            ChatEvent::BotAnswer { text, alert, url } => {
                self.as_mut().bot_answer(&QString::from(&text), alert, &QString::from(&url));
            }
            ChatEvent::Keyboard(rows) => {
                let json = if rows.is_empty() { String::new() } else { serde_json::json!(rows).to_string() };
                let json = QString::from(&json);
                if self.keyboard != json {
                    self.as_mut().rust_mut().keyboard = json;
                    self.as_mut().keyboard_changed();
                }
            }
            ChatEvent::KeyboardChanged => {
                if let Some(chat) = &self.chat {
                    chat.load_keyboard();
                }
            }
            ChatEvent::MarkedEdited(id) => {
                if let Some(at) = self.find(id) {
                    let mut message = self.rows[at.0].items[at.1].clone();
                    message.edited = true;
                    self.replace_item(at, message);
                }
            }
            ChatEvent::Peer(peer) => {
                let json = match peer {
                    tg::Peer::User(presence) => {
                        let (presence, last_seen) = presence.parts();
                        serde_json::json!({ "kind": "user", "presence": presence, "lastSeen": last_seen })
                    }
                    tg::Peer::Bot => serde_json::json!({ "kind": "bot" }),
                    tg::Peer::Me => serde_json::json!({ "kind": "me" }),
                    tg::Peer::Group { members } => serde_json::json!({ "kind": "group", "members": members }),
                    tg::Peer::Channel { subscribers } => serde_json::json!({ "kind": "channel", "subscribers": subscribers }),
                };
                self.as_mut().put_peer(json.to_string());
            }
            ChatEvent::Presence(presence) => {
                // Only a person's chat shows presence.
                if self.peer.to_string().contains("\"user\"") {
                    let (presence, last_seen) = presence.parts();
                    let json = serde_json::json!({ "kind": "user", "presence": presence, "lastSeen": last_seen });
                    self.as_mut().put_peer(json.to_string());
                }
            }
            ChatEvent::Action { sender_id, name, action } => {
                self.as_mut().rust_mut().actions.retain(|a| a.0 != sender_id);
                if !action.is_empty() {
                    self.as_mut().rust_mut().actions.push((sender_id, name, action, std::time::Instant::now()));
                }
                self.as_mut().publish_typing();
            }
            ChatEvent::Pinned(list) => {
                let items: Vec<serde_json::Value> = list
                    .iter()
                    .map(|p| serde_json::json!({ "id": p.message_id as f64, "sender": p.sender_name, "kind": p.kind.as_str(), "text": p.text }))
                    .collect();
                let json = if items.is_empty() { String::new() } else { serde_json::Value::Array(items).to_string() };
                self.as_mut().rust_mut().pinned = QString::from(&json);
                self.as_mut().pinned_changed();
            }
            ChatEvent::Mentions(count) => self.as_mut().put_mentions(count),
            ChatEvent::Found { query, ids, total } => {
                // Only the answer to what is typed now.
                if query == self.search_query {
                    let json = serde_json::json!(ids.iter().map(|&id| id as f64).collect::<Vec<_>>()).to_string();
                    self.as_mut().put_found(QString::from(&json), total);
                }
            }
            ChatEvent::JumpTo(id) => {
                let chat_id = self.chat_id;
                self.as_mut().open_at(chat_id, id);
            }
            ChatEvent::Members { query, members } => {
                // An answer to an older query: what is typed now asked again.
                if self.member_query.as_deref() == Some(query.as_str()) {
                    let items: Vec<serde_json::Value> = members
                        .iter()
                        .map(|m| serde_json::json!({ "id": m.user_id as f64, "name": m.name, "username": m.username }))
                        .collect();
                    self.as_mut().put_members(QString::from(&serde_json::Value::Array(items).to_string()));
                }
            }
            ChatEvent::PickerTabs(tabs) => {
                self.as_mut().rust_mut().tabs = tabs;
                self.as_mut().publish_picker();
            }
            ChatEvent::PickerPreview { file_id, path } => {
                self.as_mut().rust_mut().previews.insert(file_id, path.clone());
                let mut changed = false;
                for item in &mut self.as_mut().rust_mut().items {
                    if item.file.id == file_id && item.preview != path {
                        item.preview = path.clone();
                        changed = true;
                    }
                }
                if changed {
                    self.as_mut().publish_picker();
                }
            }
            ChatEvent::PickerItems { tab, items } => {
                if tab == self.picker_tab {
                    let mut items = items;
                    for item in &mut items {
                        if let Some(preview) = self.previews.get(&item.file.id) {
                            item.preview = preview.clone();
                        }
                    }
                    self.as_mut().rust_mut().items = items;
                    self.as_mut().publish_picker();
                }
            }
            ChatEvent::PinsChanged => {
                if let Some(chat) = &self.chat {
                    chat.load_pinned();
                }
            }
            ChatEvent::Draft(text) => {
                self.as_mut().draft_ready(&QString::from(&text));
            }
            ChatEvent::EditText { id, text } => {
                self.as_mut().edit_text_ready(id, &QString::from(&text));
            }
            ChatEvent::Deleted(ids) => {
                for id in ids {
                    let Some((g, i)) = self.find(id) else { continue };
                    if self.rows[g].items.len() > 1 {
                        let mut group = self.rows[g].clone();
                        group.items.remove(i);
                        self.as_mut().replace_group(g, group);
                    } else {
                        let at = g as i32;
                        unsafe {
                            self.as_mut().begin_remove_rows(&QModelIndex::default(), at, at);
                            self.as_mut().rust_mut().rows.remove(g);
                            self.as_mut().end_remove_rows();
                        }
                        // The row below now has another neighbour above it.
                        if g > 0 {
                            self.as_mut().refresh_row(g - 1);
                        }
                    }
                }
            }
            ChatEvent::File(file) => {
                // The picker's pictures.
                let mut picked = false;
                for tab in &mut self.as_mut().rust_mut().tabs {
                    if tab.image.id == file.id {
                        tab.image = file.clone();
                        picked = true;
                    }
                }
                for item in &mut self.as_mut().rust_mut().items {
                    if item.image.id == file.id {
                        item.image = file.clone();
                        picked = true;
                    }
                    if item.file.id == file.id {
                        item.file = file.clone();
                        picked = true;
                    }
                }
                if picked {
                    self.as_mut().publish_picker();
                }
                // Usually one message; a forwarded file can appear in a few.
                for g in 0..self.rows.len() {
                    let mut group = self.rows[g].clone();
                    let mut changed = false;
                    for message in &mut group.items {
                        if let Some(media) = message.media.as_mut() {
                            if media.file.id == file.id {
                                media.file = file.clone();
                                changed = true;
                            }
                            if media.thumb.id == file.id {
                                media.thumb = file.clone();
                                changed = true;
                            }
                        }
                        if let Some(link) = message.link.as_mut().filter(|l| l.photo.id == file.id) {
                            link.photo = file.clone();
                            changed = true;
                        }
                        if message.sender_avatar.file.id == file.id {
                            message.sender_avatar.file = file.clone();
                            changed = true;
                        }
                    }
                    if changed {
                        self.as_mut().replace_group(g, group);
                    }
                }
            }
            ChatEvent::ReadOutbox(id) => self.as_mut().set_read_outbox(id),
            ChatEvent::Reactions { id, reactions } => {
                if let Some(at) = self.find(id) {
                    let mut message = self.rows[at.0].items[at.1].clone();
                    message.reactions = reactions;
                    self.replace_item(at, message);
                }
            }
            ChatEvent::MessageMenu { id, can_delete, can_delete_for_all, can_edit, can_pin, is_pinned, link } => {
                let json = serde_json::json!({ "canDelete": can_delete, "canDeleteForAll": can_delete_for_all, "canEdit": can_edit, "canPin": can_pin, "isPinned": is_pinned, "link": link });
                self.as_mut().menu_ready(id, &QString::from(&json.to_string()));
            }
            ChatEvent::Reply { id, preview } => {
                self.as_mut().rust_mut().replies.insert(id, preview);
                if let Some((g, _)) = self.find(id) {
                    self.as_mut().refresh_row(g);
                }
            }
            ChatEvent::FrameReady(file_id) => {
                for g in 0..self.rows.len() {
                    if self.rows[g].items.iter().any(|m| m.media.as_ref().is_some_and(|media| media.file.id == file_id)) {
                        let group = self.rows[g].clone();
                        self.as_mut().replace_group(g, group);
                    }
                }
            }
            ChatEvent::EmojiReady(emoji_id) => {
                let revision = self.emoji_revision + 1;
                self.as_mut().set_emoji_revision(revision);
                for g in 0..self.rows.len() {
                    if self.rows[g].items.iter().any(|m| m.emoji_ids.contains(&emoji_id)) {
                        let group = self.rows[g].clone();
                        self.as_mut().replace_group(g, group);
                    }
                }
            }
            ChatEvent::AvailableReactions { id, reactions } => {
                let items: Vec<serde_json::Value> = reactions.iter().map(reaction_key_json).collect();
                let json = serde_json::Value::Array(items).to_string();
                self.as_mut().reactions_available(id, &QString::from(&json));
            }
            ChatEvent::Access(access) => {
                let json = serde_json::json!({
                    "kind": access.kind.as_str(),
                    "canSend": access.can_send,
                    "canSendMedia": access.can_send_media,
                    "canJoin": access.can_join,
                    "isForum": access.is_forum,
                    "isSecret": access.is_secret,
                    "restriction": access.restriction.as_str(),
                });
                self.as_mut().set_access(QString::from(&json.to_string()));
            }
            ChatEvent::Topics(topics) => {
                let items: Vec<serde_json::Value> = topics
                    .iter()
                    .map(|t| {
                        serde_json::json!({
                            "id": t.id,
                            "name": t.name,
                            "color": format!("#{:06x}", t.color & 0xff_ffff),
                            "isGeneral": t.is_general,
                            "isPinned": t.is_pinned,
                            "isClosed": t.is_closed,
                            "unread": t.unread_count,
                            "mentions": t.mention_count,
                            "lastMessage": t.last_message,
                            "lastSender": t.last_sender,
                            "date": t.date,
                        })
                    })
                    .collect();
                self.as_mut().put_topics(QString::from(&serde_json::Value::Array(items).to_string()));
            }
            // Only the list on screen is refreshed; opening it again loads it anew.
            ChatEvent::TopicsChanged => {
                if self.topic_id == 0 && !self.topics.is_empty() {
                    if let Some(chat) = &self.chat {
                        chat.load_topics();
                    }
                }
            }
            ChatEvent::Error(message) => {
                self.as_mut().set_loading(false);
                self.as_mut().rust_mut().loading_newer = false;
                self.set_error(message);
            }
        }
    }

    /// Row and position in its album of a message.
    fn find(&self, id: i64) -> Option<(usize, usize)> {
        self.rows
            .iter()
            .enumerate()
            .find_map(|(g, group)| group.items.iter().position(|m| m.id == id).map(|i| (g, i)))
    }

    /// Older messages (newest first) after the last row; the first may finish its album.
    fn push_older(mut self: Pin<&mut Self>, messages: Vec<MessageRow>) {
        let mut groups = group(messages);
        if groups.is_empty() {
            return;
        }
        if let Some(last) = self.rows.last() {
            if last.album_id() != 0 && last.album_id() == groups[0].album_id() {
                let mut merged = last.clone();
                let head = groups.remove(0);
                merged.items.splice(0..0, head.items);
                let at = self.rows.len() - 1;
                self.as_mut().replace_group(at, merged);
            }
        }
        if groups.is_empty() {
            return;
        }
        let first = self.rows.len() as i32;
        let last = first + groups.len() as i32 - 1;
        unsafe {
            self.as_mut().begin_insert_rows(&QModelIndex::default(), first, last);
            self.as_mut().rust_mut().rows.extend(groups);
            self.as_mut().end_insert_rows();
        }
        // The previously oldest row now has one above it (`prevDate`).
        if first > 0 {
            self.as_mut().refresh_row(first as usize - 1);
        }
    }

    /// Newer messages (newest first) before row 0; the oldest may continue its album.
    fn push_newer(mut self: Pin<&mut Self>, messages: Vec<MessageRow>) {
        let mut groups = group(messages);
        if groups.is_empty() {
            return;
        }
        if let Some(first) = self.rows.first() {
            let tail = groups.last().unwrap();
            if first.album_id() != 0 && first.album_id() == tail.album_id() {
                let mut merged = first.clone();
                merged.items.extend(groups.pop().unwrap().items);
                merged.items.sort_by_key(|m| m.id);
                self.as_mut().replace_group(0, merged);
            }
        }
        if groups.is_empty() {
            return;
        }
        let last = groups.len() as i32 - 1;
        unsafe {
            self.as_mut().begin_insert_rows(&QModelIndex::default(), 0, last);
            self.as_mut().rust_mut().rows.splice(0..0, groups);
            self.as_mut().end_insert_rows();
        }
    }

    fn replace_item(self: Pin<&mut Self>, (g, i): (usize, usize), message: MessageRow) {
        let mut group = self.rows[g].clone();
        group.items[i] = message;
        group.items.sort_by_key(|m| m.id);
        self.replace_group(g, group);
    }

    /// Tells the view a row's data changed without replacing it.
    fn refresh_row(mut self: Pin<&mut Self>, at: usize) {
        let index = self.index(at as i32, 0, &QModelIndex::default());
        self.as_mut().data_changed(&index, &index, &QList::default());
    }

    fn replace_group(mut self: Pin<&mut Self>, at: usize, group: Group) {
        self.as_mut().rust_mut().rows[at] = group;
        let index = self.index(at as i32, 0, &QModelIndex::default());
        // An empty role list means "every role may have changed".
        self.as_mut().data_changed(&index, &index, &QList::default());
    }

    fn clear(mut self: Pin<&mut Self>) {
        if self.rows.is_empty() {
            return;
        }
        let last = self.rows.len() as i32 - 1;
        unsafe {
            self.as_mut().begin_remove_rows(&QModelIndex::default(), 0, last);
            self.as_mut().rust_mut().rows.clear();
            self.as_mut().end_remove_rows();
        }
    }

    fn set_loading(mut self: Pin<&mut Self>, loading: bool) {
        if self.loading != loading {
            self.as_mut().rust_mut().loading = loading;
            self.loading_changed();
        }
    }

    fn set_complete(mut self: Pin<&mut Self>, complete: bool) {
        if self.complete != complete {
            self.as_mut().rust_mut().complete = complete;
            self.complete_changed();
        }
    }

    fn set_newer_complete(mut self: Pin<&mut Self>, complete: bool) {
        if self.newer_complete != complete {
            self.as_mut().rust_mut().newer_complete = complete;
            self.newer_complete_changed();
        }
    }

    fn set_read_outbox(mut self: Pin<&mut Self>, id: i64) {
        if self.read_outbox_id != id {
            self.as_mut().rust_mut().read_outbox_id = id;
            self.read_outbox_id_changed();
        }
    }

    fn set_first_unread(mut self: Pin<&mut Self>, id: i64) {
        if self.first_unread_id != id {
            self.as_mut().rust_mut().first_unread_id = id;
            self.first_unread_id_changed();
        }
    }

    fn set_error(mut self: Pin<&mut Self>, message: String) {
        let text = QString::from(&message);
        if self.error_text != text {
            self.as_mut().rust_mut().error_text = text;
            self.error_text_changed();
        }
    }

    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        self.rows.len() as i32
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(group) = self.rows.get(index.row() as usize) else {
            return QVariant::default();
        };
        // An album reads as its newest message (time, state, read marks), with the
        // caption and media of its own.
        let row = group.newest();
        match role {
            // QML numbers are doubles; ids fit in their 53-bit mantissa.
            ROLE_ID => QVariant::from(&(row.id as f64)),
            ROLE_FIRST_ID => QVariant::from(&(group.oldest().id as f64)),
            ROLE_TEXT => QVariant::from(&QString::from(&group.caption().text)),
            ROLE_HTML => QVariant::from(&QString::from(&tg::render_custom_emoji(&group.caption().html, 20))),
            ROLE_REACTIONS => {
                let items: Vec<serde_json::Value> = group
                    .caption()
                    .reactions
                    .iter()
                    .map(|r| {
                        let mut item = reaction_key_json(&r.key);
                        item["count"] = r.count.into();
                        item["chosen"] = r.chosen.into();
                        item["paid"] = r.paid.into();
                        item
                    })
                    .collect();
                QVariant::from(&QString::from(&serde_json::Value::Array(items).to_string()))
            }
            ROLE_CAPTION_ID => QVariant::from(&(group.caption().id as f64)),
            ROLE_REPLY => {
                let caption = group.caption();
                let json = match self.replies.get(&caption.id) {
                    Some(r) => serde_json::json!({ "id": r.message_id as f64, "sender": r.sender_name, "kind": r.kind.as_str(), "text": r.text }).to_string(),
                    // Not here yet: a placeholder keeps the bubble from jumping.
                    None if caption.has_reply => serde_json::json!({ "id": 0, "sender": "", "kind": "text", "text": "" }).to_string(),
                    None => String::new(),
                };
                QVariant::from(&QString::from(&json))
            }
            ROLE_FORWARD => QVariant::from(&QString::from(&group.caption().forward_from)),
            ROLE_LOTTIE => QVariant::from(&row.media.as_ref().is_some_and(|m| m.lottie)),
            ROLE_EDITED => QVariant::from(&group.items.iter().any(|m| m.edited)),
            ROLE_DELETED => QVariant::from(&group.items.iter().any(|m| m.deleted)),
            ROLE_POLL => {
                let json = group.caption().poll.as_ref().map(|p| {
                    let options: Vec<serde_json::Value> = p
                        .options
                        .iter()
                        .map(|o| serde_json::json!({ "text": o.text, "voters": o.voters, "percent": o.percent, "chosen": o.chosen }))
                        .collect();
                    serde_json::json!({
                        "options": options, "total": p.total_voters, "anonymous": p.anonymous, "multiple": p.multiple,
                        "quiz": p.quiz, "correct": p.correct, "closed": p.closed,
                    })
                    .to_string()
                });
                QVariant::from(&QString::from(&json.unwrap_or_default()))
            }
            ROLE_BUTTONS => {
                let buttons = &group.caption().buttons;
                let json = if buttons.is_empty() {
                    String::new()
                } else {
                    let rows: Vec<Vec<serde_json::Value>> = buttons
                        .iter()
                        .map(|row| {
                            row.iter()
                                .map(|b| {
                                    let (text, kind, value) = match b {
                                        tg::BotButton::Callback { text, data } => (text, "callback", data.as_str()),
                                        tg::BotButton::Url { text, url } => (text, "url", url.as_str()),
                                        tg::BotButton::CopyText { text, copy } => (text, "copy", copy.as_str()),
                                        tg::BotButton::Other { text } => (text, "other", ""),
                                    };
                                    serde_json::json!({ "text": text, "kind": kind, "value": value })
                                })
                                .collect()
                        })
                        .collect();
                    serde_json::json!(rows).to_string()
                };
                QVariant::from(&QString::from(&json))
            }
            ROLE_LINK => {
                let json = group.caption().link.as_ref().map(|l| {
                    serde_json::json!({
                        "url": l.url, "site": l.site, "title": l.title, "description": l.description,
                        "photoId": l.photo.id, "photoPath": l.photo.path, "mini": l.mini,
                    })
                    .to_string()
                });
                QVariant::from(&QString::from(&json.unwrap_or_default()))
            }
            ROLE_WAVEFORM => {
                let waveform = row.media.as_ref().map(|m| m.waveform.iter().map(u8::to_string).collect::<Vec<_>>().join(","));
                QVariant::from(&QString::from(&waveform.unwrap_or_default()))
            }
            ROLE_PREV_DATE => {
                let older = self.rows.get(index.row() as usize + 1);
                QVariant::from(&(older.map_or(0, |g| g.newest().date) as f64))
            }
            ROLE_DATE => QVariant::from(&(row.date as f64)),
            ROLE_OUTGOING => QVariant::from(&row.is_outgoing),
            ROLE_SENDER_ID => QVariant::from(&(row.sender_id as f64)),
            ROLE_SENDER_NAME => QVariant::from(&QString::from(&row.sender_name)),
            // Failed beats sending beats sent.
            ROLE_SEND_STATE => QVariant::from(&group.items.iter().map(|m| m.state as i32).max().unwrap_or(0)),
            ROLE_KIND => QVariant::from(&QString::from(group.oldest().kind.as_str())),
            _ if (ROLE_FILE_ID..=ROLE_ANIMATED).contains(&role) => media_data(group.oldest().media.as_ref(), role),
            ROLE_ALBUM => QVariant::from(&QString::from(&album_json(group))),
            ROLE_SENDER_AVATAR_ID => QVariant::from(&row.sender_avatar.file.id),
            ROLE_SENDER_AVATAR_PATH => QVariant::from(&QString::from(&row.sender_avatar.file.path)),
            ROLE_SENDER_AVATAR_MINI => QVariant::from(&QString::from(&row.sender_avatar.mini)),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        roles.insert(ROLE_ID, QByteArray::from("messageId"));
        roles.insert(ROLE_FIRST_ID, QByteArray::from("firstMessageId"));
        roles.insert(ROLE_ALBUM, QByteArray::from("album"));
        roles.insert(ROLE_TEXT, QByteArray::from("text"));
        roles.insert(ROLE_HTML, QByteArray::from("html"));
        roles.insert(ROLE_REACTIONS, QByteArray::from("reactions"));
        roles.insert(ROLE_CAPTION_ID, QByteArray::from("captionId"));
        roles.insert(ROLE_PREV_DATE, QByteArray::from("prevDate"));
        roles.insert(ROLE_REPLY, QByteArray::from("reply"));
        roles.insert(ROLE_FORWARD, QByteArray::from("forwardFrom"));
        roles.insert(ROLE_WAVEFORM, QByteArray::from("waveform"));
        roles.insert(ROLE_LOTTIE, QByteArray::from("lottie"));
        roles.insert(ROLE_EDITED, QByteArray::from("edited"));
        roles.insert(ROLE_DELETED, QByteArray::from("deleted"));
        roles.insert(ROLE_LINK, QByteArray::from("link"));
        roles.insert(ROLE_POLL, QByteArray::from("poll"));
        roles.insert(ROLE_BUTTONS, QByteArray::from("buttons"));
        roles.insert(ROLE_DATE, QByteArray::from("date"));
        roles.insert(ROLE_OUTGOING, QByteArray::from("isOutgoing"));
        roles.insert(ROLE_SENDER_ID, QByteArray::from("senderId"));
        roles.insert(ROLE_SENDER_NAME, QByteArray::from("senderName"));
        roles.insert(ROLE_SEND_STATE, QByteArray::from("sendState"));
        roles.insert(ROLE_KIND, QByteArray::from("kind"));
        roles.insert(ROLE_SENDER_AVATAR_ID, QByteArray::from("senderAvatarId"));
        roles.insert(ROLE_SENDER_AVATAR_PATH, QByteArray::from("senderAvatarPath"));
        roles.insert(ROLE_SENDER_AVATAR_MINI, QByteArray::from("senderAvatarMini"));
        for (role, name) in MEDIA_ROLES {
            roles.insert(role, QByteArray::from(name));
        }
        roles
    }
}

/// The still shown for media: a frame taken from the video when there is one
/// (sharper than a small thumbnail), else the thumbnail.
fn preview_path(media: &Media) -> String {
    if media.frame_source.is_some() {
        let frame = tg::video_frame(media.file.id);
        if !frame.is_empty() {
            return frame;
        }
    }
    media.thumb.path.clone()
}

/// `[{kind, fileId, filePath, fileSize, fileDownloaded, fileDownloading, thumbId,
/// thumbPath, mini, mediaWidth, mediaHeight, duration, fileName, animated}, ...]`,
/// oldest first, named like the media roles; "" unless the row is an album.
fn album_json(group: &Group) -> String {
    if group.items.len() < 2 {
        return String::new();
    }
    let empty = Media::default();
    let items: Vec<serde_json::Value> = group
        .items
        .iter()
        .map(|m| {
            let media = m.media.as_ref().unwrap_or(&empty);
            serde_json::json!({
                "id": m.id as f64,
                "kind": m.kind.as_str(),
                "fileId": media.file.id,
                "filePath": media.file.path,
                "fileSize": media.file.size,
                "fileDownloaded": media.file.downloaded,
                "fileDownloading": media.file.downloading,
                "thumbId": media.thumb.id,
                "thumbPath": preview_path(media),
                "mini": media.mini,
                "mediaWidth": media.width,
                "mediaHeight": media.height,
                "duration": media.duration,
                "fileName": media.file_name,
                "animated": media.animated,
            })
        })
        .collect();
    serde_json::Value::Array(items).to_string()
}

/// Media roles of one row; messages without media give empty values.
fn media_data(media: Option<&Media>, role: i32) -> QVariant {
    let empty = Media::default();
    let media = media.unwrap_or(&empty);
    let file: &FileState = &media.file;
    match role {
        ROLE_FILE_ID => QVariant::from(&file.id),
        ROLE_FILE_PATH => QVariant::from(&QString::from(&file.path)),
        ROLE_FILE_SIZE => QVariant::from(&(file.size as f64)),
        ROLE_FILE_DOWNLOADED => QVariant::from(&(file.downloaded as f64)),
        ROLE_FILE_DOWNLOADING => QVariant::from(&file.downloading),
        ROLE_THUMB_ID => QVariant::from(&media.thumb.id),
        ROLE_THUMB_PATH => QVariant::from(&QString::from(&preview_path(media))),
        ROLE_MINI => QVariant::from(&QString::from(&media.mini)),
        ROLE_MEDIA_WIDTH => QVariant::from(&media.width),
        ROLE_MEDIA_HEIGHT => QVariant::from(&media.height),
        ROLE_DURATION => QVariant::from(&media.duration),
        ROLE_FILE_NAME => QVariant::from(&QString::from(&media.file_name)),
        ROLE_ANIMATED => QVariant::from(&media.animated),
        _ => QVariant::default(),
    }
}

/// {emoji, customId}: an ordinary emoji, or a custom one by id (a string: ids do
/// not fit a JS number) with the emoji it stands for, if known yet.
fn reaction_key_json(key: &tg::ReactionKey) -> serde_json::Value {
    match key {
        tg::ReactionKey::Emoji(emoji) => serde_json::json!({ "emoji": emoji, "customId": "" }),
        tg::ReactionKey::Custom(id) => serde_json::json!({ "emoji": tg::custom_emoji(*id).0, "customId": id.to_string() }),
    }
}
