//! TDLib side: owns the client, runs the receive loop on its own thread and turns
//! raw TDLib updates into a few high-level events for the UI.
//!
//! The UI never touches TDLib types: it sends `Command`s and receives `Event`s.
//!
//! The crate has no Qt in it: the app (crates/lunar) queues events onto the Qt
//! thread itself.

pub mod kept;
mod keys;
pub mod stream;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use tdlib_rs::enums::{
    AuthorizationState, ChatList, ChatMemberStatus, ChatType, InputMessageContent, MessageContent, MessageSender,
    CallDiscardReason, FileType, FoundMessages, MessageSendingState, Messages, NotificationSettingsScope, NotificationType,
    OptionValue, ScopeNotificationSettings, Sessions, Update, User, UserFullInfo, UserPrivacySetting,
    UserPrivacySettingRule, UserPrivacySettingRules, UserStatus, Users,
};
use tdlib_rs::{functions, types};
use tokio::sync::mpsc;

/// Where the user is in the login flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthStep {
    Starting,
    Phone,
    Code,
    Password,
    /// Telegram wants an email address to send login codes to.
    Email,
    /// The login code went to the email address (`Event::EmailCodeSent`).
    EmailCode,
    /// Waiting for another logged-in device to scan a QR code (`Event::QrLink`).
    Qr,
    Ready,
    /// The number has no account. Lunar does not sign up new accounts: that is
    /// done in Telegram's own apps.
    SignUp,
    /// A step this client does not handle.
    Unsupported,
    /// No api_id / api_hash: neither baked in nor in the environment.
    NoApiKeys,
    Closed,
}

impl AuthStep {
    pub fn as_str(self) -> &'static str {
        match self {
            AuthStep::Starting => "starting",
            AuthStep::Phone => "phone",
            AuthStep::Code => "code",
            AuthStep::Password => "password",
            AuthStep::Email => "email",
            AuthStep::EmailCode => "emailcode",
            AuthStep::Qr => "qr",
            AuthStep::Ready => "ready",
            AuthStep::SignUp => "signup",
            AuthStep::Unsupported => "unsupported",
            AuthStep::NoApiKeys => "nokeys",
            AuthStep::Closed => "closed",
        }
    }
}

/// What a message holds. The UI turns it into a (translated) label; the text
/// next to it is the message text, a caption, a file name or a sticker emoji.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MessageKind {
    #[default]
    Text,
    Photo,
    Video,
    Document,
    Sticker,
    Voice,
    Animation,
    Audio,
    VideoNote,
    /// The question is the text; the rest is `MessageRow::poll`.
    Poll,
    Other,
    /// Only for reply quotes: the message answered is gone.
    Deleted,
}

impl MessageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MessageKind::Text => "text",
            MessageKind::Photo => "photo",
            MessageKind::Video => "video",
            MessageKind::Document => "document",
            MessageKind::Sticker => "sticker",
            MessageKind::Voice => "voice",
            MessageKind::Animation => "animation",
            MessageKind::Audio => "audio",
            MessageKind::VideoNote => "videonote",
            MessageKind::Poll => "poll",
            MessageKind::Other => "other",
            MessageKind::Deleted => "deleted",
        }
    }
}

/// Where a TDLib file is: its size, how much is downloaded, and its local path
/// once it is complete. `id` 0 means "no file".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileState {
    pub id: i32,
    /// Size in bytes; an estimate while TDLib does not know it exactly, 0 if unknown.
    pub size: i64,
    pub downloaded: i64,
    pub downloading: bool,
    /// Absolute path, set once the file is completely downloaded.
    pub path: String,
}

impl FileState {
    fn of(file: &types::File) -> Self {
        let local = &file.local;
        FileState {
            id: file.id,
            size: if file.size > 0 { file.size } else { file.expected_size },
            downloaded: local.downloaded_size,
            downloading: local.is_downloading_active,
            path: if local.is_downloading_completed { local.path.clone() } else { String::new() },
        }
    }
}

/// A chat's or user's profile picture: the small (160 px) photo and a tiny
/// blurred preview to show until it is downloaded. Default: no picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Avatar {
    pub file: FileState,
    /// Base64 JPEG.
    pub mini: String,
}

impl Avatar {
    fn of(small: &types::File, mini: &Option<types::Minithumbnail>) -> Self {
        Avatar {
            file: FileState::of(small),
            mini: mini.as_ref().map(|m| m.data.clone()).unwrap_or_default(),
        }
    }
}

/// The media part of a message (photo, video, document, sticker...).
#[derive(Clone, Debug, Default)]
pub struct Media {
    /// The file itself: the photo at display size, the video, the document...
    pub file: FileState,
    /// A small preview image (video frame, document or sticker preview), if any.
    pub thumb: FileState,
    /// Tiny blurred JPEG preview, base64, shown until anything else is downloaded.
    pub mini: String,
    pub width: i32,
    pub height: i32,
    /// Seconds, for video and audio.
    pub duration: i32,
    pub file_name: String,
    /// TGS / WebM stickers: show `thumb`, the file itself is not an image.
    pub animated: bool,
    /// Videos without a sharp still (no cover, a small or missing thumbnail): the
    /// video, to take a frame from (`video_frame`).
    pub frame_source: Option<types::File>,
    /// Voice messages: loudness over time, 0 to 31 each.
    pub waveform: Vec<u8>,
    /// A TGS sticker: `file` is gzipped Lottie JSON (`lottie_json`).
    pub lottie: bool,
}

/// The Lottie animation in a downloaded TGS sticker, unpacked once into Lunar's
/// data folder; None when it cannot be read.
pub fn lottie_json(tgs: &str) -> Option<String> {
    use std::io::Read;
    let name = std::path::Path::new(tgs).file_stem()?.to_string_lossy().into_owned();
    let out = data_dir().join("lottie").join(format!("{name}.json"));
    if out.exists() {
        return Some(out.to_string_lossy().into_owned());
    }
    let mut json = Vec::new();
    flate2::read::GzDecoder::new(std::fs::File::open(tgs).ok()?).read_to_end(&mut json).ok()?;
    std::fs::create_dir_all(out.parent()?).ok()?;
    let tmp = out.with_extension("part");
    std::fs::write(&tmp, json).ok()?;
    std::fs::rename(&tmp, &out).ok()?;
    Some(out.to_string_lossy().into_owned())
}

/// Standard base64, as TDLib's JSON carries bytes.
fn base64_decode(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    };
    let mut out = Vec::new();
    let (mut bits, mut count) = (0u32, 0);
    for v in text.bytes().filter_map(value) {
        bits = bits << 6 | v as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Telegram packs a voice waveform as 5-bit values, low bits first.
fn unpack_waveform(packed: &[u8]) -> Vec<u8> {
    let count = packed.len() * 8 / 5;
    (0..count)
        .map(|i| {
            let bit = i * 5;
            let low = packed[bit / 8] as u16;
            let high = packed.get(bit / 8 + 1).copied().unwrap_or(0) as u16;
            ((low | high << 8) >> (bit % 8) & 31) as u8
        })
        .collect()
}

fn pack_waveform(values: &[u8]) -> Vec<u8> {
    let mut packed = vec![0u8; (values.len() * 5).div_ceil(8) + 1];
    for (i, &v) in values.iter().enumerate() {
        let bit = i * 5;
        let v = (v.min(31) as u16) << (bit % 8);
        packed[bit / 8] |= v as u8;
        packed[bit / 8 + 1] |= (v >> 8) as u8;
    }
    packed.truncate((values.len() * 5).div_ceil(8));
    packed
}

/// 100 loudness values of an audio file, by decoding it with ffmpeg.
async fn audio_waveform(path: &str) -> Vec<u8> {
    let output = tokio::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-ac", "1", "-ar", "8000", "-f", "s16le", "-"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .await;
    let Ok(output) = output else { return Vec::new() };
    let samples: Vec<i32> =
        output.stdout.chunks_exact(2).map(|b| (i16::from_le_bytes([b[0], b[1]]) as i32).abs()).collect();
    if samples.is_empty() {
        return Vec::new();
    }
    let bins = 100.min(samples.len());
    let peaks: Vec<i32> = samples.chunks(samples.len().div_ceil(bins)).map(|c| *c.iter().max().unwrap_or(&0)).collect();
    let loudest = (*peaks.iter().max().unwrap_or(&1)).max(1);
    peaks.iter().map(|&p| (p * 31 / loudest) as u8).collect()
}

/// One row of the chat list, already flattened for display.
#[derive(Clone, Debug)]
pub struct ChatRow {
    pub id: i64,
    pub title: String,
    /// Text of the last message on one line; see `MessageKind`.
    pub last_message: String,
    pub last_kind: MessageKind,
    /// Unix time of the last message, 0 if none.
    pub date: i64,
    pub unread_count: i32,
    /// No notifications: muted on its own or by its kind's default.
    pub is_muted: bool,
    pub avatar: Avatar,
    /// Where our last message is, if the last message is ours.
    pub last_status: LastStatus,
    /// Where the chat is: the main list, folders, the archive.
    pub positions: Vec<ListPosition>,
    pub is_channel: bool,
    /// Text typed but not sent, on one line; "" for none.
    pub draft: String,
    /// A secret (end-to-end encrypted) chat.
    pub is_secret: bool,
}

/// The main chat list.
pub const MAIN_LIST: i32 = 0;
/// The archive.
pub const ARCHIVE_LIST: i32 = -1;

/// A chat's place in one chat list: `MAIN_LIST`, `ARCHIVE_LIST` or a folder id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListPosition {
    pub list: i32,
    /// Larger comes first.
    pub order: i64,
    pub is_pinned: bool,
}

impl ChatRow {
    pub fn position(&self, list: i32) -> Option<&ListPosition> {
        self.positions.iter().find(|p| p.list == list)
    }
}

/// A chat folder, in the user's order.
#[derive(Clone, Debug)]
pub struct Folder {
    pub id: i32,
    pub name: String,
}

fn list_key(list: &ChatList) -> i32 {
    match list {
        ChatList::Main => MAIN_LIST,
        ChatList::Archive => ARCHIVE_LIST,
        ChatList::Folder(f) => f.chat_folder_id,
    }
}

fn chat_list(key: i32) -> ChatList {
    match key {
        MAIN_LIST => ChatList::Main,
        ARCHIVE_LIST => ChatList::Archive,
        id => ChatList::Folder(types::ChatListFolder { chat_folder_id: id }),
    }
}

/// What kind of chat is open, for what the composer offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatKind {
    #[default]
    Private,
    Group,
    Channel,
}

impl ChatKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::Group => "group",
            Self::Channel => "channel",
        }
    }
}

/// Why the user cannot write in a chat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Restriction {
    #[default]
    None,
    /// A channel where the user is not an admin who may post.
    ReadOnly,
    /// A group whose permissions (for everyone or for this user) forbid it.
    Restricted,
    /// Removed from the group or channel.
    Banned,
    /// Not a member, and the chat wants members only.
    NotMember,
    /// A secret chat the other side has not accepted yet.
    SecretPending,
    /// A secret chat that was closed: nothing more goes through it.
    SecretClosed,
}

impl Restriction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::ReadOnly => "readonly",
            Self::Restricted => "restricted",
            Self::Banned => "banned",
            Self::NotMember => "left",
            Self::SecretPending => "secret-pending",
            Self::SecretClosed => "secret-closed",
        }
    }
}

/// What the user may do in an open chat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChatAccess {
    pub kind: ChatKind,
    /// Text messages.
    pub can_send: bool,
    /// Photos, videos, files or music: what the attach button sends.
    pub can_send_media: bool,
    /// Not a member, and joining is possible.
    pub can_join: bool,
    pub restriction: Restriction,
    /// A group split into topics (`ChatHandle::load_topics`).
    pub is_forum: bool,
    /// End-to-end encrypted, on this device only.
    pub is_secret: bool,
}

fn can_send_media(p: &types::ChatPermissions) -> bool {
    p.can_send_photos || p.can_send_videos || p.can_send_documents || p.can_send_audios
}

/// Access in a group or channel, from the user's status there and the chat's
/// permissions for ordinary members. `join_to_send`: non-members cannot write
/// (false only for some discussion groups).
pub fn group_access(
    is_channel: bool,
    status: &ChatMemberStatus,
    permissions: &types::ChatPermissions,
    join_to_send: bool,
) -> ChatAccess {
    let kind = if is_channel { ChatKind::Channel } else { ChatKind::Group };
    let full = ChatAccess { kind, can_send: true, can_send_media: true, ..Default::default() };
    let read_only = ChatAccess { kind, restriction: Restriction::ReadOnly, ..Default::default() };
    let by_permissions = |p: &types::ChatPermissions| {
        let can_send = p.can_send_basic_messages;
        let media = can_send_media(p);
        ChatAccess {
            kind,
            can_send,
            can_send_media: media,
            restriction: if can_send || media { Restriction::None } else { Restriction::Restricted },
            ..Default::default()
        }
    };
    match status {
        ChatMemberStatus::Creator(c) if c.is_member => full,
        ChatMemberStatus::Administrator(a) if is_channel => {
            if a.rights.can_post_messages { full } else { read_only }
        }
        // Admins are not bound by the group's restrictions.
        ChatMemberStatus::Administrator(_) => full,
        ChatMemberStatus::Member(_) if is_channel => read_only,
        ChatMemberStatus::Member(_) => by_permissions(permissions),
        ChatMemberStatus::Restricted(r) if r.is_member || !join_to_send => {
            if is_channel { read_only } else { by_permissions(&r.permissions) }
        }
        ChatMemberStatus::Banned(_) => ChatAccess { kind, restriction: Restriction::Banned, ..Default::default() },
        // Left, a creator who left, or restricted and not a member.
        _ if !is_channel && !join_to_send => ChatAccess { can_join: true, ..by_permissions(permissions) },
        _ => ChatAccess { kind, can_join: true, restriction: Restriction::NotMember, ..Default::default() },
    }
}

/// Supergroup and channel chat ids are derived from the supergroup id, basic
/// group chat ids from the basic group id (TDLib's scheme).
fn supergroup_chat_id(supergroup_id: i64) -> i64 {
    -1_000_000_000_000 - supergroup_id
}

/// Secret chat ids map to chat ids like this (TDLib's scheme).
fn secret_chat_id(secret_chat_id: i32) -> i64 {
    -2_000_000_000_000 + secret_chat_id as i64
}

async fn chat_access(chat_id: i64, client_id: i32) -> Result<ChatAccess, types::Error> {
    let tdlib_rs::enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await?;
    Ok(match &chat.r#type {
        ChatType::Private(_) => ChatAccess {
            kind: ChatKind::Private,
            can_send: true,
            can_send_media: true,
            ..Default::default()
        },
        ChatType::Secret(t) => {
            use tdlib_rs::enums::SecretChatState as S;
            let tdlib_rs::enums::SecretChat::SecretChat(secret) = functions::get_secret_chat(t.secret_chat_id, client_id).await?;
            let restriction = match secret.state {
                S::Ready => Restriction::None,
                S::Pending => Restriction::SecretPending,
                S::Closed => Restriction::SecretClosed,
            };
            let open = restriction == Restriction::None;
            ChatAccess { kind: ChatKind::Private, can_send: open, can_send_media: open, restriction, is_secret: true, ..Default::default() }
        }
        ChatType::BasicGroup(g) => {
            let tdlib_rs::enums::BasicGroup::BasicGroup(group) =
                functions::get_basic_group(g.basic_group_id, client_id).await?;
            group_access(false, &group.status, &chat.permissions, true)
        }
        ChatType::Supergroup(g) => {
            let tdlib_rs::enums::Supergroup::Supergroup(group) =
                functions::get_supergroup(g.supergroup_id, client_id).await?;
            let access = group_access(group.is_channel, &group.status, &chat.permissions, group.join_to_send_messages);
            ChatAccess { is_forum: group.is_forum, ..access }
        }
    })
}

/// `me_id`: the account's user id, to tell Saved Messages apart.
async fn found_chat(shared: &Arc<Shared>, client_id: i32, chat_id: i64, me_id: i64) -> Option<FoundChat> {
    let tdlib_rs::enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await.ok()?;
    let mut found = FoundChat {
        chat_id,
        title: chat.title.clone(),
        avatar: chat_avatar(shared, client_id, &chat.photo),
        kind: "user",
        username: String::new(),
        member_count: 0,
    };
    match &chat.r#type {
        ChatType::Private(types::ChatTypePrivate { user_id }) | ChatType::Secret(types::ChatTypeSecret { user_id, .. }) => {
            if let Ok(User::User(user)) = functions::get_user(*user_id, client_id).await {
                found.username = first_username(&user.usernames);
                if matches!(user.r#type, tdlib_rs::enums::UserType::Bot(_)) {
                    found.kind = "bot";
                }
                if user.id == me_id {
                    found.kind = "saved";
                }
            }
        }
        ChatType::BasicGroup(g) => {
            found.kind = "group";
            if let Ok(tdlib_rs::enums::BasicGroup::BasicGroup(group)) =
                functions::get_basic_group(g.basic_group_id, client_id).await
            {
                found.member_count = group.member_count;
            }
        }
        ChatType::Supergroup(g) => {
            found.kind = if g.is_channel { "channel" } else { "group" };
            if let Ok(tdlib_rs::enums::Supergroup::Supergroup(group)) =
                functions::get_supergroup(g.supergroup_id, client_id).await
            {
                found.username = first_username(&group.usernames);
                found.member_count = group.member_count;
            }
        }
    }
    Some(found)
}

/// The account's chats (local, then the server's), public chats it is not in,
/// and messages across all chats. Each part is best effort: one failing does not
/// hide the others.
async fn search(shared: &Arc<Shared>, client_id: i32, query: String) -> Result<SearchResults, types::Error> {
    use tdlib_rs::enums::Chats;
    let mut results = SearchResults { query: query.clone(), ..Default::default() };
    let User::User(me) = functions::get_me(client_id).await?;
    let me_id = me.id;
    let mut seen: Vec<i64> = Vec::new();
    let mut own: Vec<i64> = Vec::new();
    if let Ok(Chats::Chats(local)) = functions::search_chats(query.clone(), 20, client_id).await {
        own.extend(local.chat_ids);
    }
    if let Ok(Chats::Chats(server)) = functions::search_chats_on_server(query.clone(), 20, client_id).await {
        own.extend(server.chat_ids);
    }
    for chat_id in own {
        if !seen.contains(&chat_id) {
            seen.push(chat_id);
            if let Some(chat) = found_chat(shared, client_id, chat_id, me_id).await {
                results.chats.push(chat);
            }
        }
    }
    // Public search wants at least a few characters.
    if query.chars().count() >= 3 {
        if let Ok(Chats::Chats(public)) = functions::search_public_chats(query.clone(), client_id).await {
            for chat_id in public.chat_ids {
                if !seen.contains(&chat_id) {
                    seen.push(chat_id);
                    if let Some(chat) = found_chat(shared, client_id, chat_id, me_id).await {
                        results.global.push(chat);
                    }
                }
            }
        }
    }
    if let Ok(FoundMessages::FoundMessages(found)) =
        functions::search_messages(Some(ChatList::Main), query, String::new(), 30, None, None, 0, 0, client_id).await
    {
        for message in found.messages {
            let (chat_title, avatar) = chat_title_avatar(shared, client_id, message.chat_id).await;
            results.messages.push(FoundMessage {
                chat_id: message.chat_id,
                message_id: message.id,
                chat_title,
                avatar,
                kind: content(&message.content).0,
                text: preview(&message),
                date: message.date as i64,
                topic: match &message.topic_id {
                    Some(tdlib_rs::enums::MessageTopic::Forum(f)) => f.forum_topic_id,
                    _ => 0,
                },
            });
        }
    }
    Ok(results)
}

fn user_name(user: &types::User) -> String {
    format!("{} {}", user.first_name, user.last_name).trim().to_owned()
}

fn first_username(usernames: &Option<types::Usernames>) -> String {
    usernames.as_ref().and_then(|u| u.active_usernames.first().cloned()).unwrap_or_default()
}

async fn user_info(user_id: i64, client_id: i32) -> Result<ChatInfo, types::Error> {
    use tdlib_rs::enums::UserType;
    let User::User(user) = functions::get_user(user_id, client_id).await?;
    let UserFullInfo::UserFullInfo(full) = functions::get_user_full_info(user_id, client_id).await?;
    let kind = match user.r#type {
        UserType::Bot(_) => "bot",
        UserType::Deleted => "deleted",
        _ => "user",
    };
    // The private chat may not exist yet; TDLib knows it once looked up.
    let chat_id = match functions::create_private_chat(user_id, true, client_id).await {
        Ok(tdlib_rs::enums::Chat::Chat(chat)) => chat.id,
        Err(_) => 0,
    };
    let birthdate = full
        .birthdate
        .map(|b| if b.year > 0 { format!("{:02}.{:02}.{}", b.day, b.month, b.year) } else { format!("{:02}.{:02}", b.day, b.month) })
        .unwrap_or_default();
    Ok(ChatInfo {
        kind,
        chat_id,
        user_id,
        title: user_name(&user),
        avatar: user.profile_photo.as_ref().map(|p| Avatar::of(&p.big, &p.minithumbnail)).unwrap_or_default(),
        presence: (kind != "bot").then(|| Presence::of(&user.status)),
        username: first_username(&user.usernames),
        phone: user.phone_number.clone(),
        about_html: full.bio.as_ref().map(formatted_html).unwrap_or_default(),
        about: full.bio.map(|b| b.text).unwrap_or_default(),
        birthdate,
        is_contact: user.is_contact,
        common_groups: full.group_in_common_count,
        ..Default::default()
    })
}

fn member_row(member: &types::ChatMember, user: &types::User) -> MemberRow {
    let mut row = MemberRow {
        user_id: user.id,
        name: user_name(user),
        avatar: user.profile_photo.as_ref().map(|p| Avatar::of(&p.small, &p.minithumbnail)).unwrap_or_default(),
        presence: Presence::of(&user.status),
        role: "member",
        title: String::new(),
        can_be_edited: false,
        rights: AdminRights::default(),
        permissions: Permissions::default(),
    };
    match &member.status {
        ChatMemberStatus::Creator(c) => {
            row.role = "owner";
            row.title = c.custom_title.clone();
            row.rights = AdminRights::ALL;
        }
        ChatMemberStatus::Administrator(a) => {
            row.role = "admin";
            row.title = a.custom_title.clone();
            row.can_be_edited = a.can_be_edited;
            row.rights = AdminRights::of(&a.rights);
        }
        ChatMemberStatus::Restricted(r) => {
            row.role = "restricted";
            row.permissions = Permissions::of(&r.permissions);
        }
        ChatMemberStatus::Banned(_) => row.role = "banned",
        ChatMemberStatus::Member(_) | ChatMemberStatus::Left => {}
    }
    row
}

/// Users only (bots included); chats posting as members are left out.
async fn member_rows(members: &[types::ChatMember], client_id: i32) -> Vec<MemberRow> {
    let mut rows = Vec::new();
    for member in members {
        let MessageSender::User(u) = &member.member_id else { continue };
        if let Ok(User::User(user)) = functions::get_user(u.user_id, client_id).await {
            rows.push(member_row(member, &user));
        }
    }
    // Owner, then admins, then the rest; online first within each.
    rows.sort_by_key(|m| (m.role != "owner", m.role != "admin", m.presence != Presence::Online));
    rows
}

/// What the account may manage, from its own status in the chat; None for
/// ordinary members.
fn manage_of(status: &ChatMemberStatus) -> Option<Manage> {
    match status {
        ChatMemberStatus::Creator(_) => Some(Manage { is_owner: true, rights: AdminRights::ALL, ..Default::default() }),
        ChatMemberStatus::Administrator(a) => Some(Manage { rights: AdminRights::of(&a.rights), ..Default::default() }),
        _ => None,
    }
}

/// One list of a group's or channel's members, matching `query` (by name).
async fn chat_members(chat_id: i64, filter: MemberFilter, query: &str, client_id: i32) -> Result<Vec<MemberRow>, types::Error> {
    let tdlib_rs::enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await?;
    let members = match &chat.r#type {
        ChatType::Supergroup(g) => {
            use tdlib_rs::enums::SupergroupMembersFilter as F;
            let query = query.to_string();
            let filter = match filter {
                MemberFilter::All if query.is_empty() => F::Recent,
                MemberFilter::All => F::Search(types::SupergroupMembersFilterSearch { query }),
                MemberFilter::Admins => F::Administrators,
                MemberFilter::Restricted => F::Restricted(types::SupergroupMembersFilterRestricted { query }),
                MemberFilter::Banned => F::Banned(types::SupergroupMembersFilterBanned { query }),
            };
            let tdlib_rs::enums::ChatMembers::ChatMembers(members) =
                functions::get_supergroup_members(g.supergroup_id, Some(filter), 0, 200, client_id).await?;
            members.members
        }
        ChatType::BasicGroup(g) => {
            let tdlib_rs::enums::BasicGroupFullInfo::BasicGroupFullInfo(full) =
                functions::get_basic_group_full_info(g.basic_group_id, client_id).await?;
            full.members
                .into_iter()
                .filter(|m| match filter {
                    MemberFilter::All => true,
                    MemberFilter::Admins => matches!(m.status, ChatMemberStatus::Creator(_) | ChatMemberStatus::Administrator(_)),
                    MemberFilter::Restricted | MemberFilter::Banned => false,
                })
                .collect()
        }
        _ => Vec::new(),
    };
    let mut rows = member_rows(&members, client_id).await;
    // Basic groups (and the admin list) are not searched by Telegram.
    if !query.is_empty() {
        let query = query.to_lowercase();
        rows.retain(|m| m.name.to_lowercase().contains(&query));
    }
    Ok(rows)
}

/// Carries out one `ManageAction`.
async fn manage_chat(chat_id: i64, action: ManageAction, client_id: i32) -> Result<(), types::Error> {
    let user = |id: i64| MessageSender::User(types::MessageSenderUser { user_id: id });
    let tdlib_rs::enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await?;
    let supergroup_id = match &chat.r#type {
        ChatType::Supergroup(g) => Some(g.supergroup_id),
        _ => None,
    };
    let no_supergroup = || types::Error { code: 400, message: "CHAT_NOT_MODIFIED".into() };
    let set_status = |id: i64, status: ChatMemberStatus| functions::set_chat_member_status(chat_id, user(id), status, client_id);
    match action {
        ManageAction::Title(title) => functions::set_chat_title(chat_id, title, client_id).await,
        ManageAction::Description(text) => functions::set_chat_description(chat_id, text, client_id).await,
        ManageAction::Photo(path) => {
            let photo = tdlib_rs::enums::InputChatPhoto::Static(types::InputChatPhotoStatic {
                photo: tdlib_rs::enums::InputFile::Local(types::InputFileLocal { path }),
            });
            functions::set_chat_photo(chat_id, Some(photo), client_id).await
        }
        ManageAction::DeletePhoto => functions::set_chat_photo(chat_id, None, client_id).await,
        ManageAction::Username(name) => {
            functions::set_supergroup_username(supergroup_id.ok_or_else(no_supergroup)?, name, client_id).await
        }
        ManageAction::Permissions(permissions) => {
            let topics = chat.permissions.can_create_topics;
            functions::set_chat_permissions(chat_id, permissions.to_td(topics), client_id).await
        }
        ManageAction::SlowMode(seconds) => functions::set_chat_slow_mode_delay(chat_id, seconds, client_id).await,
        ManageAction::SignMessages(sign) => {
            functions::toggle_supergroup_sign_messages(supergroup_id.ok_or_else(no_supergroup)?, sign, false, client_id).await
        }
        ManageAction::AllHistory(all) => {
            functions::toggle_supergroup_is_all_history_available(supergroup_id.ok_or_else(no_supergroup)?, all, client_id).await
        }
        ManageAction::AddMembers(ids) => {
            let mut failed = 0;
            if supergroup_id.is_some() {
                let tdlib_rs::enums::FailedToAddMembers::FailedToAddMembers(f) =
                    functions::add_chat_members(chat_id, ids, client_id).await?;
                failed += f.failed_to_add_members.len();
            } else {
                for id in ids {
                    // Basic groups: new members see the last 100 messages.
                    let tdlib_rs::enums::FailedToAddMembers::FailedToAddMembers(f) =
                        functions::add_chat_member(chat_id, id, 100, client_id).await?;
                    failed += f.failed_to_add_members.len();
                }
            }
            // Their privacy settings keep them out: they can be sent a link instead.
            if failed > 0 {
                return Err(types::Error { code: 403, message: "USER_PRIVACY_RESTRICTED".into() });
            }
            Ok(())
        }
        ManageAction::Promote { user_id, rights, title } => {
            let status = ChatMemberStatus::Administrator(types::ChatMemberStatusAdministrator {
                custom_title: title,
                can_be_edited: true,
                rights: rights.to_td(),
            });
            set_status(user_id, status).await
        }
        ManageAction::Demote(id) | ManageAction::Unrestrict(id) => {
            set_status(id, ChatMemberStatus::Member(types::ChatMemberStatusMember { member_until_date: 0 })).await
        }
        ManageAction::Restrict { user_id, permissions } => {
            let status = ChatMemberStatus::Restricted(types::ChatMemberStatusRestricted {
                is_member: true,
                restricted_until_date: 0,
                permissions: permissions.to_td(chat.permissions.can_create_topics),
            });
            set_status(user_id, status).await
        }
        ManageAction::Remove(id) => functions::ban_chat_member(chat_id, user(id), 0, false, client_id).await,
        ManageAction::Unban(id) => set_status(id, ChatMemberStatus::Left).await,
        ManageAction::ResetLink => functions::replace_primary_chat_invite_link(chat_id, client_id).await.map(|_| ()),
        ManageAction::Delete => functions::delete_chat(chat_id, client_id).await,
    }
}

/// A chat's profile; a user's when `user_id` is set (or the chat is private).
async fn chat_info(chat_id: i64, user_id: i64, client_id: i32) -> Result<ChatInfo, types::Error> {
    if user_id != 0 {
        return user_info(user_id, client_id).await;
    }
    let tdlib_rs::enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await?;
    let avatar = chat.photo.as_ref().map(|p| Avatar::of(&p.big, &p.minithumbnail)).unwrap_or_default();
    let mut info = ChatInfo { chat_id, title: chat.title.clone(), avatar, ..Default::default() };
    match &chat.r#type {
        ChatType::Private(p) => return user_info(p.user_id, client_id).await,
        ChatType::Secret(p) => return user_info(p.user_id, client_id).await,
        ChatType::BasicGroup(g) => {
            let tdlib_rs::enums::BasicGroup::BasicGroup(group) = functions::get_basic_group(g.basic_group_id, client_id).await?;
            let tdlib_rs::enums::BasicGroupFullInfo::BasicGroupFullInfo(full) =
                functions::get_basic_group_full_info(g.basic_group_id, client_id).await?;
            info.manage = manage_of(&group.status).map(|mut manage| {
                manage.is_basic = true;
                manage.permissions = Permissions::of(&chat.permissions);
                manage.admin_count = full
                    .members
                    .iter()
                    .filter(|m| matches!(m.status, ChatMemberStatus::Creator(_) | ChatMemberStatus::Administrator(_)))
                    .count() as i32;
                manage
            });
            info.kind = "group";
            info.member_count = full.members.len() as i32;
            info.about = full.description;
            info.invite_link = full.invite_link.map(|l| l.invite_link).unwrap_or_default();
            info.members = member_rows(&full.members, client_id).await;
        }
        ChatType::Supergroup(g) => {
            let tdlib_rs::enums::Supergroup::Supergroup(group) =
                functions::get_supergroup(g.supergroup_id, client_id).await?;
            let tdlib_rs::enums::SupergroupFullInfo::SupergroupFullInfo(full) =
                functions::get_supergroup_full_info(g.supergroup_id, client_id).await?;
            info.kind = if group.is_channel { "channel" } else { "group" };
            info.manage = manage_of(&group.status).map(|mut manage| {
                manage.permissions = Permissions::of(&chat.permissions);
                manage.slow_mode = full.slow_mode_delay;
                manage.sign_messages = group.sign_messages;
                manage.all_history = full.is_all_history_available;
                manage.admin_count = full.administrator_count;
                manage.restricted_count = full.restricted_count;
                manage.banned_count = full.banned_count;
                manage
            });
            info.member_count = full.member_count.max(group.member_count);
            info.username = first_username(&group.usernames);
            info.about = full.description;
            info.invite_link = full.invite_link.map(|l| l.invite_link).unwrap_or_default();
            if !group.is_channel && full.can_get_members {
                let tdlib_rs::enums::ChatMembers::ChatMembers(members) =
                    functions::get_supergroup_members(g.supergroup_id, None, 0, 200, client_id).await?;
                info.members = member_rows(&members.members, client_id).await;
            }
        }
    }
    Ok(info)
}

/// Recomputes access for an open chat after its permissions or the user's status changed.
fn refresh_access(shared: &Arc<Shared>, client_id: i32, chat_id: i64) {
    let Some(listener) = shared.listener(chat_id) else { return };
    tokio::spawn(async move {
        if let Ok(access) = chat_access(chat_id, client_id).await {
            listener(ChatEvent::Access(access));
        }
    });
}

/// The logged-in user, for the profile page.
#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub user_id: i64,
    pub first_name: String,
    pub last_name: String,
    /// Without "@"; "" if none.
    pub username: String,
    /// Digits only, as Telegram stores it.
    pub phone: String,
    pub bio: String,
    pub avatar: Avatar,
}

/// When a user was last seen, as far as their privacy settings tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Online,
    /// Unix time.
    Offline(i64),
    Recently,
    LastWeek,
    LastMonth,
    Unknown,
}

impl Presence {
    fn of(status: &UserStatus) -> Self {
        match status {
            UserStatus::Online(_) => Presence::Online,
            UserStatus::Offline(o) => Presence::Offline(o.was_online as i64),
            UserStatus::Recently(_) => Presence::Recently,
            UserStatus::LastWeek(_) => Presence::LastWeek,
            UserStatus::LastMonth(_) => Presence::LastMonth,
            UserStatus::Empty => Presence::Unknown,
        }
    }

    /// ("online" | "offline" | "recently" | "lastweek" | "lastmonth" | "unknown", unix time).
    pub fn parts(self) -> (&'static str, i64) {
        match self {
            Presence::Online => ("online", 0),
            Presence::Offline(at) => ("offline", at),
            Presence::Recently => ("recently", 0),
            Presence::LastWeek => ("lastweek", 0),
            Presence::LastMonth => ("lastmonth", 0),
            Presence::Unknown => ("unknown", 0),
        }
    }
}

/// What members of a group may do: the group's defaults, or one restricted
/// member's. Named by `PERMISSION_KEYS`, in that order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Permissions(pub [bool; 13]);

/// Names of `Permissions`, for the UI.
pub const PERMISSION_KEYS: [&str; 13] = [
    "messages", "photos", "videos", "files", "music", "voice", "videoNotes", "stickers", "polls", "links",
    "invite", "pin", "changeInfo",
];

impl Permissions {
    fn of(p: &types::ChatPermissions) -> Self {
        Permissions([
            p.can_send_basic_messages, p.can_send_photos, p.can_send_videos, p.can_send_documents, p.can_send_audios,
            p.can_send_voice_notes, p.can_send_video_notes, p.can_send_other_messages, p.can_send_polls,
            p.can_add_link_previews, p.can_invite_users, p.can_pin_messages, p.can_change_info,
        ])
    }

    fn to_td(self, topics: bool) -> types::ChatPermissions {
        let [messages, photos, videos, files, music, voice, video_notes, stickers, polls, links, invite, pin, change_info] = self.0;
        types::ChatPermissions {
            can_send_basic_messages: messages,
            can_send_audios: music,
            can_send_documents: files,
            can_send_photos: photos,
            can_send_videos: videos,
            can_send_video_notes: video_notes,
            can_send_voice_notes: voice,
            can_send_polls: polls,
            can_send_other_messages: stickers,
            can_add_link_previews: links,
            can_change_info: change_info,
            can_invite_users: invite,
            can_pin_messages: pin,
            can_create_topics: topics,
        }
    }
}

/// What an administrator may do. Named by `ADMIN_RIGHT_KEYS`, in that order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AdminRights(pub [bool; 13]);

/// Names of `AdminRights`, for the UI. Channels use "post" and "edit", groups
/// "restrict", "pin" and "anonymous".
pub const ADMIN_RIGHT_KEYS: [&str; 13] = [
    "changeInfo", "post", "edit", "delete", "restrict", "invite", "pin", "videoChats", "postStories",
    "editStories", "deleteStories", "promote", "anonymous",
];

impl AdminRights {
    const ALL: AdminRights = AdminRights([true; 13]);

    fn of(r: &types::ChatAdministratorRights) -> Self {
        AdminRights([
            r.can_change_info, r.can_post_messages, r.can_edit_messages, r.can_delete_messages, r.can_restrict_members,
            r.can_invite_users, r.can_pin_messages, r.can_manage_video_chats, r.can_post_stories, r.can_edit_stories,
            r.can_delete_stories, r.can_promote_members, r.is_anonymous,
        ])
    }

    fn to_td(self) -> types::ChatAdministratorRights {
        let [change_info, post, edit, delete, restrict, invite, pin, video_chats, post_stories, edit_stories, delete_stories, promote, anonymous] =
            self.0;
        types::ChatAdministratorRights {
            can_manage_chat: true,
            can_change_info: change_info,
            can_post_messages: post,
            can_edit_messages: edit,
            can_delete_messages: delete,
            can_invite_users: invite,
            can_restrict_members: restrict,
            can_pin_messages: pin,
            can_manage_topics: pin,
            can_promote_members: promote,
            can_manage_video_chats: video_chats,
            can_post_stories: post_stories,
            can_edit_stories: edit_stories,
            can_delete_stories: delete_stories,
            can_manage_direct_messages: post,
            is_anonymous: anonymous,
        }
    }

    pub fn get(self, key: &str) -> bool {
        ADMIN_RIGHT_KEYS.iter().position(|k| *k == key).is_some_and(|i| self.0[i])
    }
}

/// What the account may change in a group or channel it owns or administers.
#[derive(Clone, Debug, Default)]
pub struct Manage {
    pub is_owner: bool,
    /// The account's own rights (all of them for the owner).
    pub rights: AdminRights,
    /// A basic group: no removed list, slow mode or public link.
    pub is_basic: bool,
    /// Groups: what members may do unless restricted.
    pub permissions: Permissions,
    /// Seconds between one member's messages; 0: off. Supergroups.
    pub slow_mode: i32,
    /// Channels: posts show their author.
    pub sign_messages: bool,
    /// Supergroups: new members see earlier messages.
    pub all_history: bool,
    pub admin_count: i32,
    pub restricted_count: i32,
    pub banned_count: i32,
}

/// Lists of a group's or channel's members, for `Command::LoadMembers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberFilter {
    All,
    Admins,
    Restricted,
    Banned,
}

/// One change to a group or channel; see `Command::Manage`.
#[derive(Clone, Debug)]
pub enum ManageAction {
    Title(String),
    Description(String),
    /// A local picture becomes the chat photo.
    Photo(String),
    DeletePhoto,
    /// The public link (supergroups and channels); "" makes it private.
    Username(String),
    Permissions(Permissions),
    SlowMode(i32),
    SignMessages(bool),
    AllHistory(bool),
    AddMembers(Vec<i64>),
    Promote { user_id: i64, rights: AdminRights, title: String },
    Demote(i64),
    Restrict { user_id: i64, permissions: Permissions },
    Unrestrict(i64),
    /// Out of the group, and kept out until unbanned.
    Remove(i64),
    Unban(i64),
    /// A new primary invite link; the old one stops working.
    ResetLink,
    /// The whole group or channel, for everyone (owner only).
    Delete,
}

/// Details of a user, group or channel for its profile window.
#[derive(Clone, Debug, Default)]
pub struct ChatInfo {
    /// "user", "bot", "group", "channel" or "deleted".
    pub kind: &'static str,
    /// The chat; for a user, their private chat if it exists (else 0).
    pub chat_id: i64,
    /// For users and bots.
    pub user_id: i64,
    pub title: String,
    pub avatar: Avatar,
    /// Users: online status.
    pub presence: Option<Presence>,
    /// Groups: members; channels: subscribers.
    pub member_count: i32,
    pub username: String,
    /// Digits, if the user lets the account see it.
    pub phone: String,
    /// Bio or description, as Qt rich text (links work).
    pub about_html: String,
    pub about: String,
    /// "day.month" or "day.month.year"; "" if hidden.
    pub birthdate: String,
    /// An invite link the account may share; "" if none.
    pub invite_link: String,
    pub is_contact: bool,
    pub common_groups: i32,
    /// Groups: the first members (admins first); empty for channels.
    pub members: Vec<MemberRow>,
    /// Set when the account owns or administers the group or channel.
    pub manage: Option<Manage>,
}

/// Kinds of downloaded files, as the storage page groups them.
pub const STORAGE_CATEGORIES: [(&str, &[FileType]); 9] = [
    ("photo", &[FileType::Photo, FileType::PhotoStory, FileType::SelfDestructingPhoto]),
    ("video", &[FileType::Video, FileType::VideoStory, FileType::SelfDestructingVideo]),
    ("videonote", &[FileType::VideoNote, FileType::SelfDestructingVideoNote]),
    ("voice", &[FileType::VoiceNote, FileType::SelfDestructingVoiceNote]),
    ("audio", &[FileType::Audio, FileType::NotificationSound]),
    ("document", &[FileType::Document, FileType::Secure]),
    ("sticker", &[FileType::Sticker, FileType::Animation]),
    ("avatar", &[FileType::ProfilePhoto]),
    (
        "other",
        &[FileType::Thumbnail, FileType::Wallpaper, FileType::Secret, FileType::SecretThumbnail, FileType::Unknown, FileType::None],
    ),
];

fn storage_category(file_type: &FileType) -> &'static str {
    STORAGE_CATEGORIES.iter().find(|(_, types)| types.contains(file_type)).map_or("other", |(name, _)| name)
}

/// Bytes and files of one kind.
#[derive(Clone, Debug, Default)]
pub struct StorageUse {
    pub category: &'static str,
    pub size: i64,
    pub count: i32,
}

/// A chat whose downloads take space.
#[derive(Clone, Debug)]
pub struct StorageChat {
    pub chat_id: i64,
    pub title: String,
    pub avatar: Avatar,
    pub size: i64,
    pub count: i32,
}

/// What Lunar keeps on disk.
#[derive(Clone, Debug, Default)]
pub struct StorageInfo {
    /// Downloaded files, by kind, in `STORAGE_CATEGORIES` order (empty ones left out).
    pub by_category: Vec<StorageUse>,
    /// The biggest chats first; files not tied to a chat are left out.
    pub chats: Vec<StorageChat>,
    /// TDLib's database of messages and chats (kept to start fast and work offline).
    pub database: i64,
    /// Lunar's own caches: custom emoji and video frames.
    pub own_cache: i64,
}

/// Two-step verification as the settings page shows it.
#[derive(Clone, Debug, Default)]
pub struct TwoStep {
    pub has_password: bool,
    pub hint: String,
    pub has_recovery_email: bool,
    /// A new recovery address waiting for its mailed code (pattern), else "".
    pub pending_email: String,
    /// Length of that code, 0 if unknown.
    pub code_length: i32,
}

async fn two_step(command: Command, client_id: i32) -> Result<TwoStep, types::Error> {
    use tdlib_rs::enums::PasswordState;
    let state = match command {
        Command::SetPassword { old, new, hint, email } => {
            let set_email = email.is_some();
            functions::set_password(old, new, hint, set_email, email.unwrap_or_default(), client_id).await?
        }
        Command::SetRecoveryEmail { password, email } => {
            functions::set_recovery_email_address(password, email, client_id).await?
        }
        Command::CheckRecoveryCode(code) => functions::check_recovery_email_address_code(code, client_id).await?,
        Command::ResendRecoveryCode => functions::resend_recovery_email_address_code(client_id).await?,
        Command::CancelRecoveryEmail => functions::cancel_recovery_email_address_verification(client_id).await?,
        _ => functions::get_password_state(client_id).await?,
    };
    let PasswordState::PasswordState(state) = state;
    let pending = state.recovery_email_address_code_info.as_ref();
    Ok(TwoStep {
        has_password: state.has_password,
        hint: state.password_hint,
        has_recovery_email: state.has_recovery_email_address,
        pending_email: pending.map(|c| c.email_address_pattern.clone()).unwrap_or_default(),
        code_length: pending.map_or(0, |c| c.length),
    })
}

/// A chat found by search.
#[derive(Clone, Debug)]
pub struct FoundChat {
    pub chat_id: i64,
    pub title: String,
    pub avatar: Avatar,
    /// "user", "bot", "group", "channel" or "saved".
    pub kind: &'static str,
    pub username: String,
    /// Groups and channels; 0 when unknown.
    pub member_count: i32,
}

/// A message found by search.
#[derive(Clone, Debug)]
pub struct FoundMessage {
    pub chat_id: i64,
    pub message_id: i64,
    pub chat_title: String,
    pub avatar: Avatar,
    pub kind: MessageKind,
    pub text: String,
    pub date: i64,
    /// The forum topic it is in; 0 outside forums.
    pub topic: i32,
}

/// What search found for one query.
#[derive(Clone, Debug, Default)]
pub struct SearchResults {
    pub query: String,
    /// The account's own chats.
    pub chats: Vec<FoundChat>,
    /// Public chats, channels and people the account has not joined.
    pub global: Vec<FoundChat>,
    pub messages: Vec<FoundMessage>,
}

async fn storage(shared: &Arc<Shared>, client_id: i32) -> Result<StorageInfo, types::Error> {
    use tdlib_rs::enums::{StorageStatistics, StorageStatisticsFast};
    let StorageStatistics::StorageStatistics(stats) = functions::get_storage_statistics(30, client_id).await?;
    let StorageStatisticsFast::StorageStatisticsFast(fast) = functions::get_storage_statistics_fast(client_id).await?;
    let mut info = StorageInfo {
        database: fast.database_size + fast.language_pack_database_size + fast.log_size,
        own_cache: own_cache_size(),
        ..Default::default()
    };
    let mut by_category: Vec<StorageUse> =
        STORAGE_CATEGORIES.iter().map(|(name, _)| StorageUse { category: name, ..Default::default() }).collect();
    for chat in &stats.by_chat {
        for part in &chat.by_file_type {
            let category = storage_category(&part.file_type);
            if let Some(entry) = by_category.iter_mut().find(|e| e.category == category) {
                entry.size += part.size;
                entry.count += part.count;
            }
        }
        // Chat 0 holds files that belong to no chat (stickers, avatars...).
        if chat.chat_id != 0 && chat.size > 0 {
            let (title, avatar) = chat_title_avatar(shared, client_id, chat.chat_id).await;
            info.chats.push(StorageChat { chat_id: chat.chat_id, title, avatar, size: chat.size, count: chat.count });
        }
    }
    info.by_category = by_category.into_iter().filter(|e| e.size > 0).collect();
    info.chats.sort_by(|a, b| b.size.cmp(&a.size));
    Ok(info)
}

/// Lunar's cache folders (not TDLib's): converted custom emoji, video frames,
/// the picker's small animations.
fn own_cache_dirs() -> [PathBuf; 3] {
    [data_dir().join("emoji"), data_dir().join("frames"), data_dir().join("picker")]
}

fn own_cache_size() -> i64 {
    own_cache_dirs()
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .filter_map(|entry| entry.ok()?.metadata().ok())
        .filter(|meta| meta.is_file())
        .map(|meta| meta.len() as i64)
        .sum()
}

/// Empties Lunar's own caches; open chats show emoji fallbacks and thumbnails
/// until they are made again.
fn clear_own_caches() {
    for dir in own_cache_dirs() {
        let _ = std::fs::remove_dir_all(dir);
    }
    custom_emoji_store().lock().unwrap().clear();
    frame_store().lock().unwrap().clear();
}

/// A member in a group's profile.
#[derive(Clone, Debug)]
pub struct MemberRow {
    pub user_id: i64,
    pub name: String,
    pub avatar: Avatar,
    pub presence: Presence,
    /// "owner", "admin", "member", "restricted" or "banned".
    pub role: &'static str,
    /// An admin's custom title, if any.
    pub title: String,
    /// Admins: whether the account may change their rights.
    pub can_be_edited: bool,
    /// Admins: what they may do.
    pub rights: AdminRights,
    /// Restricted members: what they may still do.
    pub permissions: Permissions,
}

#[derive(Clone, Debug)]
pub struct Contact {
    pub user_id: i64,
    pub name: String,
    pub username: String,
    pub presence: Presence,
    pub avatar: Avatar,
}

/// One call from the call log (a call message in a private chat).
#[derive(Clone, Debug)]
pub struct CallRow {
    pub message_id: i64,
    pub chat_id: i64,
    pub title: String,
    pub avatar: Avatar,
    pub outgoing: bool,
    pub video: bool,
    /// Never picked up: missed (incoming) or not answered / declined (outgoing).
    pub missed: bool,
    /// Seconds; 0 if it never connected.
    pub duration: i32,
    pub date: i64,
}

/// Telegram's default notification settings for one kind of chat.
#[derive(Clone, Copy, Debug, Default)]
pub struct NotifyScope {
    pub muted: bool,
    pub show_preview: bool,
}

/// A chat whose notification settings differ from its kind's default.
#[derive(Clone, Debug)]
pub struct NotifyException {
    pub chat_id: i64,
    pub title: String,
    pub avatar: Avatar,
    pub muted: bool,
}

/// Kinds of chats with their own default notification settings.
pub const NOTIFY_SCOPES: [&str; 3] = ["private", "group", "channel"];

/// Who may do something under one of `PRIVACY_SETTINGS`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrivacyLevel {
    #[default]
    Everybody = 0,
    Contacts = 1,
    Nobody = 2,
}

impl PrivacyLevel {
    pub fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::Everybody),
            1 => Some(Self::Contacts),
            2 => Some(Self::Nobody),
            _ => None,
        }
    }
}

/// One privacy setting as Telegram's apps show it: a base level plus exceptions
/// (users and groups always or never allowed, set in other apps and kept as is).
#[derive(Clone, Copy, Debug, Default)]
pub struct PrivacyRow {
    pub level: PrivacyLevel,
    /// Users and groups always allowed.
    pub allowed: i32,
    /// Users and groups never allowed.
    pub restricted: i32,
}

/// Privacy settings Lunar shows, in this order.
pub const PRIVACY_SETTINGS: [&str; 8] =
    ["phone", "status", "photo", "bio", "birthdate", "forwards", "calls", "invites"];

/// A user or chat in the block list.
#[derive(Clone, Debug)]
pub struct BlockedRow {
    /// A user id, or a chat id when `is_user` is false.
    pub id: i64,
    pub is_user: bool,
    pub name: String,
    pub username: String,
    pub avatar: Avatar,
}

/// A device logged in to the account.
#[derive(Clone, Debug)]
pub struct SessionRow {
    pub id: i64,
    pub current: bool,
    pub app: String,
    pub device: String,
    pub platform: String,
    pub location: String,
    pub last_active: i64,
}

/// The state of a chat's last message when we sent it (checkmarks in the list).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LastStatus {
    /// Not ours, or no last message.
    #[default]
    None = 0,
    Sent = 1,
    /// The other side read it.
    Read = 2,
    Sending = 3,
    Failed = 4,
}

/// A new message TDLib wants the user told about. TDLib already applied the
/// user's notification settings (muted chats, per-type defaults, exceptions).
#[derive(Clone, Debug)]
pub struct MessageNotice {
    /// TDLib's notification id; `Event::NoticesRemoved` refers to it.
    pub id: i32,
    pub chat_id: i64,
    pub chat_title: String,
    pub chat_avatar: Avatar,
    /// Who wrote it, in groups; "" in private chats and channels.
    pub sender_name: String,
    pub kind: MessageKind,
    pub text: String,
    /// The chat's settings allow showing the text.
    pub show_preview: bool,
    /// Without sound.
    pub silent: bool,
}

pub enum Event {
    Auth(AuthStep),
    /// Where the login code was mailed (a pattern) and how long it is.
    EmailCodeSent { email: String, length: i32 },
    /// The password step's hint and the recovery address pattern ("" if none).
    PasswordInfo { hint: String, recovery_email: String },
    /// The recovery code went to this address (a pattern like a***@g***.com).
    RecoveryCodeSent(String),
    TwoStep(TwoStep),
    /// A two-step verification change failed (a TDLib error code, e.g. PASSWORD_HASH_INVALID).
    TwoStepError(String),
    /// A TDLib error code from `SaveProfile` / `SetProfilePhoto`.
    ProfileError(String),
    /// A TDLib error code, or NOT_ON_TELEGRAM, from adding a contact.
    ContactError(String),
    /// The tg://login link to show as a QR code; TDLib renews it every ~30 s.
    QrLink(String),
    /// Calling code of the country TDLib places the user in by IP, e.g. "380".
    CallingCode(String),
    /// Answer to `Command::OpenSavedMessages`: the chat with oneself.
    SavedMessages(i64),
    Error(String),
    /// Insert or update a chat in the main list.
    ChatUpserted(ChatRow),
    /// The chat left the main list (archived, deleted, left).
    ChatRemoved(i64),
    /// Show a notification.
    Notice(MessageNotice),
    Profile(Profile),
    /// The contact list, sorted by name.
    Contacts(Vec<Contact>),
    /// Recent calls, newest first.
    Calls(Vec<CallRow>),
    /// One per `NOTIFY_SCOPES` entry.
    NotifySettings(Vec<NotifyScope>),
    NotifyExceptions(Vec<NotifyException>),
    /// The user's chat folders changed.
    Folders(Vec<Folder>),
    /// Chats with unread messages in one list (`ListPosition::list`).
    ListUnread { list: i32, count: i32 },
    Sessions(Vec<SessionRow>),
    /// One per `PRIVACY_SETTINGS` entry.
    Privacy(Vec<PrivacyRow>),
    ChatInfo(ChatInfo),
    /// After `Command::LoadMembers`.
    Members { chat_id: i64, filter: MemberFilter, members: Vec<MemberRow> },
    /// A `Command::Manage` failed: a TDLib error code (CHAT_ADMIN_REQUIRED...).
    ManageError(String),
    /// The group or channel was deleted (`ManageAction::Delete`).
    ChatDeleted(i64),
    Search(SearchResults),
    /// A link Lunar cannot show itself: for the system browser.
    OpenExternally(String),
    Blocked(Vec<BlockedRow>),
    Storage(StorageInfo),
    /// Answer to `Command::OpenUserChat`: the private chat, ready to open.
    ChatReady { chat_id: i64, title: String, avatar: Avatar },
    /// A file finished downloading (pages showing avatars pick it up).
    FileReady(FileState),
    /// Unread messages in the main list, muted chats left out (the tray shows it).
    UnreadCount(i32),
    /// These notifications are stale (read here or on another device): take them down.
    NoticesRemoved(Vec<i32>),
}

pub enum Command {
    Phone(String),
    Code(String),
    Password(String),
    /// The address for login codes, at `AuthStep::Email`.
    Email(String),
    /// The code mailed there, at `AuthStep::EmailCode`.
    EmailCode(String),
    /// Forgot the cloud password at login: Telegram mails a code to the recovery
    /// address; answered by `Event::RecoveryCodeSent`.
    RequestPasswordRecovery,
    /// Log in with the mailed code and set a new password ("" removes it).
    RecoverPassword { code: String, new_password: String, hint: String },
    /// Two-step verification settings; answered by `Event::TwoStep`.
    LoadTwoStep,
    /// Sets, changes (`old` is the current password) or removes (`new` "") the
    /// cloud password; `email` Some sets the recovery address too.
    SetPassword { old: String, new: String, hint: String, email: Option<String> },
    /// A new recovery address; Telegram mails it a code (`CheckRecoveryCode`).
    SetRecoveryEmail { password: String, email: String },
    CheckRecoveryCode(String),
    ResendRecoveryCode,
    CancelRecoveryEmail,
    /// Log in by scanning a QR code from another device instead of a phone number.
    RequestQr,
    /// The next page of a chat list (`MAIN_LIST`, `ARCHIVE_LIST` or a folder id).
    LoadMoreChats(i32),
    /// Fetch a chat picture the list shows but has no file for yet (a retry: the
    /// first download starts on its own).
    DownloadAvatar(i32),
    /// Find (or create) the chat with oneself; answered by `Event::SavedMessages`.
    OpenSavedMessages,
    /// Answered by `Event::Profile`.
    LoadProfile,
    /// Answered by `Event::Contacts`.
    LoadContacts,
    /// Answered by `Event::Calls`.
    LoadCalls,
    /// Answered by `Event::NotifySettings`.
    LoadNotifySettings,
    /// Change the defaults for one of `NOTIFY_SCOPES`; answered by `Event::NotifySettings`.
    SetNotifyScope { scope: usize, muted: bool, show_preview: bool },
    /// Send text to a chat that need not be open (a reply from a notification).
    SendMessage { chat_id: i64, text: String },
    /// Forward messages of one chat to another, after `comment` (markdown) when
    /// it is not empty, as Telegram's apps do.
    Forward { from_chat_id: i64, message_ids: Vec<i64>, to_chat_id: i64, comment: String },
    /// Mute or unmute one chat, overriding its kind's default.
    SetChatMuted { chat_id: i64, muted: bool },
    /// Make a chat follow the defaults again; answered by `Event::NotifyExceptions`.
    ResetChatNotify(i64),
    /// Chats with their own notification settings; answered by `Event::NotifyExceptions`.
    LoadNotifyExceptions,
    /// Answered by `Event::Sessions`.
    LoadSessions,
    /// Log another device out; answered by `Event::Sessions`.
    TerminateSession(i64),
    /// Answered by `Event::Privacy`.
    LoadPrivacy,
    /// Change the base level of one of `PRIVACY_SETTINGS`, keeping its exceptions;
    /// answered by `Event::Privacy`.
    SetPrivacy { setting: usize, level: PrivacyLevel },
    /// Answered by `Event::Blocked`.
    LoadBlocked,
    /// What Lunar keeps on disk; answered by `Event::Storage`.
    LoadStorage,
    /// Deletes downloaded files of one of `STORAGE_CATEGORIES` ("" for all, with
    /// Lunar's own caches), from one chat or all (0); answered by `Event::Storage`.
    ClearStorage { category: String, chat_id: i64 },
    /// Deletes files not opened for `keep_days` days (0: keep) and the oldest ones
    /// past `max_bytes` (0: no limit). Quiet; run at start and now and then.
    TrimStorage { keep_days: i32, max_bytes: i64 },
    /// Keep deleted messages readable (`kept`); off deletes what was kept.
    KeepDeleted(bool),
    /// Chats, public chats and messages matching the text; answered by `Event::Search`.
    Search(String),
    /// A chat's profile, or a user's when `user_id` is not 0; answered by `Event::ChatInfo`.
    LoadChatInfo { chat_id: i64, user_id: i64 },
    /// One list of a group's or channel's members; answered by `Event::Members`.
    LoadMembers { chat_id: i64, filter: MemberFilter, query: String },
    /// Changes a group or channel the account administers; answered by
    /// `Event::ChatInfo` (reloaded), `Event::ChatDeleted` or `Event::ManageError`.
    Manage { chat_id: i64, action: ManageAction },
    /// Changes what differs from the current profile; answered by `Event::Profile`
    /// or `Event::ProfileError`.
    SaveProfile { first_name: String, last_name: String, bio: String, username: String },
    /// A local picture becomes the profile photo.
    SetProfilePhoto(String),
    DeleteProfilePhoto,
    /// Adds by phone number; answered by `Event::Contacts` or `Event::ContactError`.
    AddContact { phone: String, first_name: String, last_name: String },
    /// Adds a known user (from their profile) under their own name.
    AddUserContact(i64),
    RemoveContact(i64),
    /// A link from a message (see `formatted_html`): opens the chat it points to
    /// (`Event::ChatReady`) or hands it back with `Event::OpenExternally`.
    OpenLink(String),
    /// Answered by `Event::Blocked`.
    Unblock { id: i64, is_user: bool },
    /// The private chat with a user; answered by `Event::ChatReady`.
    OpenUserChat(i64),
    /// Starts a secret chat with a user; answered by `Event::ChatReady`.
    StartSecretChat(i64),
    /// Leave the account; the login screen comes back.
    LogOut,
}

/// How far an outgoing message got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendState {
    Sent = 0,
    Pending = 1,
    Failed = 2,
}

/// One message of an open chat, already flattened for display.
#[derive(Clone, Debug)]
pub struct MessageRow {
    pub id: i64,
    /// User id or chat id of the sender. In a private chat it equals the chat id.
    pub sender_id: i64,
    pub sender_name: String,
    pub sender_avatar: Avatar,
    pub kind: MessageKind,
    pub text: String,
    /// `text` as Qt rich text with links and formatting; "" when it has none.
    pub html: String,
    pub media: Option<Media>,
    /// Unix time.
    pub date: i64,
    pub is_outgoing: bool,
    pub state: SendState,
    /// Messages sent together as an album share this id; 0 for none.
    pub album_id: i64,
    pub reactions: Vec<Reaction>,
    /// Custom emoji in the text and the reactions: the row changes when one of
    /// them finishes downloading (`ChatEvent::EmojiReady`).
    pub emoji_ids: Vec<i64>,
    /// It answers another message; `ChatHandle::load_reply` fetches that one.
    pub has_reply: bool,
    /// Forwarded: who wrote the original ("" when not forwarded).
    pub forward_from: String,
    /// Changed after it was sent.
    pub edited: bool,
    /// Deleted for good, shown from Lunar's copy (`kept`).
    pub deleted: bool,
    /// The card for a link in the text, if Telegram made one.
    pub link: Option<LinkCard>,
    pub poll: Option<PollInfo>,
    /// A bot's buttons under the message, row by row.
    pub buttons: Vec<Vec<BotButton>>,
}

/// The message another one answers, as the quote above the answer shows it.
#[derive(Clone, Debug, Default)]
pub struct ReplyPreview {
    /// 0 when it was deleted or is in another chat.
    pub message_id: i64,
    pub sender_name: String,
    pub kind: MessageKind,
    pub text: String,
}

/// A reaction: an emoji, or a custom emoji (a small sticker) by id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReactionKey {
    /// The emoji; "⭐" for paid (star) reactions.
    Emoji(String),
    Custom(i64),
}

impl ReactionKey {
    fn of(reaction: &tdlib_rs::enums::ReactionType) -> Option<Self> {
        use tdlib_rs::enums::ReactionType;
        match reaction {
            ReactionType::Emoji(e) => Some(Self::Emoji(e.emoji.clone())),
            ReactionType::CustomEmoji(c) => Some(Self::Custom(c.custom_emoji_id)),
            ReactionType::Paid => None,
        }
    }

    fn to_tdlib(&self) -> tdlib_rs::enums::ReactionType {
        use tdlib_rs::enums::ReactionType;
        match self {
            Self::Emoji(emoji) => ReactionType::Emoji(types::ReactionTypeEmoji { emoji: emoji.clone() }),
            Self::Custom(id) => ReactionType::CustomEmoji(types::ReactionTypeCustomEmoji { custom_emoji_id: *id }),
        }
    }

    pub fn custom_id(&self) -> i64 {
        match self {
            Self::Custom(id) => *id,
            Self::Emoji(_) => 0,
        }
    }
}

/// One reaction under a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    pub key: ReactionKey,
    pub count: i32,
    /// The user put this one.
    pub chosen: bool,
    /// Stars: shown, but not toggled from here.
    pub paid: bool,
}

/// Reactions under a message: emoji, custom emoji (fetched in the background)
/// and stars.
fn reactions_of(info: &Option<types::MessageInteractionInfo>) -> Vec<Reaction> {
    let Some(reactions) = info.as_ref().and_then(|i| i.reactions.as_ref()) else { return Vec::new() };
    let rows: Vec<Reaction> = reactions
        .reactions
        .iter()
        .map(|r| match ReactionKey::of(&r.r#type) {
            Some(key) => Reaction { key, count: r.total_count, chosen: r.is_chosen, paid: false },
            None => Reaction { key: ReactionKey::Emoji("⭐".to_owned()), count: r.total_count, chosen: r.is_chosen, paid: true },
        })
        .collect();
    want_custom_emoji(rows.iter().map(|r| r.key.custom_id()).filter(|&id| id != 0).collect());
    rows
}

// --- Custom emoji ---------------------------------------------------------
//
// Custom emoji are small stickers: WebP pictures, WebM videos or TGS (Lottie)
// animations. Lunar shows WebP as is, turns WebM into animated WebP with ffmpeg
// (Qt plays that with alpha), and for TGS, which Qt cannot draw, uses the
// sticker's still thumbnail if it has one, else the emoji it stands for.

#[derive(Clone, Debug, Default)]
struct CustomEmoji {
    /// The ordinary emoji it stands for.
    fallback: String,
    /// A picture Qt can show (possibly animated); "" while not ready or none.
    image: String,
}

fn custom_emoji_store() -> &'static Mutex<HashMap<i64, CustomEmoji>> {
    static STORE: OnceLock<Mutex<HashMap<i64, CustomEmoji>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

/// Video file id → a still frame taken from it ("" while there is none yet).
fn frame_store() -> &'static Mutex<HashMap<i32, String>> {
    static STORE: OnceLock<Mutex<HashMap<i32, String>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

/// Videos to take frames from; the backend's frame task takes them.
static FRAME_QUEUE: OnceLock<mpsc::UnboundedSender<types::File>> = OnceLock::new();

/// A sharp still of a video, from `Media::frame_source`; "" until it is made.
pub fn video_frame(file_id: i32) -> String {
    frame_store().lock().unwrap().get(&file_id).cloned().unwrap_or_default()
}

fn frame_path(video: &types::File) -> PathBuf {
    // The remote id stays the same across sessions; local ids do not.
    let name: String = video.remote.unique_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    data_dir().join("frames").join(format!("{name}.jpg"))
}

/// Starts making a frame of a video not seen before (a cached one shows at once).
fn want_video_frame(video: &types::File) {
    if video.remote.unique_id.is_empty() {
        return;
    }
    let mut store = frame_store().lock().unwrap();
    if store.contains_key(&video.id) {
        return;
    }
    let cached = frame_path(video);
    if cached.exists() {
        store.insert(video.id, cached.to_string_lossy().into_owned());
        drop(store);
        // Pieces left from making it (by versions that kept them): drop them.
        if is_frame_leftover(video) {
            if let Some(queue) = FRAME_QUEUE.get() {
                let _ = queue.send(video.clone());
            }
        }
        return;
    }
    store.insert(video.id, String::new());
    drop(store);
    if let Some(queue) = FRAME_QUEUE.get() {
        let _ = queue.send(video.clone());
    }
}

async fn handle_video_frames(mut queue: mpsc::UnboundedReceiver<types::File>, shared: Arc<Shared>) {
    // A couple at a time: a channel page can hold dozens of videos.
    let permits = Arc::new(tokio::sync::Semaphore::new(2));
    while let Some(video) = queue.recv().await {
        let Ok(permit) = permits.clone().acquire_owned().await else { return };
        let shared = shared.clone();
        tokio::spawn(async move {
            let client_id = shared.client_id();
            if frame_path(&video).exists() {
                drop_frame_leftover(video.id, client_id).await;
                drop(permit);
                return;
            }
            let path = make_video_frame(&video, client_id).await;
            // The start and end fetched for the frame are of no use once it is made:
            // kept, they were most of the data folder (a few MB per video seen).
            if video.local.downloaded_size == 0 && !video.local.is_downloading_active {
                drop_frame_leftover(video.id, client_id).await;
            }
            if let Some(path) = path {
                frame_store().lock().unwrap().insert(video.id, path);
                let listeners: Vec<ChatEmit> =
                    shared.listeners.lock().unwrap().values().map(|(_, emit, _)| emit.clone()).collect();
                for listener in listeners {
                    listener(ChatEvent::FrameReady(video.id));
                }
            }
            drop(permit);
        });
    }
}

/// The most a frame leaves of a video: its first and last MB, and some slack.
const FRAME_LEFTOVER: i64 = 3 << 20;

/// Only part of the video is here, no more than making a frame fetches, and
/// nothing is downloading or playing it.
fn is_frame_leftover(video: &types::File) -> bool {
    let local = &video.local;
    local.downloaded_size > 0
        && local.downloaded_size <= FRAME_LEFTOVER
        && !local.is_downloading_completed
        && !local.is_downloading_active
        && !crate::stream::is_playing(video.id)
}

/// Deletes what is downloaded of a video if it is only a frame's leftover.
async fn drop_frame_leftover(file_id: i32, client_id: i32) {
    let Ok(tdlib_rs::enums::File::File(file)) = functions::get_file(file_id, client_id).await else { return };
    if is_frame_leftover(&file) {
        let _ = functions::delete_file(file_id, client_id).await;
    }
}

/// The first frame, from the start of the video (streaming MP4s keep what is
/// needed there), else from its start and end; small videos as a last resort whole.
async fn make_video_frame(video: &types::File, client_id: i32) -> Option<String> {
    const PREFIX: i64 = 1 << 20;
    const WHOLE: i64 = 4 << 20;
    let out = frame_path(video);
    std::fs::create_dir_all(out.parent()?).ok()?;
    let local = |file: &types::File| (!file.local.path.is_empty()).then(|| file.local.path.clone());
    if video.local.is_downloading_completed {
        return ffmpeg_frame(&video.local.path, &out).await;
    }
    let tdlib_rs::enums::File::File(part) = functions::download_file(video.id, 4, 0, PREFIX, true, client_id).await.ok()?;
    if let Some(path) = local(&part) {
        if let Some(frame) = ffmpeg_frame(&path, &out).await {
            return Some(frame);
        }
    }
    let size = if video.size > 0 { video.size } else { video.expected_size };
    // Many MP4s keep their index (moov) at the end: fetch that part too. TDLib puts
    // parts at their offsets, so the file has both ends.
    if video.size > PREFIX * 2 {
        let tail = functions::download_file(video.id, 4, video.size - PREFIX, PREFIX, true, client_id).await;
        if let Ok(tdlib_rs::enums::File::File(part)) = tail {
            if let Some(path) = local(&part) {
                if let Some(frame) = ffmpeg_frame(&path, &out).await {
                    return Some(frame);
                }
            }
        }
    }
    if size == 0 || size > WHOLE {
        return None;
    }
    let path = download_now(video, client_id).await?;
    ffmpeg_frame(&path, &out).await
}

/// One frame as JPEG, at most 720 pixels wide; None without ffmpeg or on error.
/// Longest side of a picker animation, in pixels: a cell is about 70 px, so
/// sharp at twice that.
const PICKER_SIDE: u32 = 192;

/// A WEBM sticker or a GIF (MP4) as a small animated WebP, made once with
/// ffmpeg and kept under `picker/`. As in Telegram Desktop, the picker then
/// draws small frames instead of running a video decoder for every cell: for
/// two dozen cells that is a few per cent of one core instead of a fifth, and
/// three threads instead of hundreds.
pub async fn small_animation(video: &str) -> Option<String> {
    static PERMITS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let source = std::path::Path::new(video);
    let size = std::fs::metadata(source).ok()?.len();
    // TDLib keeps a file under one name: with its size, a stable key.
    let stem = source.file_stem()?.to_string_lossy().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect::<String>();
    let out = data_dir().join("picker").join(format!("{stem}-{size}.webp"));
    if out.exists() {
        return Some(out.to_string_lossy().into_owned());
    }
    let _permit = PERMITS.acquire().await.ok()?;
    if out.exists() {
        return Some(out.to_string_lossy().into_owned());
    }
    std::fs::create_dir_all(out.parent()?).ok()?;
    let tmp = out.with_extension("part.webp");
    let scale = format!(
        "fps=30,scale=w='if(gt(iw,ih),{PICKER_SIDE},-2)':h='if(gt(iw,ih),-2,{PICKER_SIDE})':flags=lanczos"
    );
    // VP9 stickers keep their transparency only through libvpx's decoder.
    let webm = file_extension(video) == "webm";
    let encode = |alpha: bool| {
        let mut command = tokio::process::Command::new("ffmpeg");
        command.args(["-hide_banner", "-loglevel", "error", "-y"]);
        if alpha {
            command.args(["-c:v", "libvpx-vp9"]);
        }
        command
            .arg("-i")
            .arg(video)
            .args(["-an", "-vf", &scale, "-c:v", "libwebp_anim", "-q:v", "70", "-loop", "0"])
            .args(if alpha { &["-pix_fmt", "yuva420p"][..] } else { &[][..] })
            .arg(&tmp)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
    };
    let mut ok = encode(webm).await.is_ok_and(|s| s.success());
    if !ok && webm {
        ok = encode(false).await.is_ok_and(|s| s.success());
    }
    if !ok || std::fs::metadata(&tmp).map_or(true, |m| m.len() == 0) {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    std::fs::rename(&tmp, &out).ok()?;
    Some(out.to_string_lossy().into_owned())
}

async fn ffmpeg_frame(video: &str, out: &std::path::Path) -> Option<String> {
    let tmp = out.with_extension("part.jpg");
    let status = tokio::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(video)
        .args(["-frames:v", "1", "-vf", "scale='min(720,iw)':-2", "-q:v", "3", "-f", "image2"])
        .arg(&tmp)
        // A first try on a partial file is expected to fail ("moov atom not
        // found"); the failure itself is the answer, not worth a log line.
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await
        .ok()?;
    if !status.success() || std::fs::metadata(&tmp).map_or(true, |m| m.len() == 0) {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    std::fs::rename(&tmp, out).ok()?;
    Some(out.to_string_lossy().into_owned())
}

/// Ids to fetch; the backend's emoji task takes them.
static EMOJI_QUEUE: OnceLock<mpsc::UnboundedSender<Vec<i64>>> = OnceLock::new();

/// (fallback emoji, image path) of a custom emoji; empty strings while unknown.
pub fn custom_emoji(id: i64) -> (String, String) {
    let store = custom_emoji_store().lock().unwrap();
    store.get(&id).map(|e| (e.fallback.clone(), e.image.clone())).unwrap_or_default()
}

/// Starts fetching custom emoji not seen before.
fn want_custom_emoji(ids: Vec<i64>) {
    let new: Vec<i64> = {
        let mut store = custom_emoji_store().lock().unwrap();
        let mut new = Vec::new();
        for id in ids {
            if id != 0 && !store.contains_key(&id) {
                store.insert(id, CustomEmoji::default());
                new.push(id);
            }
        }
        new
    };
    if !new.is_empty() {
        if let Some(queue) = EMOJI_QUEUE.get() {
            let _ = queue.send(new);
        }
    }
}

/// Custom emoji ids in a formatted text.
fn text_emoji_ids(text: &types::FormattedText) -> Vec<i64> {
    text.entities
        .iter()
        .filter_map(|e| match &e.r#type {
            tdlib_rs::enums::TextEntityType::CustomEmoji(c) => Some(c.custom_emoji_id),
            _ => None,
        })
        .collect()
}

async fn handle_custom_emoji(mut queue: mpsc::UnboundedReceiver<Vec<i64>>, shared: Arc<Shared>) {
    while let Some(ids) = queue.recv().await {
        let client_id = shared.client_id();
        // TDLib takes up to 200 at a time.
        for chunk in ids.chunks(200) {
            let Ok(tdlib_rs::enums::Stickers::Stickers(found)) =
                functions::get_custom_emoji_stickers(chunk.to_vec(), client_id).await
            else {
                continue;
            };
            for sticker in found.stickers {
                tokio::spawn(fetch_custom_emoji(shared.clone(), client_id, sticker));
            }
        }
    }
}

async fn download_now(file: &types::File, client_id: i32) -> Option<String> {
    if file.local.is_downloading_completed {
        return Some(file.local.path.clone());
    }
    let tdlib_rs::enums::File::File(done) = functions::download_file(file.id, 8, 0, 0, true, client_id).await.ok()?;
    done.local.is_downloading_completed.then_some(done.local.path)
}

/// A still thumbnail Qt can read.
async fn still_thumbnail(sticker: &types::Sticker, client_id: i32) -> Option<String> {
    use tdlib_rs::enums::ThumbnailFormat;
    let thumb = sticker.thumbnail.as_ref()?;
    if !matches!(thumb.format, ThumbnailFormat::Webp | ThumbnailFormat::Png | ThumbnailFormat::Jpeg) {
        return None;
    }
    download_now(&thumb.file, client_id).await
}

/// WebM (VP9 with alpha) to animated WebP, cached by id; None without ffmpeg.
async fn webm_to_webp(id: i64, webm: String) -> Option<String> {
    let dir = data_dir().join("emoji");
    let out = dir.join(format!("{id}.webp"));
    if out.exists() {
        return Some(out.to_string_lossy().into_owned());
    }
    std::fs::create_dir_all(&dir).ok()?;
    let tmp = dir.join(format!("{id}.part.webp"));
    // libvpx decodes the alpha channel; FFmpeg's own VP9 decoder drops it.
    let status = tokio::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-c:v", "libvpx-vp9", "-i"])
        .arg(&webm)
        .args(["-vf", "scale=64:64", "-loop", "0", "-c:v", "libwebp_anim", "-q:v", "70", "-f", "webp"])
        .arg(&tmp)
        .status()
        .await
        .ok()?;
    if !status.success() {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    std::fs::rename(&tmp, &out).ok()?;
    Some(out.to_string_lossy().into_owned())
}

async fn fetch_custom_emoji(shared: Arc<Shared>, client_id: i32, sticker: types::Sticker) {
    use tdlib_rs::enums::{StickerFormat, StickerFullType};
    let StickerFullType::CustomEmoji(full) = &sticker.full_type else { return };
    let id = full.custom_emoji_id;
    custom_emoji_store().lock().unwrap().entry(id).or_default().fallback = sticker.emoji.clone();
    let image = match sticker.format {
        StickerFormat::Webp => download_now(&sticker.sticker, client_id).await,
        StickerFormat::Webm => match download_now(&sticker.sticker, client_id).await {
            Some(webm) => match webm_to_webp(id, webm).await {
                Some(webp) => Some(webp),
                None => still_thumbnail(&sticker, client_id).await,
            },
            None => None,
        },
        StickerFormat::Tgs => still_thumbnail(&sticker, client_id).await,
    };
    custom_emoji_store().lock().unwrap().entry(id).or_default().image = image.unwrap_or_default();
    let listeners: Vec<ChatEmit> = shared.listeners.lock().unwrap().values().map(|(_, emit, _)| emit.clone()).collect();
    for listener in listeners {
        listener(ChatEvent::EmojiReady(id));
    }
}

/// Puts custom emoji pictures into rich text from `formatted_html`: each is
/// marked U+E000 id U+E002 fallback U+E003; shown as the picture when it is
/// there, else as the fallback emoji. `size`: pixels.
pub fn render_custom_emoji(html: &str, size: i32) -> String {
    if !html.contains('\u{E000}') {
        return html.to_owned();
    }
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find('\u{E000}') {
        out.push_str(&rest[..start]);
        let after = &rest[start + '\u{E000}'.len_utf8()..];
        let (Some(mid), Some(end)) = (after.find('\u{E002}'), after.find('\u{E003}')) else {
            rest = after;
            continue;
        };
        let id: i64 = after[..mid].parse().unwrap_or(0);
        let fallback = &after[mid + '\u{E002}'.len_utf8()..end];
        let (_, image) = custom_emoji(id);
        if image.is_empty() {
            out.push_str(fallback);
        } else {
            let mut src = String::new();
            escape_html(&format!("file://{image}"), &mut src);
            out.push_str(&format!("<img src=\"{src}\" width=\"{size}\" height=\"{size}\" align=\"middle\">"));
        }
        rest = &after[end + '\u{E003}'.len_utf8()..];
    }
    out.push_str(rest);
    out
}

/// Events for one open chat; see `Backend::open_chat`.
pub enum ChatEvent {
    /// Reactions under a message changed.
    Reactions { id: i64, reactions: Vec<Reaction> },
    /// A custom emoji's picture (or fallback) is known now: rows showing it change.
    EmojiReady(i64),
    /// A still of this video (file id) is ready: see `video_frame`.
    FrameReady(i32),
    /// What the context menu offers for a message.
    MessageMenu { id: i64, can_delete: bool, can_delete_for_all: bool, can_edit: bool, can_pin: bool, is_pinned: bool, link: String },
    /// The chat's (or topic's) pinned messages, newest first (`load_pinned`).
    Pinned(Vec<ReplyPreview>),
    /// A message was pinned or unpinned: the list is out of date.
    PinsChanged,
    /// How many messages mention the user and are still unread.
    Mentions(i32),
    /// Open the history at this message: the oldest unread mention
    /// (`ChatHandle::next_mention`) or the first of a day (`jump_to_date`).
    JumpTo(i64),
    /// Messages matching a search in this chat, newest first, and how many
    /// there are in all (`ChatHandle::search`).
    Found { query: String, ids: Vec<i64>, total: i32 },
    /// Members matching what follows an "@" (`ChatHandle::search_members`).
    Members { query: String, members: Vec<MemberHint> },
    /// The picker's tabs: recent stickers, saved GIFs, then installed sets.
    PickerTabs(Vec<PickerTab>),
    /// The stickers (or GIFs) of one picker tab.
    PickerItems { tab: i64, items: Vec<PickerItem> },
    /// A small animated WebP of a picker item (`ChatHandle::picker_preview`);
    /// "" when it could not be made (no ffmpeg).
    PickerPreview { file_id: i32, path: String },
    /// A message was edited (its new content comes as `Edited`).
    MarkedEdited(i64),
    /// The draft left in this chat (or topic), as markdown: after opening.
    Draft(String),
    /// Who is on the other side, for the header: after opening.
    Peer(Peer),
    /// The other side of a private chat came online or went away.
    Presence(Presence),
    /// Someone is typing (or recording, sending a file…); `action` "" stopped.
    Action { sender_id: i64, name: String, action: &'static str },
    /// A message's text as markdown, to edit it (`ChatHandle::load_edit_text`).
    EditText { id: i64, text: String },
    /// Emoji the user may react with to a message, most used first.
    AvailableReactions { id: i64, reactions: Vec<ReactionKey> },
    /// What the user may do in the chat: after opening, and when it changes.
    Access(ChatAccess),
    /// What the message `id` answers (`ChatHandle::load_reply`).
    Reply { id: i64, preview: ReplyPreview },
    /// The first page after opening, newest first: the newest messages, or the ones
    /// around the last read one when there are unread messages. `first_unread`: the
    /// oldest unread message (0: none); `last_read`: everything up to it is read.
    /// `older_complete` / `newer_complete`: nothing older / newer is left to load.
    Opened {
        messages: Vec<MessageRow>,
        first_unread: i64,
        last_read: i64,
        /// The other side has read our messages up to this one.
        read_outbox: i64,
        older_complete: bool,
        newer_complete: bool,
        /// Opened at this message (from search) instead; 0 otherwise.
        focus: i64,
    },
    /// Older messages, newest first. `complete`: nothing older is left.
    History { messages: Vec<MessageRow>, complete: bool },
    /// Newer messages (after opening at the first unread one), newest first.
    /// `complete`: they reach the chat's last message.
    Newer { messages: Vec<MessageRow>, complete: bool },
    /// A message arrived or was just sent (then it is `Pending`).
    Added(MessageRow),
    /// A pending message got its server id (or failed).
    Replaced { old_id: i64, message: MessageRow },
    Edited { id: i64, kind: MessageKind, text: String, html: String, media: Option<Media>, link: Option<LinkCard>, poll: Option<PollInfo> },
    /// A bot changed the buttons under its message.
    Buttons { id: i64, buttons: Vec<Vec<BotButton>> },
    /// A bot's answer to a pressed button: a note to show, or a link to open.
    BotAnswer { text: String, alert: bool, url: String },
    /// The bot's own keyboard for the field, rows of button texts; empty: none.
    Keyboard(Vec<Vec<String>>),
    /// The bot's keyboard changed (`ChatHandle::load_keyboard`).
    KeyboardChanged,
    /// The other side read our messages up to this one.
    ReadOutbox(i64),
    /// A file changed (download progress, finished). Rows holding it update.
    File(FileState),
    Deleted(Vec<i64>),
    /// The forum's topics, in the order Telegram lists them (`ChatHandle::load_topics`).
    Topics(Vec<Topic>),
    /// A topic was renamed, closed, read…: the list is out of date.
    TopicsChanged,
    Error(String),
}

/// A poll: its answers with their votes, and how it may be answered.
#[derive(Clone, Debug, Default)]
pub struct PollInfo {
    pub options: Vec<PollChoice>,
    pub total_voters: i32,
    pub anonymous: bool,
    pub multiple: bool,
    pub quiz: bool,
    /// Quizzes: the right answer once it is known, else -1.
    pub correct: i32,
    pub closed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PollChoice {
    pub text: String,
    pub voters: i32,
    pub percent: i32,
    pub chosen: bool,
}

fn poll_info(content: &MessageContent) -> Option<PollInfo> {
    let MessageContent::MessagePoll(m) = content else { return None };
    let poll = &m.poll;
    let (multiple, quiz, correct) = match &poll.r#type {
        tdlib_rs::enums::PollType::Regular(t) => (t.allow_multiple_answers, false, -1),
        tdlib_rs::enums::PollType::Quiz(t) => (false, true, t.correct_option_id),
    };
    Some(PollInfo {
        options: poll
            .options
            .iter()
            .map(|o| PollChoice { text: o.text.text.clone(), voters: o.voter_count, percent: o.vote_percentage, chosen: o.is_chosen })
            .collect(),
        total_voters: poll.total_voter_count,
        anonymous: poll.is_anonymous,
        multiple,
        quiz,
        correct,
        closed: poll.is_closed,
    })
}

/// A button a bot put under its message.
#[derive(Clone, Debug)]
pub enum BotButton {
    /// Asks the bot (`ChatHandle::press_button`) with this data.
    Callback { text: String, data: String },
    Url { text: String, url: String },
    CopyText { text: String, copy: String },
    /// One Lunar cannot use (games, payments, web apps…).
    Other { text: String },
}

fn bot_buttons(markup: &Option<tdlib_rs::enums::ReplyMarkup>) -> Vec<Vec<BotButton>> {
    use tdlib_rs::enums::InlineKeyboardButtonType as T;
    let Some(tdlib_rs::enums::ReplyMarkup::InlineKeyboard(k)) = markup else { return Vec::new() };
    k.rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|b| {
                    let text = b.text.clone();
                    match &b.r#type {
                        T::Callback(c) => BotButton::Callback { text, data: c.data.clone() },
                        T::Url(u) => BotButton::Url { text, url: u.url.clone() },
                        T::LoginUrl(u) => BotButton::Url { text, url: u.url.clone() },
                        T::CopyText(c) => BotButton::CopyText { text, copy: c.text.clone() },
                        _ => BotButton::Other { text },
                    }
                })
                .collect()
        })
        .collect()
}

/// The keyboard a bot shows instead of the usual one: each button sends its text.
fn reply_keyboard(markup: &Option<tdlib_rs::enums::ReplyMarkup>) -> Option<Vec<Vec<String>>> {
    let Some(tdlib_rs::enums::ReplyMarkup::ShowKeyboard(k)) = markup else { return None };
    Some(k.rows.iter().map(|row| row.iter().map(|b| b.text.clone()).collect()).collect())
}

/// A link's preview card: the page's site, title, text and a small picture.
#[derive(Clone, Debug, Default)]
pub struct LinkCard {
    pub url: String,
    pub site: String,
    pub title: String,
    pub description: String,
    /// A small picture of the page; id 0 for none.
    pub photo: FileState,
    pub mini: String,
}

fn link_card(content: &MessageContent) -> Option<LinkCard> {
    use tdlib_rs::enums::LinkPreviewType as T;
    let MessageContent::MessageText(m) = content else { return None };
    let preview = m.link_preview.as_ref()?;
    let photo = match &preview.r#type {
        T::Article(a) => a.photo.as_ref(),
        T::Photo(p) => Some(&p.photo),
        T::Video(v) => v.cover.as_ref(),
        _ => None,
    };
    // A size near the card's 64 px, sharp on a HiDPI screen.
    let size = photo.and_then(|p| p.sizes.iter().find(|s| s.width.min(s.height) >= 128).or(p.sizes.last()));
    Some(LinkCard {
        url: preview.url.clone(),
        site: preview.site_name.clone(),
        title: if preview.title.is_empty() { preview.author.clone() } else { preview.title.clone() },
        description: preview.description.text.clone(),
        photo: size.map(|s| FileState::of(&s.photo)).unwrap_or_default(),
        mini: photo.and_then(|p| p.minithumbnail.as_ref()).map(|m| m.data.clone()).unwrap_or_default(),
    })
}

/// A group member offered after "@" in the message field.
#[derive(Clone, Debug, Default)]
pub struct MemberHint {
    pub user_id: i64,
    pub name: String,
    /// Without the "@"; empty if the user has none.
    pub username: String,
}

/// A sticker set's tab in the picker. Ids: `RECENT_STICKERS`, `SAVED_GIFS`,
/// or a set's own.
#[derive(Clone, Debug, Default)]
pub struct PickerTab {
    pub id: i64,
    pub title: String,
    /// The tab's picture.
    pub image: FileState,
}

/// One sticker or GIF in the picker. As in Telegram Desktop, a cell shows the
/// small still while there is one, the sticker itself once it is downloaded
/// (animated ones play), and the sticker's outline before either arrives.
#[derive(Clone, Debug, Default)]
pub struct PickerItem {
    /// The file that is sent.
    pub file_id: i32,
    /// The sticker (or GIF) itself.
    pub file: FileState,
    /// A small still in a format an image can show; id 0 for none.
    pub image: FileState,
    pub mini: String,
    /// TGS or WEBM: plays once `file` is downloaded.
    pub animated: bool,
    pub lottie: bool,
    /// The sticker's shape as an SVG path in its own width × height, for the
    /// placeholder; "" if unknown.
    pub outline: String,
    /// A small animated WebP of a WEBM sticker or GIF, once made
    /// (`ChatHandle::picker_preview`); "" until then.
    pub preview: String,
    pub width: i32,
    pub height: i32,
    pub emoji: String,
    /// GIFs: seconds.
    pub duration: i32,
}

pub const RECENT_STICKERS: i64 = 0;
pub const SAVED_GIFS: i64 = -1;

fn sticker_item(sticker: &types::Sticker) -> PickerItem {
    use tdlib_rs::enums::StickerFormat;
    // TGS and WEBM stickers often have thumbnails in their own format, which
    // an image cannot show: those count as none.
    let image = sticker.thumbnail.as_ref().filter(|t| readable_thumbnail(t)).map(|t| FileState::of(&t.file)).unwrap_or_default();
    PickerItem {
        file_id: sticker.sticker.id,
        file: FileState::of(&sticker.sticker),
        image,
        animated: !matches!(sticker.format, StickerFormat::Webp),
        lottie: matches!(sticker.format, StickerFormat::Tgs),
        width: sticker.width,
        height: sticker.height,
        emoji: sticker.emoji.clone(),
        ..Default::default()
    }
}

/// Fills in the outlines TDLib keeps for stickers (no network request).
async fn add_outlines(items: &mut [PickerItem], client_id: i32) {
    let mut tasks = tokio::task::JoinSet::new();
    for (at, item) in items.iter().enumerate() {
        let file_id = item.file_id;
        tasks.spawn(async move {
            let path = functions::get_sticker_outline_svg_path(file_id, false, false, client_id).await;
            (at, path.map(|tdlib_rs::enums::Text::Text(t)| t.text).unwrap_or_default())
        });
    }
    while let Some(Ok((at, path))) = tasks.join_next().await {
        items[at].outline = path;
    }
}

fn gif_item(gif: &types::Animation) -> PickerItem {
    PickerItem {
        file_id: gif.animation.id,
        file: FileState::of(&gif.animation),
        // Often an MPEG-4 thumbnail, which an image cannot show: then the
        // minithumbnail stands in until the GIF itself plays.
        image: gif.thumbnail.as_ref().filter(|t| readable_thumbnail(t)).map(|t| FileState::of(&t.file)).unwrap_or_default(),
        animated: true,
        mini: gif.minithumbnail.as_ref().map(|m| m.data.clone()).unwrap_or_default(),
        width: gif.width,
        height: gif.height,
        duration: gif.duration,
        ..Default::default()
    }
}

/// What a chat's header says under its name.
#[derive(Clone, Copy, Debug)]
pub enum Peer {
    /// A person: when they were last seen.
    User(Presence),
    Bot,
    /// Saved Messages: nothing to say.
    Me,
    Group { members: i32 },
    Channel { subscribers: i32 },
}

/// A chat action as a word for the UI: "typing", "voice", "video", "videonote",
/// "photo", "file", "sticker", "" for none (cancelled) or one not shown.
fn action_word(action: &tdlib_rs::enums::ChatAction) -> &'static str {
    use tdlib_rs::enums::ChatAction as A;
    match action {
        A::Typing => "typing",
        A::RecordingVoiceNote | A::UploadingVoiceNote(_) => "voice",
        A::RecordingVideo | A::UploadingVideo(_) => "video",
        A::RecordingVideoNote | A::UploadingVideoNote(_) => "videonote",
        A::UploadingPhoto(_) => "photo",
        A::UploadingDocument(_) => "file",
        A::ChoosingSticker => "sticker",
        _ => "",
    }
}

async fn peer(chat_id: i64, client_id: i32) -> Result<Peer, types::Error> {
    let tdlib_rs::enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await?;
    Ok(match &chat.r#type {
        ChatType::Private(p) => {
            let tdlib_rs::enums::User::User(user) = functions::get_user(p.user_id, client_id).await?;
            let tdlib_rs::enums::User::User(me) = functions::get_me(client_id).await?;
            if user.id == me.id {
                Peer::Me
            } else if matches!(user.r#type, tdlib_rs::enums::UserType::Bot(_)) {
                Peer::Bot
            } else {
                Peer::User(Presence::of(&user.status))
            }
        }
        ChatType::Secret(p) => {
            let tdlib_rs::enums::User::User(user) = functions::get_user(p.user_id, client_id).await?;
            Peer::User(Presence::of(&user.status))
        }
        ChatType::BasicGroup(g) => {
            let tdlib_rs::enums::BasicGroup::BasicGroup(group) = functions::get_basic_group(g.basic_group_id, client_id).await?;
            Peer::Group { members: group.member_count }
        }
        ChatType::Supergroup(g) => {
            let tdlib_rs::enums::Supergroup::Supergroup(group) = functions::get_supergroup(g.supergroup_id, client_id).await?;
            if group.is_channel {
                Peer::Channel { subscribers: group.member_count }
            } else {
                Peer::Group { members: group.member_count }
            }
        }
    })
}

/// A forum topic: one thread of a group split into topics.
#[derive(Clone, Debug, Default)]
pub struct Topic {
    pub id: i32,
    pub name: String,
    /// The icon's color, 0xRRGGBB.
    pub color: i32,
    /// The "General" topic: what the group had before it got topics.
    pub is_general: bool,
    pub is_pinned: bool,
    /// Only admins may write.
    pub is_closed: bool,
    pub unread_count: i32,
    pub mention_count: i32,
    /// Text of the last message on one line.
    pub last_message: String,
    pub last_sender: String,
    /// Unix time of the last message, 0 if none.
    pub date: i64,
}

/// The topic General has in every forum.
pub const GENERAL_TOPIC: i32 = 1;

/// Work for the TDLib side that is scoped to one chat.
enum ChatCommand {
    Open,
    Close,
    /// The first page; around `focus` when it is not 0.
    LoadInitial { focus: i64 },
    LoadHistory { from_message_id: i64 },
    LoadNewer { from_message_id: i64 },
    /// The user saw messages up to this one: mark it and everything before as read.
    View(i64),
    /// These messages are on screen (without marking anything read).
    Seen(Vec<i64>),
    /// Markdown-like text (`**bold**`, `__italic__`, `` `code` ``, `[text](url)`,
    /// `||spoiler||`), answering `reply_to` when it is not 0.
    SendText { text: String, reply_to: i64 },
    /// Answered by `ChatEvent::Reply`.
    LoadReply(i64),
    /// Local files; photos and videos go out as albums of up to 10, other files
    /// as albums of their own. The caption goes on the first one.
    SendFiles { paths: Vec<String>, caption: String, reply_to: i64 },
    /// A recorded voice message (OGG / Opus), `duration` in seconds.
    SendVoice { path: String, duration: i32, reply_to: i64 },
    /// Stop downloading a file.
    CancelDownload(i32),
    Download(i32),
    /// Join the group or channel; answered by `ChatEvent::Access`.
    Join,
    /// Put or take back an emoji reaction; TDLib answers with the new reactions.
    React { message_id: i64, reaction: ReactionKey, add: bool },
    /// Answered by `ChatEvent::AvailableReactions`.
    LoadReactions(i64),
    /// What the context menu may offer for a message; answered by `ChatEvent::MessageMenu`.
    LoadMenu(i64),
    /// `revoke`: for everyone, not only this account.
    Delete { ids: Vec<i64>, revoke: bool },
    /// Answered by `ChatEvent::Topics`.
    LoadTopics,
    /// Answered by `ChatEvent::EditText`.
    LoadEditText(i64),
    /// Keeps what is typed (markdown) as the chat's draft; "" removes it.
    SaveDraft { text: String, reply_to: i64 },
    /// The user is typing: the other side sees it for a few seconds.
    Typing,
    /// Answered by `ChatEvent::Pinned`.
    LoadPinned,
    /// Answered by `ChatEvent::PickerTabs`.
    LoadPickerTabs,
    /// Answered by `ChatEvent::JumpTo`.
    NextMention,
    /// Answered by `ChatEvent::Found`.
    Search(String),
    /// A unix time; answered by `ChatEvent::JumpTo`.
    JumpToDate(i32),
    /// Votes in a poll; no options takes the vote back.
    Vote { id: i64, options: Vec<i32> },
    /// A bot button's data; answered by `ChatEvent::BotAnswer`.
    PressButton { id: i64, data: String },
    /// Answered by `ChatEvent::Keyboard`.
    LoadKeyboard,
    /// Answered by `ChatEvent::Members`.
    SearchMembers(String),
    /// Answered by `ChatEvent::PickerItems`.
    LoadPickerItems(i64),
    /// Answered by `ChatEvent::PickerPreview`.
    PickerPreview { file_id: i32, path: String },
    SendSticker { file_id: i32, width: i32, height: i32, emoji: String, reply_to: i64 },
    SendGif { file_id: i32, width: i32, height: i32, duration: i32, reply_to: i64 },
    /// Pins (for everyone, quietly) or unpins a message.
    Pin { id: i64, pin: bool },
    /// New text (markdown) for a message, or new caption for media.
    Edit { id: i64, text: String },
}

enum Request {
    Global(Command),
    /// Chat id, forum topic (0: the whole chat), command.
    Chat(i64, i32, ChatCommand),
}

type Emit = Arc<dyn Fn(Event) + Send + Sync>;
type ChatEmit = Arc<dyn Fn(ChatEvent) + Send + Sync>;

/// State read by both the update loop and request handlers.
#[derive(Default)]
struct Shared {
    /// The TDLib client in use. It changes when a QR login is dropped for a phone
    /// login: TDLib cannot leave the QR state, so the old client logs out and a new
    /// one starts (see `Command::Phone`).
    client_id: AtomicI32,
    /// The current authorization state is the QR one.
    in_qr: AtomicBool,
    /// Phone number to send once the replacement client asks for one.
    pending_phone: Mutex<Option<String>>,
    /// `Event::CallingCode` was already looked up.
    calling_code_asked: AtomicBool,
    /// `Command::LogOut` was sent: once closed, start a fresh client for a new login.
    logging_out: AtomicBool,
    /// Set by `Backend::shutdown`: the app is quitting, TDLib must not restart.
    quitting: AtomicBool,
    /// TDLib reported `authorizationStateClosed` while quitting.
    closed: AtomicBool,
    /// Open chats: chat id → (handle token, listener, forum topic or 0).
    listeners: Mutex<HashMap<i64, (u64, ChatEmit, i32)>>,
    /// Display names for message senders.
    user_names: Mutex<HashMap<i64, String>>,
    chat_titles: Mutex<HashMap<i64, String>>,
    /// Profile pictures of message senders: users and chats (channels, groups).
    user_avatars: Mutex<HashMap<i64, Avatar>>,
    chat_avatars: Mutex<HashMap<i64, Avatar>>,
    /// Back into the update loop: the file state `downloadFile` answers with. TDLib
    /// sends no `updateFile` for a file that is already complete, so without this a
    /// picture could stay a blurred preview.
    file_results: OnceLock<mpsc::UnboundedSender<(Update, i32)>>,
}

impl Shared {
    fn client_id(&self) -> i32 {
        self.client_id.load(Ordering::Relaxed)
    }

    /// Starts a fresh TDLib client; its updates replace the old one's.
    fn new_client(&self) {
        let client_id = tdlib_rs::create_client();
        self.client_id.store(client_id, Ordering::Relaxed);
        // TDLib only starts sending updates after the first request.
        tokio::spawn(async move {
            let _ = functions::set_log_verbosity_level(1, client_id).await;
        });
    }

    fn listener(&self, chat_id: i64) -> Option<ChatEmit> {
        self.listeners.lock().unwrap().get(&chat_id).map(|(_, emit, _)| emit.clone())
    }

    /// The listener, if the chat is still open at this topic: answers to a
    /// request for another topic are dropped.
    fn topic_listener(&self, chat_id: i64, topic: i32) -> Option<ChatEmit> {
        let listeners = self.listeners.lock().unwrap();
        listeners.get(&chat_id).filter(|(_, _, t)| *t == topic).map(|(_, emit, _)| emit.clone())
    }

    /// The topic the chat is open at: 0 for the whole chat.
    fn open_topic(&self, chat_id: i64) -> i32 {
        self.listeners.lock().unwrap().get(&chat_id).map_or(0, |(_, _, t)| *t)
    }

    fn origin_name(&self, origin: &tdlib_rs::enums::MessageOrigin) -> String {
        use tdlib_rs::enums::MessageOrigin;
        let name = match origin {
            MessageOrigin::User(o) => self.user_names.lock().unwrap().get(&o.sender_user_id).cloned(),
            MessageOrigin::HiddenUser(o) => Some(o.sender_name.clone()),
            MessageOrigin::Chat(o) => self.chat_titles.lock().unwrap().get(&o.sender_chat_id).cloned(),
            MessageOrigin::Channel(o) => self.chat_titles.lock().unwrap().get(&o.chat_id).cloned(),
        };
        // An unknown name still marks the message as forwarded.
        name.filter(|n| !n.is_empty()).unwrap_or_else(|| "?".to_owned())
    }

    fn row(&self, message: &types::Message) -> MessageRow {
        let (sender_id, sender_name, sender_avatar) = match &message.sender_id {
            MessageSender::User(u) => (
                u.user_id,
                self.user_names.lock().unwrap().get(&u.user_id).cloned(),
                self.user_avatars.lock().unwrap().get(&u.user_id).cloned(),
            ),
            MessageSender::Chat(c) => (
                c.chat_id,
                self.chat_titles.lock().unwrap().get(&c.chat_id).cloned(),
                self.chat_avatars.lock().unwrap().get(&c.chat_id).cloned(),
            ),
        };
        let (kind, text, media) = content(&message.content);
        if let Some(video) = media.as_ref().and_then(|m| m.frame_source.as_ref()) {
            want_video_frame(video);
        }
        MessageRow {
            id: message.id,
            sender_id,
            sender_name: sender_name.unwrap_or_default(),
            sender_avatar: sender_avatar.unwrap_or_default(),
            kind,
            text,
            html: content_html(&message.content),
            media,
            date: message.date as i64,
            is_outgoing: message.is_outgoing,
            album_id: message.media_album_id,
            reactions: reactions_of(&message.interaction_info),
            emoji_ids: message_emoji_ids(message),
            has_reply: matches!(message.reply_to, Some(tdlib_rs::enums::MessageReplyTo::Message(_))),
            forward_from: message.forward_info.as_ref().map(|f| self.origin_name(&f.origin)).unwrap_or_default(),
            edited: message.edit_date > 0,
            deleted: kept::is_deleted(message.chat_id, message.id),
            link: link_card(&message.content),
            poll: poll_info(&message.content),
            buttons: bot_buttons(&message.reply_markup),
            state: match message.sending_state {
                None => SendState::Sent,
                Some(MessageSendingState::Pending(_)) => SendState::Pending,
                Some(MessageSendingState::Failed(_)) => SendState::Failed,
            },
        }
    }
}

/// TDLib clients live for the whole process (`tdlib_rs::receive` is global too),
/// so the backend is a process-wide singleton that every QObject can reach.
static BACKEND: OnceLock<Backend> = OnceLock::new();

/// The running backend, once `Backend::start` was called.
pub fn backend() -> Option<&'static Backend> {
    BACKEND.get()
}

pub struct Backend {
    requests: mpsc::UnboundedSender<Request>,
    shared: Arc<Shared>,
    next_token: AtomicU64,
    _runtime: tokio::runtime::Runtime,
}

impl Backend {
    /// Closes TDLib so it flushes its databases, waiting up to `timeout`. Call
    /// once the UI is gone; nothing works after it.
    pub fn shutdown(&self, timeout: std::time::Duration) {
        self.shared.quitting.store(true, Ordering::Relaxed);
        let client_id = self.shared.client_id();
        let shared = self.shared.clone();
        self._runtime.block_on(async move {
            if functions::close(client_id).await.is_err() {
                return;
            }
            let wait = async {
                while !shared.closed.load(Ordering::Relaxed) {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            };
            let _ = tokio::time::timeout(timeout, wait).await;
        });
    }

    /// Starts TDLib once; later calls return the running backend and ignore `emit`.
    pub fn start(emit: impl Fn(Event) + Send + Sync + 'static) -> &'static Self {
        BACKEND.get_or_init(|| Self::new(Arc::new(emit)))
    }

    fn new(emit: Emit) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");

        let (update_tx, update_rx) = mpsc::unbounded_channel::<(Update, i32)>();
        let (request_tx, request_rx) = mpsc::unbounded_channel::<Request>();
        let shared = Arc::new(Shared::default());
        let _ = shared.file_results.set(update_tx.clone());

        // tdlib_rs::receive() blocks (up to 2 s), so it gets a plain thread.
        // Responses to requests are routed to their futures inside receive();
        // only updates come out here.
        std::thread::Builder::new()
            .name("tdlib-receive".into())
            .spawn(move || {
                loop {
                    if let Some(update) = tdlib_rs::receive() {
                        if update_tx.send(update).is_err() {
                            break;
                        }
                    }
                }
            })
            .expect("receive thread");

        {
            let _guard = runtime.enter();
            shared.new_client();
        }
        runtime.spawn(handle_updates(update_rx, emit.clone(), shared.clone()));
        runtime.spawn(handle_requests(request_rx, emit, shared.clone()));
        let (emoji_tx, emoji_rx) = mpsc::unbounded_channel();
        let _ = EMOJI_QUEUE.set(emoji_tx);
        runtime.spawn(handle_custom_emoji(emoji_rx, shared.clone()));
        let (frame_tx, frame_rx) = mpsc::unbounded_channel();
        let _ = FRAME_QUEUE.set(frame_tx);
        runtime.spawn(handle_video_frames(frame_rx, shared.clone()));
        let streaming = shared.clone();
        crate::stream::start(&runtime, move || streaming.client_id());

        Backend { requests: request_tx, shared, next_token: AtomicU64::new(1), _runtime: runtime }
    }

    pub fn send(&self, command: Command) {
        let _ = self.requests.send(Request::Global(command));
    }

    /// Opens a chat: its events go to `emit` until the handle is dropped.
    /// Opening the same chat again moves the events to the newer handle.
    /// `topic`: one topic of a forum (see `Topic`), 0 for the whole chat.
    pub fn open_chat(
        &'static self,
        chat_id: i64,
        topic: i32,
        emit: impl Fn(ChatEvent) + Send + Sync + 'static,
    ) -> ChatHandle {
        let token = self.next_token.fetch_add(1, Ordering::Relaxed);
        self.shared.listeners.lock().unwrap().insert(chat_id, (token, Arc::new(emit), topic));
        let handle = ChatHandle { backend: self, chat_id, topic, token };
        handle.request(ChatCommand::Open);
        handle
    }
}

/// An open chat. Dropping it tells TDLib the chat is closed.
pub struct ChatHandle {
    backend: &'static Backend,
    chat_id: i64,
    topic: i32,
    token: u64,
}

impl ChatHandle {
    /// Loads the first page: answered by `ChatEvent::Opened`.
    pub fn load_initial(&self) {
        self.request(ChatCommand::LoadInitial { focus: 0 });
    }

    /// Loads the messages around `message_id`: answered by `ChatEvent::Opened`
    /// with `focus` set.
    pub fn load_around(&self, message_id: i64) {
        self.request(ChatCommand::LoadInitial { focus: message_id });
    }

    /// Loads messages older than `from_message_id` (0: from the newest one).
    pub fn load_history(&self, from_message_id: i64) {
        self.request(ChatCommand::LoadHistory { from_message_id });
    }

    /// Loads messages newer than `from_message_id`; answered by `ChatEvent::Newer`.
    pub fn load_newer(&self, from_message_id: i64) {
        self.request(ChatCommand::LoadNewer { from_message_id });
    }

    /// Marks messages up to `message_id` as read (the user has seen them).
    pub fn view(&self, message_id: i64) {
        self.request(ChatCommand::View(message_id));
    }

    /// Tells TDLib which messages are on screen, so it keeps them fresh.
    pub fn seen(&self, ids: Vec<i64>) {
        if !ids.is_empty() {
            self.request(ChatCommand::Seen(ids));
        }
    }

    pub fn send_text(&self, text: String, reply_to: i64) {
        self.request(ChatCommand::SendText { text, reply_to });
    }

    pub fn send_voice(&self, path: String, duration: i32, reply_to: i64) {
        self.request(ChatCommand::SendVoice { path, duration, reply_to });
    }

    pub fn cancel_download(&self, file_id: i32) {
        self.request(ChatCommand::CancelDownload(file_id));
    }

    /// The message that `message_id` answers; comes as `ChatEvent::Reply`.
    pub fn load_reply(&self, message_id: i64) {
        self.request(ChatCommand::LoadReply(message_id));
    }

    /// Sends local files: images as photos, videos as videos, the rest as
    /// documents; several of them as albums.
    pub fn send_files(&self, paths: Vec<String>, caption: String, reply_to: i64) {
        self.request(ChatCommand::SendFiles { paths, caption, reply_to });
    }

    /// Puts (`add`) or takes back an emoji reaction.
    pub fn react(&self, message_id: i64, reaction: ReactionKey, add: bool) {
        self.request(ChatCommand::React { message_id, reaction, add });
    }

    /// Asks which reactions a message takes: answered by `ChatEvent::AvailableReactions`.
    pub fn load_reactions(&self, message_id: i64) {
        self.request(ChatCommand::LoadReactions(message_id));
    }

    /// Answered by `ChatEvent::MessageMenu`.
    pub fn load_menu(&self, message_id: i64) {
        self.request(ChatCommand::LoadMenu(message_id));
    }

    /// Deletes messages; TDLib answers with `updateDeleteMessages`.
    pub fn delete(&self, ids: Vec<i64>, revoke: bool) {
        self.request(ChatCommand::Delete { ids, revoke });
    }

    /// Joins the group or channel; answered by `ChatEvent::Access`.
    pub fn join(&self) {
        self.request(ChatCommand::Join);
    }

    /// Starts downloading a file; progress comes as `ChatEvent::File`.
    pub fn download(&self, file_id: i32) {
        self.request(ChatCommand::Download(file_id));
    }

    pub fn vote(&self, message_id: i64, options: Vec<i32>) {
        self.request(ChatCommand::Vote { id: message_id, options });
    }

    /// Presses a bot's callback button; answered by `ChatEvent::BotAnswer`.
    pub fn press_button(&self, message_id: i64, data: String) {
        self.request(ChatCommand::PressButton { id: message_id, data });
    }

    /// The bot's keyboard for the field; answered by `ChatEvent::Keyboard`.
    pub fn load_keyboard(&self) {
        self.request(ChatCommand::LoadKeyboard);
    }

    /// Messages containing `query`; answered by `ChatEvent::Found`.
    pub fn search(&self, query: String) {
        self.request(ChatCommand::Search(query));
    }

    /// The first message at or after a time; answered by `ChatEvent::JumpTo`.
    pub fn jump_to_date(&self, unix: i32) {
        self.request(ChatCommand::JumpToDate(unix));
    }

    /// Finds the oldest unread mention; answered by `ChatEvent::JumpTo`.
    pub fn next_mention(&self) {
        self.request(ChatCommand::NextMention);
    }

    /// Members whose name starts like `query`; answered by `ChatEvent::Members`.
    pub fn search_members(&self, query: String) {
        self.request(ChatCommand::SearchMembers(query));
    }

    /// Sticker sets for the picker; answered by `ChatEvent::PickerTabs`.
    pub fn load_picker_tabs(&self) {
        self.request(ChatCommand::LoadPickerTabs);
    }

    /// One picker tab's stickers or GIFs; answered by `ChatEvent::PickerItems`.
    /// A small animated WebP of a downloaded WEBM sticker or GIF, as the picker
    /// plays them; answered by `ChatEvent::PickerPreview`.
    pub fn picker_preview(&self, file_id: i32, path: String) {
        self.request(ChatCommand::PickerPreview { file_id, path });
    }

    pub fn load_picker_items(&self, tab: i64) {
        self.request(ChatCommand::LoadPickerItems(tab));
    }

    pub fn send_sticker(&self, file_id: i32, width: i32, height: i32, emoji: String, reply_to: i64) {
        self.request(ChatCommand::SendSticker { file_id, width, height, emoji, reply_to });
    }

    pub fn send_gif(&self, file_id: i32, width: i32, height: i32, duration: i32, reply_to: i64) {
        self.request(ChatCommand::SendGif { file_id, width, height, duration, reply_to });
    }

    /// The pinned messages; answered by `ChatEvent::Pinned`.
    pub fn load_pinned(&self) {
        self.request(ChatCommand::LoadPinned);
    }

    pub fn pin(&self, message_id: i64, pin: bool) {
        self.request(ChatCommand::Pin { id: message_id, pin });
    }

    /// Shows the other side that the user is typing (lasts about 5 s).
    pub fn typing(&self) {
        self.request(ChatCommand::Typing);
    }

    /// Keeps typed text as the draft, synced to other devices; "" drops it.
    pub fn save_draft(&self, text: String, reply_to: i64) {
        self.request(ChatCommand::SaveDraft { text, reply_to });
    }

    /// A message's text as markdown, to put in the field: `ChatEvent::EditText`.
    pub fn load_edit_text(&self, message_id: i64) {
        self.request(ChatCommand::LoadEditText(message_id));
    }

    /// Replaces a message's text (or a media message's caption); markdown as in
    /// `send_text`. TDLib answers with the new content.
    pub fn edit(&self, message_id: i64, text: String) {
        self.request(ChatCommand::Edit { id: message_id, text });
    }

    /// The forum's topics; answered by `ChatEvent::Topics`.
    pub fn load_topics(&self) {
        self.request(ChatCommand::LoadTopics);
    }

    fn request(&self, command: ChatCommand) {
        let _ = self.backend.requests.send(Request::Chat(self.chat_id, self.topic, command));
    }
}

impl Drop for ChatHandle {
    fn drop(&mut self) {
        let mut listeners = self.backend.shared.listeners.lock().unwrap();
        // A newer handle for the same chat keeps it open.
        if listeners.get(&self.chat_id).is_some_and(|(token, _, _)| *token == self.token) {
            listeners.remove(&self.chat_id);
            drop(listeners);
            self.request(ChatCommand::Close);
        }
    }
}

/// Chat state kept between updates, so each change can be re-emitted as a full row.
#[derive(Default)]
struct ChatState {
    title: String,
    last_message: Option<types::Message>,
    unread_count: i32,
    positions: Vec<ListPosition>,
    avatar: Avatar,
    /// The other side read our messages up to this one.
    read_outbox: i64,
    is_channel: bool,
    is_secret: bool,
    /// Index into `NOTIFY_SCOPES`: whose default applies.
    scope: usize,
    /// The chat's own setting, None while it follows the default.
    mute_for: Option<i32>,
    draft: String,
    /// When the draft was last changed (Unix time), 0 for none.
    draft_date: i64,
}

impl ChatState {
    fn last_status(&self) -> LastStatus {
        let Some(message) = self.last_message.as_ref().filter(|m| m.is_outgoing) else {
            return LastStatus::None;
        };
        match message.sending_state {
            Some(MessageSendingState::Pending(_)) => LastStatus::Sending,
            Some(MessageSendingState::Failed(_)) => LastStatus::Failed,
            None if message.id <= self.read_outbox => LastStatus::Read,
            None => LastStatus::Sent,
        }
    }

    fn listed(&self) -> bool {
        !self.positions.is_empty()
    }

    fn row(&self, id: i64, scope_muted: &[bool; 3]) -> ChatRow {
        ChatRow {
            id,
            title: self.title.clone(),
            last_message: self.last_message.as_ref().map(preview).unwrap_or_default(),
            last_kind: self
                .last_message
                .as_ref()
                .map_or(MessageKind::Text, |m| content(&m.content).0),
            // A newer draft dates the chat, as in Telegram.
            date: self.last_message.as_ref().map(|m| m.date as i64).unwrap_or(0).max(self.draft_date),
            unread_count: self.unread_count,
            is_muted: self.muted(scope_muted),
            avatar: self.avatar.clone(),
            last_status: self.last_status(),
            positions: self.positions.clone(),
            is_channel: self.is_channel,
            draft: self.draft.clone(),
            is_secret: self.is_secret,
        }
    }

    fn set_draft(&mut self, draft: &Option<types::DraftMessage>) {
        self.draft = draft.as_ref().map(draft_line).unwrap_or_default();
        self.draft_date = if self.draft.is_empty() { 0 } else { draft.as_ref().map_or(0, |d| d.date as i64) };
    }

    fn set_notify(&mut self, settings: &types::ChatNotificationSettings) {
        self.mute_for = (!settings.use_default_mute_for).then_some(settings.mute_for);
    }

    fn muted(&self, scope_muted: &[bool; 3]) -> bool {
        self.mute_for.map_or(scope_muted[self.scope], |m| m > 0)
    }

    fn set_position(&mut self, position: &types::ChatPosition) {
        let list = list_key(&position.list);
        self.positions.retain(|p| p.list != list);
        if position.order != 0 {
            self.positions.push(ListPosition { list, order: position.order, is_pinned: position.is_pinned });
        }
    }
}

async fn handle_updates(
    mut updates: mpsc::UnboundedReceiver<(Update, i32)>,
    emit: Emit,
    shared: Arc<Shared>,
) {
    let mut chats: HashMap<i64, ChatState> = HashMap::new();
    // Telegram's defaults per `NOTIFY_SCOPES` entry; channels start muted.
    let mut scope_muted = [false, false, true];

    while let Some((update, from_client)) = updates.recv().await {
        let client_id = shared.client_id();
        // Leftovers from a client that was replaced.
        if from_client != client_id {
            continue;
        }
        // Which chat changed, if any; it is re-emitted once at the end.
        let changed: Option<i64> = match update {
            Update::AuthorizationState(u) => {
                on_auth_state(client_id, u.authorization_state, &emit, &shared);
                None
            }
            Update::NewChat(u) => {
                let chat = u.chat;
                shared.chat_titles.lock().unwrap().insert(chat.id, chat.title.clone());
                let avatar = chat_avatar(&shared, client_id, &chat.photo);
                shared.chat_avatars.lock().unwrap().insert(chat.id, avatar.clone());
                let mut state = ChatState {
                    title: chat.title,
                    avatar,
                    last_message: chat.last_message,
                    unread_count: chat.unread_count,
                    read_outbox: chat.last_read_outbox_message_id,
                    is_channel: matches!(&chat.r#type, ChatType::Supergroup(g) if g.is_channel),
                    is_secret: matches!(&chat.r#type, ChatType::Secret(_)),
                    scope: match &chat.r#type {
                        ChatType::Private(_) | ChatType::Secret(_) => 0,
                        ChatType::Supergroup(g) if g.is_channel => 2,
                        _ => 1,
                    },
                    ..Default::default()
                };
                state.set_notify(&chat.notification_settings);
                state.set_draft(&chat.draft_message);
                for position in &chat.positions {
                    state.set_position(position);
                }
                chats.insert(chat.id, state);
                Some(chat.id)
            }
            Update::ChatTitle(u) => {
                shared.chat_titles.lock().unwrap().insert(u.chat_id, u.title.clone());
                chats.entry(u.chat_id).or_default().title = u.title;
                Some(u.chat_id)
            }
            Update::ChatPhoto(u) => {
                let avatar = chat_avatar(&shared, client_id, &u.photo);
                shared.chat_avatars.lock().unwrap().insert(u.chat_id, avatar.clone());
                chats.entry(u.chat_id).or_default().avatar = avatar;
                Some(u.chat_id)
            }
            // The bot's keyboard is asked for again (`LoadKeyboard`).
            Update::ChatReplyMarkup(u) => {
                if let Some(listener) = shared.listener(u.chat_id) {
                    listener(ChatEvent::KeyboardChanged);
                }
                None
            }
            Update::ChatUnreadMentionCount(u) => {
                if let Some(listener) = shared.listener(u.chat_id) {
                    listener(ChatEvent::Mentions(u.unread_mention_count));
                }
                None
            }
            Update::MessageMentionRead(u) => {
                if let Some(listener) = shared.listener(u.chat_id) {
                    listener(ChatEvent::Mentions(u.unread_mention_count));
                }
                None
            }
            Update::ChatDraftMessage(u) => {
                let state = chats.entry(u.chat_id).or_default();
                state.set_draft(&u.draft_message);
                for position in &u.positions {
                    state.set_position(position);
                }
                Some(u.chat_id)
            }
            Update::ChatLastMessage(u) => {
                let state = chats.entry(u.chat_id).or_default();
                state.last_message = u.last_message;
                for position in &u.positions {
                    state.set_position(position);
                }
                Some(u.chat_id)
            }
            Update::ChatFolders(u) => {
                let folders = u
                    .chat_folders
                    .into_iter()
                    .map(|f| Folder { id: f.id, name: f.name.text.text })
                    .collect();
                emit(Event::Folders(folders));
                None
            }
            Update::UnreadChatCount(u) => {
                emit(Event::ListUnread { list: list_key(&u.chat_list), count: u.unread_count });
                None
            }
            Update::ChatNotificationSettings(u) => {
                chats.entry(u.chat_id).or_default().set_notify(&u.notification_settings);
                Some(u.chat_id)
            }
            Update::ScopeNotificationSettings(u) => {
                let index = match u.scope {
                    NotificationSettingsScope::PrivateChats => 0,
                    NotificationSettingsScope::GroupChats => 1,
                    NotificationSettingsScope::ChannelChats => 2,
                };
                scope_muted[index] = u.notification_settings.mute_for > 0;
                // Every chat that follows this default looks different now.
                for (&id, state) in &chats {
                    if state.scope == index && state.mute_for.is_none() && state.listed() {
                        emit(Event::ChatUpserted(state.row(id, &scope_muted)));
                    }
                }
                None
            }
            Update::ChatPosition(u) => {
                chats.entry(u.chat_id).or_default().set_position(&u.position);
                Some(u.chat_id)
            }
            Update::UnreadMessageCount(u) if matches!(u.chat_list, ChatList::Main) => {
                emit(Event::UnreadCount(u.unread_unmuted_count));
                None
            }
            Update::ChatReadOutbox(u) => {
                if let Some(listener) = shared.listener(u.chat_id) {
                    listener(ChatEvent::ReadOutbox(u.last_read_outbox_message_id));
                }
                chats.entry(u.chat_id).or_default().read_outbox = u.last_read_outbox_message_id;
                Some(u.chat_id)
            }
            Update::ChatPermissions(u) => {
                refresh_access(&shared, client_id, u.chat_id);
                None
            }
            // Accepted or closed: what the field allows changes.
            Update::SecretChat(u) => {
                refresh_access(&shared, client_id, secret_chat_id(u.secret_chat.id));
                None
            }
            Update::Supergroup(u) => {
                refresh_access(&shared, client_id, supergroup_chat_id(u.supergroup.id));
                None
            }
            Update::BasicGroup(u) => {
                refresh_access(&shared, client_id, -u.basic_group.id);
                None
            }
            Update::ChatReadInbox(u) => {
                chats.entry(u.chat_id).or_default().unread_count = u.unread_count;
                Some(u.chat_id)
            }
            // Download progress: every open chat may show this file.
            Update::File(u) => {
                let state = FileState::of(&u.file);
                if !state.path.is_empty() {
                    emit(Event::FileReady(state.clone()));
                }
                let listeners: Vec<ChatEmit> =
                    shared.listeners.lock().unwrap().values().map(|(_, emit, _)| emit.clone()).collect();
                for listener in listeners {
                    listener(ChatEvent::File(state.clone()));
                }
                // Keep sender pictures current for messages loaded later.
                for avatars in [&shared.user_avatars, &shared.chat_avatars] {
                    for avatar in avatars.lock().unwrap().values_mut() {
                        if avatar.file.id == state.id {
                            avatar.file = state.clone();
                        }
                    }
                }
                // A chat picture finished: the list rows with it show it (several
                // chats can share one photo file).
                for (id, chat) in chats.iter_mut() {
                    if chat.avatar.file.id == state.id && chat.avatar.file != state {
                        chat.avatar.file = state.clone();
                        if chat.listed() {
                            emit(Event::ChatUpserted(chat.row(*id, &scope_muted)));
                        }
                    }
                }
                None
            }
            Update::User(u) => {
                let name = format!("{} {}", u.user.first_name, u.user.last_name);
                shared.user_names.lock().unwrap().insert(u.user.id, name.trim().to_owned());
                // Sender pictures download when a message shows them (MessageModel::download).
                let avatar = u
                    .user
                    .profile_photo
                    .as_ref()
                    .map(|p| Avatar::of(&p.small, &p.minithumbnail))
                    .unwrap_or_default();
                shared.user_avatars.lock().unwrap().insert(u.user.id, avatar);
                None
            }
            Update::NewMessage(u) => {
                kept::remember(&u.message);
                // Read only once it is on screen: see `ChatCommand::View`.
                let topic = shared.open_topic(u.message.chat_id);
                if topic != 0 && !in_topic(&u.message, topic) {
                    if let Some(listener) = shared.listener(u.message.chat_id) {
                        // Another topic's last message and unread count changed.
                        listener(ChatEvent::TopicsChanged);
                    }
                } else if let Some(listener) = shared.listener(u.message.chat_id) {
                    listener(ChatEvent::Added(shared.row(&u.message)));
                }
                None
            }
            Update::MessageSendSucceeded(u) => {
                kept::remember(&u.message);
                if let Some(listener) = shared.listener(u.message.chat_id) {
                    let message = shared.row(&u.message);
                    listener(ChatEvent::Replaced { old_id: u.old_message_id, message });
                }
                None
            }
            Update::MessageSendFailed(u) => {
                if let Some(listener) = shared.listener(u.message.chat_id) {
                    let message = shared.row(&u.message);
                    listener(ChatEvent::Replaced { old_id: u.old_message_id, message });
                    listener(ChatEvent::Error(u.error.message));
                }
                None
            }
            // A private chat's id is the other user's id.
            Update::UserStatus(u) => {
                if let Some(listener) = shared.listener(u.user_id) {
                    listener(ChatEvent::Presence(Presence::of(&u.status)));
                }
                None
            }
            Update::ChatAction(u) => {
                let topic = shared.open_topic(u.chat_id);
                let here = topic == 0
                    || match &u.topic_id {
                        Some(tdlib_rs::enums::MessageTopic::Forum(f)) => f.forum_topic_id == topic,
                        None => topic == GENERAL_TOPIC,
                        Some(_) => false,
                    };
                if let (true, Some(listener)) = (here, shared.listener(u.chat_id)) {
                    let (sender_id, name) = match &u.sender_id {
                        MessageSender::User(s) => (s.user_id, shared.user_names.lock().unwrap().get(&s.user_id).cloned()),
                        MessageSender::Chat(s) => (s.chat_id, shared.chat_titles.lock().unwrap().get(&s.chat_id).cloned()),
                    };
                    listener(ChatEvent::Action { sender_id, name: name.unwrap_or_default(), action: action_word(&u.action) });
                }
                None
            }
            // The pinned list is asked for again (`ChatHandle::load_pinned`).
            Update::MessageIsPinned(u) => {
                if let Some(listener) = shared.listener(u.chat_id) {
                    listener(ChatEvent::PinsChanged);
                }
                None
            }
            Update::MessageEdited(u) => {
                if let Some(listener) = shared.listener(u.chat_id) {
                    listener(ChatEvent::MarkedEdited(u.message_id));
                    listener(ChatEvent::Buttons { id: u.message_id, buttons: bot_buttons(&u.reply_markup) });
                }
                None
            }
            Update::ForumTopicInfo(u) => {
                if let Some(listener) = shared.listener(u.info.chat_id) {
                    listener(ChatEvent::TopicsChanged);
                }
                None
            }
            Update::ForumTopic(u) => {
                if let Some(listener) = shared.listener(u.chat_id) {
                    listener(ChatEvent::TopicsChanged);
                }
                None
            }
            Update::MessageInteractionInfo(u) => {
                if let Some(listener) = shared.listener(u.chat_id) {
                    listener(ChatEvent::Reactions { id: u.message_id, reactions: reactions_of(&u.interaction_info) });
                }
                None
            }
            Update::MessageContent(u) => {
                kept::update_content(u.chat_id, u.message_id, &u.new_content);
                if let Some(listener) = shared.listener(u.chat_id) {
                    let (kind, text, media) = content(&u.new_content);
                    let html = content_html(&u.new_content);
                    let link = link_card(&u.new_content);
                    let poll = poll_info(&u.new_content);
                    listener(ChatEvent::Edited { id: u.message_id, kind, text, html, media, link, poll });
                }
                None
            }
            // TDLib decides what deserves a notification; it is told how many to
            // keep in `send_parameters`.
            Update::NotificationGroup(u) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64);
                for notification in u.added_notifications {
                    let NotificationType::NewMessage(new) = notification.r#type else { continue };
                    // After a long time offline, old messages are not news.
                    if now - (new.message.date as i64) > NOTICE_MAX_AGE {
                        continue;
                    }
                    let row = shared.row(&new.message);
                    let (kind, text, media) = content(&new.message.content);
                    let text = if text.is_empty() {
                        media.map(|m| m.file_name).unwrap_or_default()
                    } else {
                        text
                    };
                    let chat_id = u.chat_id;
                    emit(Event::Notice(MessageNotice {
                        id: notification.id,
                        chat_id,
                        chat_title: shared.chat_titles.lock().unwrap().get(&chat_id).cloned().unwrap_or_default(),
                        chat_avatar: shared.chat_avatars.lock().unwrap().get(&chat_id).cloned().unwrap_or_default(),
                        sender_name: if row.sender_id != chat_id { row.sender_name } else { String::new() },
                        kind,
                        text,
                        show_preview: new.show_preview,
                        silent: notification.is_silent,
                    }));
                }
                if !u.removed_notification_ids.is_empty() {
                    emit(Event::NoticesRemoved(u.removed_notification_ids));
                }
                None
            }
            // `from_cache` deletions only drop TDLib's local copy; the messages still exist.
            Update::DeleteMessages(u) if u.is_permanent => {
                // Kept copies stay on screen, marked deleted; the rest go.
                let kept = kept::mark_deleted(u.chat_id, &u.message_ids);
                if let Some(listener) = shared.listener(u.chat_id) {
                    let gone = u.message_ids.iter().copied().filter(|id| !kept.iter().any(|m| m.id == *id)).collect::<Vec<_>>();
                    for message in &kept {
                        listener(ChatEvent::Replaced { old_id: message.id, message: shared.row(message) });
                    }
                    if !gone.is_empty() {
                        listener(ChatEvent::Deleted(gone));
                    }
                }
                None
            }
            _ => None,
        };

        if let Some(id) = changed {
            let state = &chats[&id];
            if !state.listed() {
                emit(Event::ChatRemoved(id));
            } else {
                emit(Event::ChatUpserted(state.row(id, &scope_muted)));
            }
        }
    }
}

fn on_auth_state(client_id: i32, state: AuthorizationState, emit: &Emit, shared: &Shared) {
    shared
        .in_qr
        .store(matches!(state, AuthorizationState::WaitOtherDeviceConfirmation(_)), Ordering::Relaxed);
    let first_screen = matches!(
        state,
        AuthorizationState::WaitPhoneNumber | AuthorizationState::WaitOtherDeviceConfirmation(_)
    );
    if first_screen && !shared.calling_code_asked.swap(true, Ordering::Relaxed) {
        let emit = emit.clone();
        tokio::spawn(async move {
            if let Some(code) = calling_code(client_id).await {
                emit(Event::CallingCode(code));
            }
        });
    }
    let step = match state {
        AuthorizationState::WaitTdlibParameters => {
            let emit = emit.clone();
            tokio::spawn(async move {
                if let Err(message) = send_parameters(client_id).await {
                    emit(Event::Error(message));
                }
            });
            if crate::keys::api_credentials().is_none() {
                AuthStep::NoApiKeys
            } else {
                AuthStep::Starting
            }
        }
        AuthorizationState::WaitPhoneNumber => {
            // A phone number typed during QR login: the new client is ready for it.
            if let Some(phone) = shared.pending_phone.lock().unwrap().take() {
                let emit = emit.clone();
                tokio::spawn(async move {
                    let result = functions::set_authentication_phone_number(phone, None, client_id).await;
                    if let Err(e) = result {
                        emit(Event::Auth(AuthStep::Phone));
                        emit(Event::Error(e.message));
                    }
                });
                // The UI keeps waiting until the code step.
                return;
            }
            AuthStep::Phone
        }
        AuthorizationState::WaitCode(_) => AuthStep::Code,
        AuthorizationState::WaitEmailAddress(_) => AuthStep::Email,
        AuthorizationState::WaitRegistration(_) => AuthStep::SignUp,
        AuthorizationState::WaitEmailCode(s) => {
            emit(Event::EmailCodeSent { email: s.code_info.email_address_pattern, length: s.code_info.length });
            AuthStep::EmailCode
        }
        AuthorizationState::WaitPassword(p) => {
            emit(Event::PasswordInfo { hint: p.password_hint, recovery_email: p.recovery_email_address_pattern });
            AuthStep::Password
        }
        AuthorizationState::WaitOtherDeviceConfirmation(s) => {
            emit(Event::QrLink(s.link));
            AuthStep::Qr
        }
        AuthorizationState::Ready => {
            // Ask TDLib for the first page of chats; they arrive as NewChat updates.
            tokio::spawn(async move {
                let _ = functions::load_chats(Some(ChatList::Main), 50, client_id).await;
            });
            AuthStep::Ready
        }
        AuthorizationState::LoggingOut | AuthorizationState::Closing => {
            // Leaving QR login for a phone login: stay on the waiting screen.
            if shared.pending_phone.lock().unwrap().is_some() {
                return;
            }
            AuthStep::Starting
        }
        AuthorizationState::Closed => {
            if shared.quitting.load(Ordering::Relaxed) {
                shared.closed.store(true, Ordering::Relaxed);
                return;
            }
            if shared.pending_phone.lock().unwrap().is_some() {
                shared.new_client();
                return;
            }
            if shared.logging_out.swap(false, Ordering::Relaxed) {
                shared.calling_code_asked.store(false, Ordering::Relaxed);
                shared.new_client();
                return;
            }
            AuthStep::Closed
        }
        _ => AuthStep::Unsupported,
    };
    emit(Event::Auth(step));
}

/// Calling code for the country of the user's IP address ("UA" → "380").
async fn calling_code(client_id: i32) -> Option<String> {
    let tdlib_rs::enums::Text::Text(country) = functions::get_country_code(client_id).await.ok()?;
    let tdlib_rs::enums::Countries::Countries(list) = functions::get_countries(client_id).await.ok()?;
    list.countries
        .into_iter()
        .find(|c| c.country_code == country.text)?
        .calling_codes
        .into_iter()
        .next()
}

async fn send_parameters(client_id: i32) -> Result<(), String> {
    // Without keys the UI already shows the "nokeys" step.
    let Some((api_id, api_hash)) = crate::keys::api_credentials() else { return Ok(()) };

    let data = data_dir();
    functions::set_tdlib_parameters(
        false,
        data.join("db").to_string_lossy().into_owned(),
        data.join("files").to_string_lossy().into_owned(),
        String::new(),
        true,
        true,
        true,
        false,
        api_id,
        api_hash,
        "uk".into(),
        "Desktop".into(),
        "Linux".into(),
        env!("CARGO_PKG_VERSION").into(),
        client_id,
    )
    .await
    .map_err(|e| e.message)?;

    // Turns on TDLib's notification updates (0, the default, means none).
    for (name, value) in [("notification_group_count_max", 25), ("notification_group_size_max", 5)] {
        let value = OptionValue::Integer(types::OptionValueInteger { value });
        functions::set_option(name.into(), Some(value), client_id).await.map_err(|e| e.message)?;
    }
    Ok(())
}

/// Notifications for messages older than this (seconds) are skipped.
const NOTICE_MAX_AGE: i64 = 5 * 60;

async fn handle_requests(
    mut requests: mpsc::UnboundedReceiver<Request>,
    emit: Emit,
    shared: Arc<Shared>,
) {
    while let Some(request) = requests.recv().await {
        let client_id = shared.client_id();
        match request {
            Request::Global(command) => {
                if let Err(e) = run_command(client_id, command, &shared, &emit).await {
                    emit(Event::Error(e.message));
                }
            }
            // Chat requests may wait on the network; run them side by side so a slow
            // history page does not hold back a message being sent.
            Request::Chat(chat_id, topic, command) => {
                let shared = shared.clone();
                let emit = emit.clone();
                tokio::spawn(async move {
                    if let Err(e) = run_chat_command(client_id, chat_id, topic, command, &shared).await {
                        match shared.topic_listener(chat_id, topic) {
                            Some(listener) => listener(ChatEvent::Error(e.message)),
                            None => emit(Event::Error(e.message)),
                        }
                    }
                });
            }
        }
    }
}

async fn run_command(
    client_id: i32,
    command: Command,
    shared: &Arc<Shared>,
    emit: &Emit,
) -> Result<(), types::Error> {
    match command {
        Command::OpenSavedMessages => {
            let tdlib_rs::enums::User::User(me) = functions::get_me(client_id).await?;
            let tdlib_rs::enums::Chat::Chat(chat) =
                functions::create_private_chat(me.id, false, client_id).await?;
            emit(Event::SavedMessages(chat.id));
            Ok(())
        }
        // TDLib refuses a phone number while a QR login is pending and keeps that
        // state across restarts. Log this client out (that drops its empty database)
        // and send the number from a fresh one; see `on_auth_state`.
        Command::Phone(phone) if shared.in_qr.load(Ordering::Relaxed) => {
            *shared.pending_phone.lock().unwrap() = Some(phone);
            let result = functions::log_out(client_id).await;
            if result.is_err() {
                shared.pending_phone.lock().unwrap().take();
            }
            result
        }
        Command::Phone(phone) => {
            functions::set_authentication_phone_number(phone, None, client_id).await
        }
        Command::Code(code) => functions::check_authentication_code(code, client_id).await,
        Command::Password(password) => {
            functions::check_authentication_password(password, client_id).await
        }
        Command::RequestQr => functions::request_qr_code_authentication(Vec::new(), client_id).await,
        Command::Email(email) => functions::set_authentication_email_address(email, client_id).await,
        Command::EmailCode(code) => {
            let code = tdlib_rs::enums::EmailAddressAuthentication::Code(types::EmailAddressAuthenticationCode { code });
            functions::check_authentication_email_code(code, client_id).await
        }
        Command::RequestPasswordRecovery => {
            functions::request_authentication_password_recovery(client_id).await?;
            // The state now carries the address the code went to.
            let pattern = match functions::get_authorization_state(client_id).await {
                Ok(AuthorizationState::WaitPassword(p)) => p.recovery_email_address_pattern,
                _ => String::new(),
            };
            emit(Event::RecoveryCodeSent(pattern));
            Ok(())
        }
        Command::RecoverPassword { code, new_password, hint } => {
            functions::recover_authentication_password(code, new_password, hint, client_id).await
        }
        Command::LoadTwoStep
        | Command::SetPassword { .. }
        | Command::SetRecoveryEmail { .. }
        | Command::CheckRecoveryCode(_)
        | Command::ResendRecoveryCode
        | Command::CancelRecoveryEmail => {
            // Errors stay on the settings page instead of the chat list's error line.
            match two_step(command, client_id).await {
                Ok(state) => emit(Event::TwoStep(state)),
                Err(e) => emit(Event::TwoStepError(e.message)),
            }
            Ok(())
        }
        Command::SaveProfile { first_name, last_name, bio, username } => {
            let result = save_profile(first_name, last_name, bio, username, client_id).await;
            match result {
                Ok(()) => emit(Event::Profile(load_profile(shared, client_id).await?)),
                Err(e) => emit(Event::ProfileError(e.message)),
            }
            Ok(())
        }
        Command::SetProfilePhoto(path) => {
            let photo = tdlib_rs::enums::InputChatPhoto::Static(types::InputChatPhotoStatic {
                photo: tdlib_rs::enums::InputFile::Local(types::InputFileLocal { path }),
            });
            match functions::set_profile_photo(photo, false, client_id).await {
                Ok(()) => emit(Event::Profile(load_profile(shared, client_id).await?)),
                Err(e) => emit(Event::ProfileError(e.message)),
            }
            Ok(())
        }
        Command::DeleteProfilePhoto => {
            let User::User(me) = functions::get_me(client_id).await?;
            if let Some(photo) = me.profile_photo {
                functions::delete_profile_photo(photo.id, client_id).await?;
            }
            emit(Event::Profile(load_profile(shared, client_id).await?));
            Ok(())
        }
        Command::AddContact { phone, first_name, last_name } => {
            let contact = types::ImportedContact {
                phone_number: phone,
                first_name,
                last_name,
                note: types::FormattedText::default(),
            };
            match functions::import_contacts(vec![contact], client_id).await {
                Ok(tdlib_rs::enums::ImportedContacts::ImportedContacts(imported)) => {
                    // 0: the number has no Telegram account.
                    if imported.user_ids.first().copied().unwrap_or(0) == 0 {
                        emit(Event::ContactError("NOT_ON_TELEGRAM".to_owned()));
                    } else {
                        emit(Event::Contacts(load_contacts(client_id).await?));
                    }
                }
                Err(e) => emit(Event::ContactError(e.message)),
            }
            Ok(())
        }
        Command::AddUserContact(user_id) => {
            let User::User(user) = functions::get_user(user_id, client_id).await?;
            let contact = types::ImportedContact {
                phone_number: user.phone_number,
                first_name: user.first_name,
                last_name: user.last_name,
                note: types::FormattedText::default(),
            };
            functions::add_contact(user_id, contact, false, client_id).await?;
            emit(Event::ChatInfo(user_info(user_id, client_id).await?));
            Ok(())
        }
        Command::RemoveContact(user_id) => {
            functions::remove_contacts(vec![user_id], client_id).await?;
            emit(Event::Contacts(load_contacts(client_id).await?));
            if let Ok(info) = user_info(user_id, client_id).await {
                emit(Event::ChatInfo(info));
            }
            Ok(())
        }
        Command::LoadProfile => {
            emit(Event::Profile(load_profile(shared, client_id).await?));
            Ok(())
        }
        Command::LoadContacts => {
            emit(Event::Contacts(load_contacts(client_id).await?));
            Ok(())
        }
        Command::LoadCalls => {
            let FoundMessages::FoundMessages(found) =
                functions::search_call_messages(String::new(), 100, false, client_id).await?;
            let mut calls = Vec::new();
            for message in found.messages {
                let MessageContent::MessageCall(call) = &message.content else { continue };
                let (title, avatar) = chat_title_avatar(shared, client_id, message.chat_id).await;
                calls.push(CallRow {
                    message_id: message.id,
                    chat_id: message.chat_id,
                    title,
                    avatar,
                    outgoing: message.is_outgoing,
                    video: call.is_video,
                    missed: matches!(call.discard_reason, CallDiscardReason::Missed | CallDiscardReason::Declined)
                        || (call.duration == 0 && !message.is_outgoing),
                    duration: call.duration,
                    date: message.date as i64,
                });
            }
            emit(Event::Calls(calls));
            Ok(())
        }
        Command::LoadNotifySettings => {
            emit(Event::NotifySettings(notify_settings(client_id).await?));
            Ok(())
        }
        Command::SetNotifyScope { scope, muted, show_preview } => {
            let Some(scope) = notify_scope(scope) else { return Ok(()) };
            let ScopeNotificationSettings::ScopeNotificationSettings(mut settings) =
                functions::get_scope_notification_settings(scope.clone(), client_id).await?;
            // Muted "forever" is a year in Telegram's terms, renewed by clients.
            settings.mute_for = if muted { MUTE_FOREVER } else { 0 };
            settings.show_preview = show_preview;
            functions::set_scope_notification_settings(scope, settings, client_id).await?;
            emit(Event::NotifySettings(notify_settings(client_id).await?));
            Ok(())
        }
        Command::SendMessage { chat_id, text } => {
            let content = InputMessageContent::InputMessageText(types::InputMessageText {
                text: formatted(text, client_id).await,
                link_preview_options: None,
                clear_draft: false,
            });
            functions::send_message(chat_id, None, None, None, content, client_id).await.map(drop)
        }
        Command::Forward { from_chat_id, message_ids, to_chat_id, comment } => {
            if !comment.trim().is_empty() {
                let content = InputMessageContent::InputMessageText(types::InputMessageText {
                    text: formatted(comment.trim().to_owned(), client_id).await,
                    link_preview_options: None,
                    clear_draft: false,
                });
                functions::send_message(to_chat_id, None, None, None, content, client_id).await?;
            }
            functions::forward_messages(to_chat_id, None, from_chat_id, message_ids, None, false, false, client_id)
                .await
                .map(drop)
        }
        Command::SetChatMuted { chat_id, muted } => {
            let tdlib_rs::enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await?;
            let mut settings = chat.notification_settings;
            settings.use_default_mute_for = false;
            settings.mute_for = if muted { MUTE_FOREVER } else { 0 };
            functions::set_chat_notification_settings(chat_id, settings, client_id).await
        }
        Command::ResetChatNotify(chat_id) => {
            let tdlib_rs::enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await?;
            let mut settings = chat.notification_settings;
            settings.use_default_mute_for = true;
            settings.use_default_show_preview = true;
            settings.use_default_sound = true;
            functions::set_chat_notification_settings(chat_id, settings, client_id).await?;
            emit(Event::NotifyExceptions(notify_exceptions(&shared, client_id).await?));
            Ok(())
        }
        Command::LoadNotifyExceptions => {
            emit(Event::NotifyExceptions(notify_exceptions(&shared, client_id).await?));
            Ok(())
        }
        Command::LoadSessions => {
            emit(Event::Sessions(sessions(client_id).await?));
            Ok(())
        }
        Command::TerminateSession(id) => {
            functions::terminate_session(id, client_id).await?;
            emit(Event::Sessions(sessions(client_id).await?));
            Ok(())
        }
        Command::LoadPrivacy => {
            emit(Event::Privacy(privacy(client_id).await?));
            Ok(())
        }
        Command::SetPrivacy { setting, level } => {
            let Some(key) = privacy_setting(setting) else { return Ok(()) };
            let UserPrivacySettingRules::UserPrivacySettingRules(current) =
                functions::get_user_privacy_setting_rules(key.clone(), client_id).await?;
            let rules = types::UserPrivacySettingRules { rules: with_level(current.rules, level) };
            functions::set_user_privacy_setting_rules(key, rules, client_id).await?;
            emit(Event::Privacy(privacy(client_id).await?));
            Ok(())
        }
        Command::OpenLink(link) => {
            let target = link_target(client_id, &link).await;
            match target {
                Some(chat) => {
                    let avatar = chat_avatar(shared, client_id, &chat.photo);
                    emit(Event::ChatReady { chat_id: chat.id, title: chat.title, avatar });
                }
                None => {
                    if let Some(url) = external_url(&link) {
                        emit(Event::OpenExternally(url));
                    }
                }
            }
            Ok(())
        }
        Command::Search(query) => {
            emit(Event::Search(search(shared, client_id, query).await?));
            Ok(())
        }
        Command::LoadChatInfo { chat_id, user_id } => {
            emit(Event::ChatInfo(chat_info(chat_id, user_id, client_id).await?));
            Ok(())
        }
        Command::LoadMembers { chat_id, filter, query } => {
            match chat_members(chat_id, filter, &query, client_id).await {
                Ok(members) => emit(Event::Members { chat_id, filter, members }),
                Err(e) => emit(Event::ManageError(e.message)),
            }
            Ok(())
        }
        Command::Manage { chat_id, action } => {
            let delete = matches!(action, ManageAction::Delete);
            match manage_chat(chat_id, action, client_id).await {
                Ok(()) if delete => emit(Event::ChatDeleted(chat_id)),
                Ok(()) => emit(Event::ChatInfo(chat_info(chat_id, 0, client_id).await?)),
                Err(e) => emit(Event::ManageError(e.message)),
            }
            Ok(())
        }
        Command::LoadBlocked => {
            emit(Event::Blocked(blocked(shared, client_id).await?));
            Ok(())
        }
        Command::LoadStorage => {
            emit(Event::Storage(storage(shared, client_id).await?));
            Ok(())
        }
        Command::ClearStorage { category, chat_id } => {
            let types = STORAGE_CATEGORIES
                .iter()
                .find(|(name, _)| *name == category)
                .map(|(_, types)| types.to_vec())
                .unwrap_or_default();
            if !category.is_empty() && types.is_empty() {
                return Ok(());
            }
            let chats = if chat_id != 0 { vec![chat_id] } else { Vec::new() };
            // Size, age and count 0: everything matching goes, even if just opened.
            functions::optimize_storage(0, 0, 0, 0, types, chats, Vec::new(), false, 0, client_id).await?;
            if category.is_empty() && chat_id == 0 {
                clear_own_caches();
            }
            emit(Event::Storage(storage(shared, client_id).await?));
            Ok(())
        }
        Command::KeepDeleted(on) => {
            tokio::task::spawn_blocking(move || {
                kept::set_enabled(on);
                kept::trim();
            });
            Ok(())
        }
        Command::TrimStorage { keep_days, max_bytes } => {
            kept::trim();
            if keep_days <= 0 && max_bytes <= 0 {
                return Ok(());
            }
            // -1 would mean TDLib's own defaults (100 MB, a day): pass "no limit" outright.
            let ttl = if keep_days > 0 { keep_days.saturating_mul(86400) } else { i32::MAX };
            let size = if max_bytes > 0 { max_bytes } else { 1 << 50 };
            // Files opened within the last hour stay (immunity -1: TDLib's default).
            functions::optimize_storage(size, ttl, i32::MAX, -1, Vec::new(), Vec::new(), Vec::new(), false, 0, client_id)
                .await?;
            Ok(())
        }
        Command::Unblock { id, is_user } => {
            let sender = if is_user {
                MessageSender::User(types::MessageSenderUser { user_id: id })
            } else {
                MessageSender::Chat(types::MessageSenderChat { chat_id: id })
            };
            functions::set_message_sender_block_list(sender, None, client_id).await?;
            emit(Event::Blocked(blocked(shared, client_id).await?));
            Ok(())
        }
        Command::StartSecretChat(user_id) => {
            let tdlib_rs::enums::Chat::Chat(chat) = functions::create_new_secret_chat(user_id, client_id).await?;
            let avatar = chat_avatar(shared, client_id, &chat.photo);
            emit(Event::ChatReady { chat_id: chat.id, title: chat.title, avatar });
            Ok(())
        }
        Command::OpenUserChat(user_id) => {
            let tdlib_rs::enums::Chat::Chat(chat) = functions::create_private_chat(user_id, false, client_id).await?;
            let avatar = chat_avatar(shared, client_id, &chat.photo);
            emit(Event::ChatReady { chat_id: chat.id, title: chat.title, avatar });
            Ok(())
        }
        Command::LogOut => {
            shared.logging_out.store(true, Ordering::Relaxed);
            functions::log_out(client_id).await
        }
        Command::DownloadAvatar(file_id) => {
            tokio::spawn(fetch_file(shared.clone(), client_id, file_id, 16));
            Ok(())
        }
        Command::LoadMoreChats(list) => {
            // Error 404 means every chat is already loaded; that is not a failure.
            match functions::load_chats(Some(chat_list(list)), 50, client_id).await {
                Err(e) if e.code == 404 => Ok(()),
                other => other,
            }
        }
    }
}

/// Messages asked for per history page.
const HISTORY_PAGE: i32 = 50;

async fn run_chat_command(
    client_id: i32,
    chat_id: i64,
    topic: i32,
    command: ChatCommand,
    shared: &Shared,
) -> Result<(), types::Error> {
    match command {
        ChatCommand::Open => functions::open_chat(chat_id, client_id).await,
        ChatCommand::Close => functions::close_chat(chat_id, client_id).await,
        ChatCommand::SendText { text, reply_to } => {
            let text = formatted(text, client_id).await;
            let content = InputMessageContent::InputMessageText(types::InputMessageText {
                text,
                link_preview_options: None,
                clear_draft: true,
            });
            // The message itself comes back as UpdateNewMessage (pending), then
            // UpdateMessageSendSucceeded once the server has it.
            functions::send_message(chat_id, topic_input(topic), reply_input(reply_to), None, content, client_id).await.map(drop)
        }
        ChatCommand::SendVoice { path, duration, reply_to } => {
            let waveform = base64_encode(&pack_waveform(&audio_waveform(&path).await));
            let content = InputMessageContent::InputMessageVoiceNote(types::InputMessageVoiceNote {
                voice_note: tdlib_rs::enums::InputFile::Local(types::InputFileLocal { path }),
                duration,
                waveform,
                caption: None,
                self_destruct_type: None,
            });
            functions::send_message(chat_id, topic_input(topic), reply_input(reply_to), None, content, client_id).await.map(drop)
        }
        ChatCommand::CancelDownload(file_id) => functions::cancel_download_file(file_id, false, client_id).await,
        ChatCommand::LoadReply(message_id) => {
            let preview = match functions::get_replied_message(chat_id, message_id, client_id).await {
                Ok(tdlib_rs::enums::Message::Message(replied)) => {
                    let row = shared.row(&replied);
                    ReplyPreview {
                        message_id: if replied.chat_id == chat_id { replied.id } else { 0 },
                        sender_name: row.sender_name,
                        kind: row.kind,
                        text: row.text,
                    }
                }
                // Deleted, or not reachable.
                Err(_) => ReplyPreview { kind: MessageKind::Deleted, ..Default::default() },
            };
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::Reply { id: message_id, preview });
            }
            Ok(())
        }
        ChatCommand::SendFiles { paths, caption, reply_to } => {
            // An album holds either photos and videos or other files, at most 10.
            let (visual, other): (Vec<String>, Vec<String>) = paths.into_iter().partition(|p| is_visual(p));
            let mut caption = Some(caption);
            for group in [visual, other] {
                for chunk in group.chunks(ALBUM_MAX) {
                    let mut contents: Vec<InputMessageContent> = Vec::new();
                    for path in chunk {
                        let text = match caption.take() {
                            Some(text) => formatted(text, client_id).await,
                            None => types::FormattedText::default(),
                        };
                        contents.push(input_file_content(path.clone(), text));
                    }
                    if contents.len() == 1 {
                        let content = contents.remove(0);
                        functions::send_message(chat_id, topic_input(topic), reply_input(reply_to), None, content, client_id).await?;
                    } else {
                        functions::send_message_album(chat_id, topic_input(topic), reply_input(reply_to), None, contents, client_id).await?;
                    }
                }
            }
            Ok(())
        }
        ChatCommand::React { message_id, reaction, add } => {
            let reaction = reaction.to_tdlib();
            if add {
                functions::add_message_reaction(chat_id, message_id, reaction, false, true, client_id).await
            } else {
                functions::remove_message_reaction(chat_id, message_id, reaction, client_id).await
            }
        }
        ChatCommand::LoadReactions(message_id) => {
            let tdlib_rs::enums::AvailableReactions::AvailableReactions(available) =
                functions::get_message_available_reactions(chat_id, message_id, 8, client_id).await?;
            let tdlib_rs::enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await?;
            let mut reactions: Vec<ReactionKey> = Vec::new();
            if available.unavailability_reason.is_none() {
                match &chat.available_reactions {
                    // The admins' own list, in their order; custom emoji in it are
                    // open to everyone.
                    tdlib_rs::enums::ChatAvailableReactions::Some(some) => {
                        reactions.extend(some.reactions.iter().filter_map(ReactionKey::of));
                    }
                    // Everything: TDLib's suggestions, without what needs Premium.
                    _ => {
                        for reaction in available
                            .top_reactions
                            .iter()
                            .chain(&available.recent_reactions)
                            .chain(&available.popular_reactions)
                            .filter(|r| !r.needs_premium)
                        {
                            if let Some(key) = ReactionKey::of(&reaction.r#type) {
                                if !reactions.contains(&key) {
                                    reactions.push(key);
                                }
                            }
                        }
                    }
                }
            }
            want_custom_emoji(reactions.iter().map(ReactionKey::custom_id).filter(|&id| id != 0).collect());
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::AvailableReactions { id: message_id, reactions });
            }
            Ok(())
        }
        ChatCommand::LoadMenu(message_id) if kept::is_deleted(chat_id, message_id) => {
            // Only Lunar's copy is left: it can only be copied or removed.
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::MessageMenu {
                    id: message_id,
                    can_delete: true,
                    can_delete_for_all: false,
                    can_edit: false,
                    can_pin: false,
                    is_pinned: false,
                    link: String::new(),
                });
            }
            Ok(())
        }
        ChatCommand::LoadMenu(message_id) => {
            let tdlib_rs::enums::MessageProperties::MessageProperties(props) =
                functions::get_message_properties(chat_id, message_id, client_id).await?;
            let is_pinned = match functions::get_message(chat_id, message_id, client_id).await {
                Ok(tdlib_rs::enums::Message::Message(m)) => m.is_pinned,
                Err(_) => false,
            };
            let link = if props.can_get_link {
                match functions::get_message_link(chat_id, message_id, 0, true, false, client_id).await {
                    Ok(tdlib_rs::enums::MessageLink::MessageLink(l)) => l.link,
                    Err(_) => String::new(),
                }
            } else {
                String::new()
            };
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::MessageMenu {
                    id: message_id,
                    can_delete: props.can_be_deleted_only_for_self || props.can_be_deleted_for_all_users,
                    can_delete_for_all: props.can_be_deleted_for_all_users,
                    can_edit: props.can_be_edited,
                    can_pin: props.can_be_pinned,
                    is_pinned,
                    link,
                });
            }
            Ok(())
        }
        ChatCommand::Delete { ids, revoke } => {
            // Kept copies of deleted messages are only Lunar's: they just go.
            let (copies, ids): (Vec<i64>, Vec<i64>) = ids.into_iter().partition(|id| kept::is_deleted(chat_id, *id));
            // What the user deletes here is not kept.
            kept::forget(chat_id, &copies);
            kept::forget(chat_id, &ids);
            if !copies.is_empty() {
                if let Some(listener) = shared.topic_listener(chat_id, topic) {
                    listener(ChatEvent::Deleted(copies));
                }
            }
            // A selection may mix messages deletable for everyone with ones that
            // are only the user's to remove, and ones not theirs at all.
            let mut everyone = Vec::new();
            let mut own = Vec::new();
            for id in ids {
                match functions::get_message_properties(chat_id, id, client_id).await {
                    Ok(tdlib_rs::enums::MessageProperties::MessageProperties(p)) => {
                        if revoke && p.can_be_deleted_for_all_users {
                            everyone.push(id);
                        } else if p.can_be_deleted_only_for_self || p.can_be_deleted_for_all_users {
                            own.push(id);
                        }
                    }
                    // Not sent yet, or already gone: try anyway.
                    Err(_) => own.push(id),
                }
            }
            if !everyone.is_empty() {
                functions::delete_messages(chat_id, everyone, true, client_id).await?;
            }
            if !own.is_empty() {
                functions::delete_messages(chat_id, own, false, client_id).await?;
            }
            Ok(())
        }
        ChatCommand::Join => {
            functions::join_chat(chat_id, client_id).await?;
            let access = chat_access(chat_id, client_id).await?;
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::Access(access));
            }
            Ok(())
        }
        ChatCommand::Download(file_id) => {
            let tdlib_rs::enums::File::File(file) =
                functions::download_file(file_id, 1, 0, 0, false, client_id).await?;
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::File(FileState::of(&file)));
            }
            Ok(())
        }
        ChatCommand::LoadHistory { from_message_id } => {
            let mut messages: Vec<types::Message> = Vec::new();
            let mut from = from_message_id;
            let mut complete = false;
            // getChatHistory may answer with fewer messages than asked (often a single
            // one on the first call, from the local cache); ask again a few times.
            for _ in 0..4 {
                let page = history_page(chat_id, topic, from, 0, client_id).await?;
                let Some(oldest) = page.last() else {
                    complete = true;
                    break;
                };
                from = oldest.id;
                messages.extend(page);
                if messages.len() >= HISTORY_PAGE as usize / 2 {
                    break;
                }
            }

            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                let messages = messages.iter().map(|m| shared.row(m)).collect();
                listener(ChatEvent::History { messages, complete });
            }
            Ok(())
        }
        ChatCommand::LoadInitial { focus } => {
            let ReadState { last_read, last_id, read_outbox, unread_count, unread_mentions, draft } =
                read_state(chat_id, topic, client_id).await?;
            let mut opened = ChatEvent::Opened {
                messages: Vec::new(),
                first_unread: 0,
                last_read,
                read_outbox,
                older_complete: false,
                newer_complete: true,
                focus: 0,
            };
            if focus != 0 {
                // Half a page on each side of the message.
                let mut messages = Vec::new();
                for _ in 0..4 {
                    messages = history_page(chat_id, topic, focus, -HISTORY_PAGE / 2, client_id).await?;
                    if messages.iter().any(|m| m.id == focus) && messages.len() >= HISTORY_PAGE as usize / 2 {
                        break;
                    }
                }
                let first_unread = if unread_count > 0 {
                    messages.iter().filter(|m| m.id > last_read).map(|m| m.id).min().unwrap_or(0)
                } else {
                    0
                };
                if !messages.is_empty() {
                    opened = ChatEvent::Opened {
                        newer_complete: last_id == 0 || messages.iter().any(|m| m.id == last_id),
                        older_complete: false,
                        messages: messages.iter().map(|m| shared.row(m)).collect(),
                        first_unread,
                        last_read,
                        read_outbox,
                        focus,
                    };
                }
            } else if unread_count > 0 && last_read != 0 {
                // Half a page on each side of the last read message.
                let mut messages = Vec::new();
                for _ in 0..4 {
                    messages = history_page(chat_id, topic, last_read, -HISTORY_PAGE / 2, client_id).await?;
                    if messages.len() >= HISTORY_PAGE as usize / 2 || messages.iter().any(|m| m.id == last_id) {
                        break;
                    }
                }
                let first_unread =
                    messages.iter().filter(|m| m.id > last_read).map(|m| m.id).min().unwrap_or(0);
                if first_unread != 0 {
                    opened = ChatEvent::Opened {
                        newer_complete: last_id == 0 || messages.iter().any(|m| m.id == last_id),
                        older_complete: false,
                        messages: messages.iter().map(|m| shared.row(m)).collect(),
                        first_unread,
                        last_read,
                        read_outbox,
                        focus: 0,
                    };
                }
            }
            // Access first: a forum shows its topics, and must not mark the
            // messages behind them read.
            let access = chat_access(chat_id, client_id).await?;
            let draft = match draft {
                Some(text) => markdown(text, client_id).await,
                None => String::new(),
            };
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::Access(access));
                listener(ChatEvent::Mentions(unread_mentions));
                if !draft.is_empty() {
                    listener(ChatEvent::Draft(draft));
                }
            }
            if let Ok(peer) = peer(chat_id, client_id).await {
                if let Some(listener) = shared.topic_listener(chat_id, topic) {
                    listener(ChatEvent::Peer(peer));
                }
            }
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                // Nothing unread (or TDLib had nothing around it): open at the newest
                // messages; the model asks for them with `LoadHistory`.
                listener(opened);
            }
            Ok(())
        }
        ChatCommand::LoadNewer { from_message_id } => {
            let last_id = read_state(chat_id, topic, client_id).await?.last_id;
            let mut newer = Vec::new();
            for _ in 0..4 {
                let page = history_page(chat_id, topic, from_message_id, -(HISTORY_PAGE - 1), client_id).await?;
                newer = page.into_iter().filter(|m| m.id > from_message_id).collect();
                if !newer.is_empty() || last_id <= from_message_id {
                    break;
                }
            }
            let complete = newer.is_empty() || newer.iter().any(|m| m.id >= last_id);
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                let messages = newer.iter().map(|m| shared.row(m)).collect();
                listener(ChatEvent::Newer { messages, complete });
            }
            Ok(())
        }
        ChatCommand::View(message_id) => {
            functions::view_messages(chat_id, vec![message_id], Some(history_source(topic)), true, client_id).await
        }
        // Without this TDLib keeps what its database had: reactions and view
        // counters of messages that are on screen get refreshed only once it
        // knows they are being looked at.
        ChatCommand::Seen(ids) => {
            let source = Some(history_source(topic));
            functions::view_messages(chat_id, ids, source, false, client_id).await
        }
        ChatCommand::Vote { id, options } => functions::set_poll_answer(chat_id, id, options, client_id).await,
        ChatCommand::PressButton { id, data } => {
            let payload = tdlib_rs::enums::CallbackQueryPayload::Data(types::CallbackQueryPayloadData { data });
            let tdlib_rs::enums::CallbackQueryAnswer::CallbackQueryAnswer(answer) =
                functions::get_callback_query_answer(chat_id, id, payload, client_id).await?;
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::BotAnswer { text: answer.text, alert: answer.show_alert, url: answer.url });
            }
            Ok(())
        }
        ChatCommand::LoadKeyboard => {
            let tdlib_rs::enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await?;
            let mut rows = Vec::new();
            if chat.reply_markup_message_id != 0 {
                if let Ok(tdlib_rs::enums::Message::Message(m)) = functions::get_message(chat_id, chat.reply_markup_message_id, client_id).await {
                    rows = reply_keyboard(&m.reply_markup).unwrap_or_default();
                }
            }
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::Keyboard(rows));
            }
            Ok(())
        }
        ChatCommand::Search(query) => {
            let found = functions::search_chat_messages(chat_id, topic_input(topic), query.clone(), None, 0, 0, 100, None, client_id).await?;
            let tdlib_rs::enums::FoundChatMessages::FoundChatMessages(found) = found;
            let ids = found.messages.iter().map(|m| m.id).collect();
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::Found { query, ids, total: found.total_count });
            }
            Ok(())
        }
        ChatCommand::JumpToDate(unix) => {
            // TDLib gives the last message before the time: the day starts after it.
            let tdlib_rs::enums::Message::Message(before) = functions::get_chat_message_by_date(chat_id, unix, client_id).await?;
            let mut target = before.id;
            let page = functions::get_chat_history(chat_id, before.id, -10, 11, false, client_id).await;
            if let Ok(tdlib_rs::enums::Messages::Messages(page)) = page {
                // Newest first: the oldest one sent at or after the time.
                if let Some(first) = page.messages.iter().flatten().filter(|m| m.date >= unix).min_by_key(|m| m.date) {
                    target = first.id;
                }
            }
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::JumpTo(target));
            }
            Ok(())
        }
        ChatCommand::NextMention => {
            let filter = Some(tdlib_rs::enums::SearchMessagesFilter::UnreadMention);
            let found = functions::search_chat_messages(chat_id, topic_input(topic), String::new(), None, 0, 0, 100, filter, client_id).await?;
            let tdlib_rs::enums::FoundChatMessages::FoundChatMessages(found) = found;
            // Newest first: the last one is the oldest, read first as in Telegram.
            if let Some(oldest) = found.messages.last() {
                if let Some(listener) = shared.topic_listener(chat_id, topic) {
                    listener(ChatEvent::JumpTo(oldest.id));
                }
            }
            Ok(())
        }
        ChatCommand::SearchMembers(query) => {
            let filter = tdlib_rs::enums::ChatMembersFilter::Mention(types::ChatMembersFilterMention { topic_id: topic_input(topic) });
            let tdlib_rs::enums::ChatMembers::ChatMembers(found) =
                functions::search_chat_members(chat_id, query.clone(), 20, Some(filter), client_id).await?;
            let me = match functions::get_me(client_id).await {
                Ok(tdlib_rs::enums::User::User(me)) => me.id,
                Err(_) => 0,
            };
            let mut members = Vec::new();
            for member in &found.members {
                let tdlib_rs::enums::MessageSender::User(u) = &member.member_id else { continue };
                let Ok(tdlib_rs::enums::User::User(user)) = functions::get_user(u.user_id, client_id).await else { continue };
                if user.id == me {
                    continue;
                }
                let username = user.usernames.as_ref().and_then(|n| n.active_usernames.first().cloned()).unwrap_or_default();
                members.push(MemberHint { user_id: user.id, name: user_name(&user), username });
            }
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::Members { query, members });
            }
            Ok(())
        }
        ChatCommand::LoadPickerTabs => {
            let tdlib_rs::enums::StickerSets::StickerSets(sets) =
                functions::get_installed_sticker_sets(tdlib_rs::enums::StickerType::Regular, client_id).await?;
            let mut tabs = vec![
                PickerTab { id: RECENT_STICKERS, ..Default::default() },
                PickerTab { id: SAVED_GIFS, ..Default::default() },
            ];
            for set in &sets.sets {
                // Animated sets often have a TGS or WEBM picture, which an image
                // cannot show: those, and sets without one, show their first
                // sticker's still (or the sticker itself when it is a WEBP).
                let image = set.thumbnail.as_ref().filter(|t| readable_thumbnail(t)).map(|t| FileState::of(&t.file));
                let image = match image {
                    Some(image) => image,
                    None => match functions::get_sticker_set(set.id, client_id).await {
                        Ok(tdlib_rs::enums::StickerSet::StickerSet(full)) => full
                            .stickers
                            .first()
                            .map(sticker_item)
                            .map(|item| if item.image.id == 0 && !item.animated { item.file } else { item.image })
                            .unwrap_or_default(),
                        Err(_) => FileState::default(),
                    },
                };
                tabs.push(PickerTab { id: set.id, title: set.title.clone(), image });
            }
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::PickerTabs(tabs));
            }
            Ok(())
        }
        ChatCommand::PickerPreview { file_id, path } => {
            // Encoding takes a while: answer when done, other requests go on.
            let listener = shared.topic_listener(chat_id, topic);
            tokio::spawn(async move {
                let preview = small_animation(&path).await.unwrap_or_default();
                if let Some(listener) = listener {
                    listener(ChatEvent::PickerPreview { file_id, path: preview });
                }
            });
            Ok(())
        }
        ChatCommand::LoadPickerItems(tab) => {
            let mut items: Vec<PickerItem> = match tab {
                RECENT_STICKERS => {
                    let tdlib_rs::enums::Stickers::Stickers(list) = functions::get_recent_stickers(false, client_id).await?;
                    list.stickers.iter().map(sticker_item).collect()
                }
                SAVED_GIFS => {
                    let tdlib_rs::enums::Animations::Animations(list) = functions::get_saved_animations(client_id).await?;
                    list.animations.iter().map(gif_item).collect()
                }
                set_id => {
                    let tdlib_rs::enums::StickerSet::StickerSet(set) = functions::get_sticker_set(set_id, client_id).await?;
                    set.stickers.iter().map(sticker_item).collect()
                }
            };
            // Local and quick: sent together with the stickers, so a cell has
            // its placeholder from the start.
            if tab != SAVED_GIFS {
                add_outlines(&mut items, client_id).await;
            }
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::PickerItems { tab, items });
            }
            Ok(())
        }
        ChatCommand::SendSticker { file_id, width, height, emoji, reply_to } => {
            let content = InputMessageContent::InputMessageSticker(types::InputMessageSticker {
                sticker: tdlib_rs::enums::InputFile::Id(types::InputFileId { id: file_id }),
                thumbnail: None,
                width,
                height,
                emoji,
            });
            functions::send_message(chat_id, topic_input(topic), reply_input(reply_to), None, content, client_id).await.map(drop)
        }
        ChatCommand::SendGif { file_id, width, height, duration, reply_to } => {
            let content = InputMessageContent::InputMessageAnimation(types::InputMessageAnimation {
                animation: tdlib_rs::enums::InputFile::Id(types::InputFileId { id: file_id }),
                thumbnail: None,
                added_sticker_file_ids: Vec::new(),
                duration,
                width,
                height,
                caption: None,
                show_caption_above_media: false,
                has_spoiler: false,
            });
            functions::send_message(chat_id, topic_input(topic), reply_input(reply_to), None, content, client_id).await.map(drop)
        }
        ChatCommand::LoadPinned => {
            let filter = Some(tdlib_rs::enums::SearchMessagesFilter::Pinned);
            let found = functions::search_chat_messages(chat_id, topic_input(topic), String::new(), None, 0, 0, 50, filter, client_id).await?;
            let tdlib_rs::enums::FoundChatMessages::FoundChatMessages(found) = found;
            let pinned = found
                .messages
                .iter()
                .map(|m| {
                    let row = shared.row(m);
                    ReplyPreview { message_id: m.id, sender_name: row.sender_name, kind: row.kind, text: row.text }
                })
                .collect();
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::Pinned(pinned));
            }
            Ok(())
        }
        ChatCommand::Pin { id, pin } => {
            if pin {
                functions::pin_chat_message(chat_id, id, true, false, client_id).await
            } else {
                functions::unpin_chat_message(chat_id, id, client_id).await
            }
        }
        ChatCommand::Typing => {
            let action = Some(tdlib_rs::enums::ChatAction::Typing);
            functions::send_chat_action(chat_id, topic_input(topic), action, client_id).await
        }
        ChatCommand::SaveDraft { text, reply_to } => {
            let draft = if text.trim().is_empty() {
                None
            } else {
                Some(types::DraftMessage {
                    reply_to: reply_input(reply_to),
                    date: 0,
                    input_message_text: InputMessageContent::InputMessageText(types::InputMessageText {
                        text: formatted(text, client_id).await,
                        link_preview_options: None,
                        clear_draft: false,
                    }),
                    effect_id: 0,
                    suggested_post_info: None,
                })
            };
            functions::set_chat_draft_message(chat_id, topic_input(topic), draft, client_id).await
        }
        ChatCommand::LoadEditText(message_id) => {
            let tdlib_rs::enums::Message::Message(message) = functions::get_message(chat_id, message_id, client_id).await?;
            let text = match content_formatted(&message.content) {
                Some(text) => match functions::get_markdown_text(text.clone(), client_id).await {
                    Ok(tdlib_rs::enums::FormattedText::FormattedText(md)) => md.text,
                    Err(_) => text.text.clone(),
                },
                None => String::new(),
            };
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::EditText { id: message_id, text });
            }
            Ok(())
        }
        ChatCommand::Edit { id, text } => {
            let tdlib_rs::enums::Message::Message(message) = functions::get_message(chat_id, id, client_id).await?;
            let text = formatted(text, client_id).await;
            if matches!(message.content, MessageContent::MessageText(_)) {
                let content = InputMessageContent::InputMessageText(types::InputMessageText {
                    text,
                    link_preview_options: None,
                    clear_draft: false,
                });
                functions::edit_message_text(chat_id, id, content, client_id).await.map(drop)
            } else {
                functions::edit_message_caption(chat_id, id, Some(text), false, client_id).await.map(drop)
            }
        }
        ChatCommand::LoadTopics => {
            let tdlib_rs::enums::ForumTopics::ForumTopics(list) =
                functions::get_forum_topics(chat_id, String::new(), 0, 0, 0, 100, client_id).await?;
            let topics = list
                .topics
                .iter()
                .map(|t| {
                    let last = t.last_message.as_ref();
                    Topic {
                        id: t.info.forum_topic_id,
                        name: t.info.name.clone(),
                        color: t.info.icon.color,
                        is_general: t.info.is_general,
                        is_pinned: t.is_pinned,
                        is_closed: t.info.is_closed,
                        unread_count: t.unread_count,
                        mention_count: t.unread_mention_count,
                        last_message: last.map(preview).unwrap_or_default(),
                        last_sender: last.map(|m| shared.row(m).sender_name).unwrap_or_default(),
                        date: last.map_or(0, |m| m.date as i64),
                    }
                })
                .collect();
            if let Some(listener) = shared.topic_listener(chat_id, topic) {
                listener(ChatEvent::Topics(topics));
            }
            Ok(())
        }
    }
}

/// Muting a scope "forever": Telegram's longest mute.
const MUTE_FOREVER: i32 = 366 * 24 * 60 * 60;

fn notify_scope(index: usize) -> Option<NotificationSettingsScope> {
    match NOTIFY_SCOPES.get(index)? {
        &"private" => Some(NotificationSettingsScope::PrivateChats),
        &"group" => Some(NotificationSettingsScope::GroupChats),
        _ => Some(NotificationSettingsScope::ChannelChats),
    }
}

async fn notify_settings(client_id: i32) -> Result<Vec<NotifyScope>, types::Error> {
    let mut result = Vec::new();
    for index in 0..NOTIFY_SCOPES.len() {
        let Some(scope) = notify_scope(index) else { continue };
        let ScopeNotificationSettings::ScopeNotificationSettings(settings) =
            functions::get_scope_notification_settings(scope, client_id).await?;
        result.push(NotifyScope { muted: settings.mute_for > 0, show_preview: settings.show_preview });
    }
    Ok(result)
}

async fn notify_exceptions(shared: &Shared, client_id: i32) -> Result<Vec<NotifyException>, types::Error> {
    let tdlib_rs::enums::Chats::Chats(list) =
        functions::get_chat_notification_settings_exceptions(None, false, client_id).await?;
    let mut result = Vec::new();
    for chat_id in list.chat_ids {
        let Ok(tdlib_rs::enums::Chat::Chat(chat)) = functions::get_chat(chat_id, client_id).await else { continue };
        let avatar = shared.chat_avatars.lock().unwrap().get(&chat_id).cloned().unwrap_or_default();
        result.push(NotifyException {
            chat_id,
            title: chat.title,
            avatar,
            muted: chat.notification_settings.mute_for > 0,
        });
    }
    Ok(result)
}

async fn load_profile(shared: &Arc<Shared>, client_id: i32) -> Result<Profile, types::Error> {
    let User::User(me) = functions::get_me(client_id).await?;
    let bio = match functions::get_user_full_info(me.id, client_id).await? {
        UserFullInfo::UserFullInfo(full) => full.bio.map(|b| b.text).unwrap_or_default(),
    };
    let avatar = user_avatar(shared, client_id, &me);
    Ok(Profile {
        user_id: me.id,
        username: me.usernames.and_then(|u| u.active_usernames.into_iter().next()).unwrap_or_default(),
        first_name: me.first_name,
        last_name: me.last_name,
        phone: me.phone_number,
        bio,
        avatar,
    })
}

/// Sends only what changed: each call can fail on its own (a taken username).
async fn save_profile(first_name: String, last_name: String, bio: String, username: String, client_id: i32) -> Result<(), types::Error> {
    let User::User(me) = functions::get_me(client_id).await?;
    let current_bio = match functions::get_user_full_info(me.id, client_id).await? {
        UserFullInfo::UserFullInfo(full) => full.bio.map(|b| b.text).unwrap_or_default(),
    };
    let current_username = first_username(&me.usernames);
    let (first_name, last_name) = (first_name.trim().to_owned(), last_name.trim().to_owned());
    if first_name != me.first_name || last_name != me.last_name {
        functions::set_name(first_name, last_name, client_id).await?;
    }
    if bio.trim() != current_bio {
        functions::set_bio(bio.trim().to_owned(), client_id).await?;
    }
    let username = username.trim().trim_start_matches('@').to_owned();
    if username != current_username {
        functions::set_username(username, client_id).await?;
    }
    Ok(())
}

async fn load_contacts(client_id: i32) -> Result<Vec<Contact>, types::Error> {
    let Users::Users(users) = functions::get_contacts(client_id).await?;
    let mut contacts = Vec::new();
    for user_id in users.user_ids {
        let User::User(user) = functions::get_user(user_id, client_id).await?;
        let name = format!("{} {}", user.first_name, user.last_name).trim().to_owned();
        contacts.push(Contact {
            user_id,
            name,
            username: user.usernames.as_ref().and_then(|u| u.active_usernames.first().cloned()).unwrap_or_default(),
            presence: Presence::of(&user.status),
            avatar: user.profile_photo.as_ref().map(|p| Avatar::of(&p.small, &p.minithumbnail)).unwrap_or_default(),
        });
    }
    contacts.sort_by_key(|c| c.name.to_lowercase());
    Ok(contacts)
}

fn privacy_setting(index: usize) -> Option<UserPrivacySetting> {
    Some(match *PRIVACY_SETTINGS.get(index)? {
        "phone" => UserPrivacySetting::ShowPhoneNumber,
        "status" => UserPrivacySetting::ShowStatus,
        "photo" => UserPrivacySetting::ShowProfilePhoto,
        "bio" => UserPrivacySetting::ShowBio,
        "birthdate" => UserPrivacySetting::ShowBirthdate,
        "forwards" => UserPrivacySetting::ShowLinkInForwardedMessages,
        "calls" => UserPrivacySetting::AllowCalls,
        _ => UserPrivacySetting::AllowChatInvites,
    })
}

/// Rules that set the base level rather than an exception.
fn is_base_rule(rule: &UserPrivacySettingRule) -> bool {
    matches!(
        rule,
        UserPrivacySettingRule::AllowAll
            | UserPrivacySettingRule::RestrictAll
            | UserPrivacySettingRule::AllowContacts
            | UserPrivacySettingRule::RestrictContacts
    )
}

/// Rules apply first match wins, with "nobody" when none matches.
fn privacy_row(rules: &[UserPrivacySettingRule]) -> PrivacyRow {
    let mut row = PrivacyRow { level: PrivacyLevel::Nobody, allowed: 0, restricted: 0 };
    let mut level = None;
    for rule in rules {
        match rule {
            UserPrivacySettingRule::AllowAll => {
                level.get_or_insert(PrivacyLevel::Everybody);
            }
            UserPrivacySettingRule::AllowContacts => {
                level.get_or_insert(PrivacyLevel::Contacts);
            }
            UserPrivacySettingRule::RestrictAll => {
                level.get_or_insert(PrivacyLevel::Nobody);
            }
            UserPrivacySettingRule::AllowUsers(r) => row.allowed += r.user_ids.len() as i32,
            UserPrivacySettingRule::AllowChatMembers(r) => row.allowed += r.chat_ids.len() as i32,
            UserPrivacySettingRule::RestrictUsers(r) => row.restricted += r.user_ids.len() as i32,
            UserPrivacySettingRule::RestrictChatMembers(r) => row.restricted += r.chat_ids.len() as i32,
            _ => {}
        }
    }
    row.level = level.unwrap_or(PrivacyLevel::Nobody);
    row
}

/// Exceptions first (in their order), then the rules for the new base level.
/// "Always allow" exceptions make no sense under "everybody", and "never allow"
/// ones none under "nobody", but they are kept for when the level changes back,
/// as Telegram's own apps do.
fn with_level(rules: Vec<UserPrivacySettingRule>, level: PrivacyLevel) -> Vec<UserPrivacySettingRule> {
    let mut result: Vec<UserPrivacySettingRule> = rules.into_iter().filter(|r| !is_base_rule(r)).collect();
    match level {
        PrivacyLevel::Everybody => result.push(UserPrivacySettingRule::AllowAll),
        PrivacyLevel::Contacts => {
            result.push(UserPrivacySettingRule::AllowContacts);
            result.push(UserPrivacySettingRule::RestrictAll);
        }
        PrivacyLevel::Nobody => result.push(UserPrivacySettingRule::RestrictAll),
    }
    result
}

async fn privacy(client_id: i32) -> Result<Vec<PrivacyRow>, types::Error> {
    let mut result = Vec::new();
    for index in 0..PRIVACY_SETTINGS.len() {
        let Some(setting) = privacy_setting(index) else { continue };
        let UserPrivacySettingRules::UserPrivacySettingRules(rules) =
            functions::get_user_privacy_setting_rules(setting, client_id).await?;
        result.push(privacy_row(&rules.rules));
    }
    Ok(result)
}

/// The main block list (not the stories one), up to Telegram's page of 100.
async fn blocked(shared: &Arc<Shared>, client_id: i32) -> Result<Vec<BlockedRow>, types::Error> {
    // TDLib gives at most 100 a time: page through all of them.
    const PAGE: i32 = 100;
    let mut senders = Vec::new();
    loop {
        let tdlib_rs::enums::MessageSenders::MessageSenders(page) =
            functions::get_blocked_message_senders(tdlib_rs::enums::BlockList::Main, senders.len() as i32, PAGE, client_id).await?;
        let got = page.senders.len();
        senders.extend(page.senders);
        if got < PAGE as usize || senders.len() >= page.total_count as usize {
            break;
        }
    }
    let mut rows = Vec::new();
    for sender in senders {
        match sender {
            MessageSender::User(u) => {
                // One that cannot be read is left out, not the whole list.
                let Ok(User::User(user)) = functions::get_user(u.user_id, client_id).await else { continue };
                rows.push(BlockedRow {
                    id: u.user_id,
                    is_user: true,
                    name: format!("{} {}", user.first_name, user.last_name).trim().to_owned(),
                    username: user.usernames.as_ref().and_then(|n| n.active_usernames.first().cloned()).unwrap_or_default(),
                    avatar: user_avatar(shared, client_id, &user),
                });
            }
            MessageSender::Chat(c) => {
                let (name, avatar) = chat_title_avatar(shared, client_id, c.chat_id).await;
                rows.push(BlockedRow { id: c.chat_id, is_user: false, name, username: String::new(), avatar });
            }
        }
    }
    Ok(rows)
}

/// Other devices first by last activity, this one on top.
async fn sessions(client_id: i32) -> Result<Vec<SessionRow>, types::Error> {
    let Sessions::Sessions(list) = functions::get_active_sessions(client_id).await?;
    let mut rows: Vec<SessionRow> = list
        .sessions
        .into_iter()
        .map(|s| SessionRow {
            id: s.id,
            current: s.is_current,
            app: format!("{} {}", s.application_name, s.application_version).trim().to_owned(),
            device: s.device_model,
            platform: format!("{} {}", s.platform, s.system_version).trim().to_owned(),
            location: s.location,
            last_active: s.last_active_date as i64,
        })
        .collect();
    rows.sort_by_key(|r| (!r.current, -r.last_active));
    Ok(rows)
}

/// A user's picture, downloading if needed.
fn user_avatar(shared: &Arc<Shared>, client_id: i32, user: &types::User) -> Avatar {
    let Some(photo) = &user.profile_photo else { return Avatar::default() };
    let avatar = Avatar::of(&photo.small, &photo.minithumbnail);
    if avatar.file.path.is_empty() && !avatar.file.downloading {
        tokio::spawn(fetch_file(shared.clone(), client_id, avatar.file.id, 8));
    }
    avatar
}

/// Title and picture of a chat, from what is known or from TDLib.
async fn chat_title_avatar(shared: &Arc<Shared>, client_id: i32, chat_id: i64) -> (String, Avatar) {
    let title = shared.chat_titles.lock().unwrap().get(&chat_id).cloned();
    let avatar = shared.chat_avatars.lock().unwrap().get(&chat_id).cloned();
    if let (Some(title), Some(avatar)) = (title, avatar) {
        return (title, avatar);
    }
    match functions::get_chat(chat_id, client_id).await {
        Ok(tdlib_rs::enums::Chat::Chat(chat)) => {
            let avatar = chat_avatar(shared, client_id, &chat.photo);
            (chat.title, avatar)
        }
        Err(_) => (String::new(), Avatar::default()),
    }
}

/// One `getChatHistory` call, newest first. A negative `offset` also returns that
/// many messages newer than `from_message_id`.
/// A page of the chat's history, or of one forum topic's when `topic` is not 0.
async fn history_page(
    chat_id: i64,
    topic: i32,
    from_message_id: i64,
    offset: i32,
    client_id: i32,
) -> Result<Vec<types::Message>, types::Error> {
    let Messages::Messages(page) = if topic != 0 {
        functions::get_forum_topic_history(chat_id, topic, from_message_id, offset, HISTORY_PAGE, client_id).await?
    } else {
        functions::get_chat_history(chat_id, from_message_id, offset, HISTORY_PAGE, false, client_id).await?
    };
    let mut messages: Vec<types::Message> = page.messages.into_iter().flatten().collect();
    messages.iter().for_each(kept::remember);
    // Kept deleted messages between the page's ends go back in their places; past
    // its newest end too when that is the chat's newest message.
    if kept::enabled() {
        if let (Some(newest), Some(oldest)) = (messages.first().map(|m| m.id), messages.last().map(|m| m.id)) {
            let last = match functions::get_chat(chat_id, client_id).await {
                Ok(tdlib_rs::enums::Chat::Chat(chat)) => chat.last_message.map_or(0, |m| m.id),
                Err(_) => 0,
            };
            let high = if newest >= last { i64::MAX } else { newest };
            let deleted = kept::deleted_between(chat_id, oldest, high);
            if !deleted.is_empty() {
                messages.extend(deleted.into_iter().filter(|m| topic == 0 || in_topic(m, topic)));
                messages.sort_by(|a, b| b.id.cmp(&a.id));
                messages.dedup_by_key(|m| m.id);
            }
        }
    }
    Ok(messages)
}

/// Where reading stands in a chat, or in one forum topic.
struct ReadState {
    last_read: i64,
    /// The newest message, 0 if none.
    last_id: i64,
    read_outbox: i64,
    unread_count: i32,
    unread_mentions: i32,
    /// The draft's text.
    draft: Option<types::FormattedText>,
}

/// A draft's text, if it is text.
fn draft_text(draft: &Option<types::DraftMessage>) -> Option<types::FormattedText> {
    match &draft.as_ref()?.input_message_text {
        InputMessageContent::InputMessageText(t) => Some(t.text.clone()),
        _ => None,
    }
}

/// A draft on one line, for the chat list.
fn draft_line(draft: &types::DraftMessage) -> String {
    match &draft.input_message_text {
        InputMessageContent::InputMessageText(t) => t.text.text.split_whitespace().collect::<Vec<_>>().join(" "),
        _ => String::new(),
    }
}

/// Formatted text back as the markdown `formatted` reads.
async fn markdown(text: types::FormattedText, client_id: i32) -> String {
    match functions::get_markdown_text(text.clone(), client_id).await {
        Ok(tdlib_rs::enums::FormattedText::FormattedText(md)) => md.text,
        Err(_) => text.text,
    }
}

async fn read_state(chat_id: i64, topic: i32, client_id: i32) -> Result<ReadState, types::Error> {
    if topic != 0 {
        let tdlib_rs::enums::ForumTopic::ForumTopic(t) = functions::get_forum_topic(chat_id, topic, client_id).await?;
        return Ok(ReadState {
            last_read: t.last_read_inbox_message_id,
            last_id: t.last_message.as_ref().map_or(0, |m| m.id),
            read_outbox: t.last_read_outbox_message_id,
            unread_count: t.unread_count,
            unread_mentions: t.unread_mention_count,
            draft: draft_text(&t.draft_message),
        });
    }
    let tdlib_rs::enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await?;
    Ok(ReadState {
        last_read: chat.last_read_inbox_message_id,
        last_id: chat.last_message.as_ref().map_or(0, |m| m.id),
        read_outbox: chat.last_read_outbox_message_id,
        unread_count: chat.unread_count,
        unread_mentions: chat.unread_mention_count,
        draft: draft_text(&chat.draft_message),
    })
}

fn history_source(topic: i32) -> tdlib_rs::enums::MessageSource {
    if topic != 0 {
        tdlib_rs::enums::MessageSource::ForumTopicHistory
    } else {
        tdlib_rs::enums::MessageSource::ChatHistory
    }
}

/// Where a message goes: one forum topic, or the chat itself (also General's place).
fn topic_input(topic: i32) -> Option<tdlib_rs::enums::MessageTopic> {
    (topic != 0 && topic != GENERAL_TOPIC).then(|| {
        tdlib_rs::enums::MessageTopic::Forum(types::MessageTopicForum { forum_topic_id: topic })
    })
}

/// The message belongs to this forum topic; messages without one are General's.
fn in_topic(message: &types::Message, topic: i32) -> bool {
    match &message.topic_id {
        Some(tdlib_rs::enums::MessageTopic::Forum(f)) => f.forum_topic_id == topic,
        None => topic == GENERAL_TOPIC,
        Some(_) => false,
    }
}

/// A chat's picture; the small version starts downloading right away, since the
/// chat list shows it (a few KB each). Progress comes back as `Update::File`.
fn chat_avatar(shared: &Arc<Shared>, client_id: i32, photo: &Option<types::ChatPhotoInfo>) -> Avatar {
    let Some(photo) = photo else { return Avatar::default() };
    let avatar = Avatar::of(&photo.small, &photo.minithumbnail);
    if avatar.file.path.is_empty() && !avatar.file.downloading {
        tokio::spawn(fetch_file(shared.clone(), client_id, avatar.file.id, 1));
    }
    avatar
}

/// Downloads a file and feeds TDLib's answer to the update loop like an
/// `updateFile`, so a file that was already complete shows up too.
async fn fetch_file(shared: Arc<Shared>, client_id: i32, file_id: i32, priority: i32) {
    match functions::download_file(file_id, priority, 0, 0, false, client_id).await {
        Ok(tdlib_rs::enums::File::File(file)) => {
            if let Some(results) = shared.file_results.get() {
                let _ = results.send((Update::File(types::UpdateFile { file }), client_id));
            }
        }
        Err(e) => eprintln!("lunar: download of file {file_id} failed: {} {}", e.code, e.message),
    }
}

/// ~/.local/share/lunar (or $XDG_DATA_HOME/lunar).
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    base.join("lunar")
}

/// One-line text of a message for the chat list.
fn preview(message: &types::Message) -> String {
    // The list shows a single line; drop line breaks here instead of in QML.
    let (_, text, media) = content(&message.content);
    // A document without a caption is best known by its name.
    let text = match media {
        Some(media) if text.is_empty() => media.file_name,
        _ => text,
    };
    text.replace('\n', " ")
}

/// The chat a Telegram link, a mention or a user link points to; `None` when it
/// is not one or cannot be resolved (then it is opened in the browser, if it can be).
async fn link_target(client_id: i32, link: &str) -> Option<types::Chat> {
    use tdlib_rs::enums::{Chat, InternalLinkType, MessageLinkInfo};
    let chat_id = if let Some(id) = link.strip_prefix("lunar:user/") {
        let Chat::Chat(chat) = functions::create_private_chat(id.parse().ok()?, false, client_id).await.ok()?;
        return Some(chat);
    } else if let Some(name) = link.strip_prefix("lunar:mention/") {
        let Chat::Chat(chat) = functions::search_public_chat(name.to_owned(), client_id).await.ok()?;
        return Some(chat);
    } else {
        match functions::get_internal_link_type(link.to_owned(), client_id).await.ok()? {
            InternalLinkType::PublicChat(p) => {
                let Chat::Chat(chat) = functions::search_public_chat(p.chat_username, client_id).await.ok()?;
                return Some(chat);
            }
            InternalLinkType::Message(m) => {
                let MessageLinkInfo::MessageLinkInfo(info) =
                    functions::get_message_link_info(m.url, client_id).await.ok()?;
                info.chat_id
            }
            InternalLinkType::SavedMessages => {
                let User::User(me) = functions::get_me(client_id).await.ok()?;
                let Chat::Chat(chat) = functions::create_private_chat(me.id, false, client_id).await.ok()?;
                return Some(chat);
            }
            _ => 0,
        }
    };
    if chat_id == 0 {
        return None;
    }
    let Chat::Chat(chat) = functions::get_chat(chat_id, client_id).await.ok()?;
    Some(chat)
}

/// What the browser can open for a link Lunar could not: web pages and mail as
/// they are, a mention as its t.me page; nothing for `tg:` and user links.
fn external_url(link: &str) -> Option<String> {
    if let Some(name) = link.strip_prefix("lunar:mention/") {
        return Some(format!("https://t.me/{name}"));
    }
    let lower = link.to_ascii_lowercase();
    ["http://", "https://", "mailto:", "tel:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
        .then(|| link.to_owned())
}

/// The formatted text of a message (its text or caption).
fn content_formatted(content: &MessageContent) -> Option<&types::FormattedText> {
    match content {
        MessageContent::MessageText(m) => Some(&m.text),
        MessageContent::MessagePhoto(m) => Some(&m.caption),
        MessageContent::MessageVideo(m) => Some(&m.caption),
        MessageContent::MessageAnimation(m) => Some(&m.caption),
        MessageContent::MessageDocument(m) => Some(&m.caption),
        MessageContent::MessageAudio(m) => Some(&m.caption),
        MessageContent::MessageVoiceNote(m) => Some(&m.caption),
        _ => None,
    }
}

/// Custom emoji in a message's text and reactions; starts fetching new ones.
fn message_emoji_ids(message: &types::Message) -> Vec<i64> {
    let mut ids: Vec<i64> = content_formatted(&message.content).map(text_emoji_ids).unwrap_or_default();
    if let Some(reactions) = message.interaction_info.as_ref().and_then(|i| i.reactions.as_ref()) {
        ids.extend(reactions.reactions.iter().filter_map(|r| ReactionKey::of(&r.r#type)).map(|k| k.custom_id()).filter(|&id| id != 0));
    }
    want_custom_emoji(ids.clone());
    ids
}

fn content_html(content: &MessageContent) -> String {
    content_formatted(content).map(formatted_html).unwrap_or_default()
}

/// Rich text collapses runs of spaces; repeated ones become non-breaking.
fn escape_html(text: &str, out: &mut String) {
    for c in text.chars() {
        let after_space = out.ends_with(' ') || out.ends_with("&nbsp;") || out.ends_with("<br>") || out.is_empty();
        match c {
            ' ' if after_space => out.push_str("&nbsp;"),
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("<br>"),
            _ => out.push(c),
        }
    }
}

/// Qt rich text for a message with links or formatting; "" when it has neither,
/// so plain text stays plain. Links: `href` is the address to open; a link whose
/// text hides its address is `lunar:open?<address>` so the UI can ask first.
/// Mentions link to `lunar:mention/<username>` or `lunar:user/<id>`.
pub fn formatted_html(text: &types::FormattedText) -> String {
    use tdlib_rs::enums::TextEntityType as T;
    if text.entities.is_empty() {
        return String::new();
    }
    // Entity offsets count UTF-16 code units.
    let units: Vec<u16> = text.text.encode_utf16().collect();
    let slice = |offset: i32, length: i32| -> String {
        let start = (offset.max(0) as usize).min(units.len());
        let end = ((offset + length).max(0) as usize).min(units.len()).max(start);
        String::from_utf16_lossy(&units[start..end])
    };
    // (open tag, close tag) per entity; entities Lunar does not style are skipped.
    let mut tags: Vec<(usize, usize, String, &'static str)> = Vec::new();
    for entity in &text.entities {
        let shown = slice(entity.offset, entity.length);
        let link = |href: String| {
            let mut escaped = String::new();
            escape_html(&href, &mut escaped);
            (format!("<a href=\"{escaped}\">"), "</a>")
        };
        let (open, close) = match &entity.r#type {
            T::Url => {
                let href = if shown.contains("://") { shown.clone() } else { format!("https://{shown}") };
                link(href)
            }
            T::TextUrl(t) => {
                // The text does not show where the link goes.
                let plain = t.url.trim_end_matches('/');
                let visible = shown.trim().trim_end_matches('/');
                if plain.ends_with(visible) && !visible.is_empty() {
                    link(t.url.clone())
                } else {
                    link(format!("lunar:open?{}", t.url))
                }
            }
            T::EmailAddress => link(format!("mailto:{shown}")),
            T::PhoneNumber => link(format!("tel:{}", shown.replace([' ', '-', '(', ')'], ""))),
            T::Mention => link(format!("lunar:mention/{}", shown.trim_start_matches('@'))),
            T::MentionName(m) => link(format!("lunar:user/{}", m.user_id)),
            T::Bold => ("<b>".to_owned(), "</b>"),
            T::Italic => ("<i>".to_owned(), "</i>"),
            T::Underline => ("<u>".to_owned(), "</u>"),
            T::Strikethrough => ("<s>".to_owned(), "</s>"),
            T::Code => ("<code>".to_owned(), "</code>"),
            // Not <pre> / <blockquote>: Qt's rich text gives the text after such a
            // block the format of a link that starts it.
            T::Pre | T::PreCode(_) => ("<code style=\"white-space:pre-wrap\">".to_owned(), "</code>"),
            T::BlockQuote | T::ExpandableBlockQuote => ("<i>".to_owned(), "</i>"),
            // See `render_custom_emoji`.
            T::CustomEmoji(c) => (format!("\u{E000}{}\u{E002}", c.custom_emoji_id), "\u{E003}"),
            _ => continue,
        };
        let start = (entity.offset.max(0) as usize).min(units.len());
        let end = ((entity.offset + entity.length).max(0) as usize).min(units.len());
        if end > start {
            tags.push((start, end, open, close));
        }
    }
    if tags.is_empty() {
        return String::new();
    }
    // Outer entities first where several start together, so tags nest.
    tags.sort_by_key(|t| (t.0, std::cmp::Reverse(t.1)));
    let mut out = String::new();
    let mut open: Vec<usize> = Vec::new(); // indexes into `tags`, innermost last
    let mut next = 0;
    let mut pos = 0;
    let boundaries = {
        let mut b: Vec<usize> = tags.iter().flat_map(|t| [t.0, t.1]).collect();
        b.push(units.len());
        b.sort_unstable();
        b.dedup();
        b
    };
    for boundary in boundaries {
        if boundary > pos {
            escape_html(&String::from_utf16_lossy(&units[pos..boundary]), &mut out);
            pos = boundary;
        }
        // Close what ends here; reopen what was cut by an overlapping entity.
        let mut reopen = Vec::new();
        while let Some(&top) = open.last() {
            if open.iter().all(|&i| tags[i].1 > pos) {
                break;
            }
            open.pop();
            out.push_str(tags[top].3);
            if tags[top].1 > pos {
                reopen.push(top);
            }
        }
        for i in reopen.into_iter().rev() {
            out.push_str(&tags[i].2);
            open.push(i);
        }
        while next < tags.len() && tags[next].0 == pos {
            out.push_str(&tags[next].2);
            open.push(next);
            next += 1;
        }
    }
    while let Some(i) = open.pop() {
        out.push_str(tags[i].3);
    }
    out
}

/// Thumbnails smaller than this (longest side) get a frame from the video.
const SHARP_PREVIEW: i32 = 360;

/// Thumbnails Qt can show (videos may have MPEG4 ones).
fn readable_thumbnail(t: &types::Thumbnail) -> bool {
    use tdlib_rs::enums::ThumbnailFormat;
    matches!(t.format, ThumbnailFormat::Jpeg | ThumbnailFormat::Png | ThumbnailFormat::Webp | ThumbnailFormat::Gif)
}

/// Kind, text (the text itself, a caption, a file name or a sticker emoji) and
/// media of a message. Labels like "Photo" are left to the (translated) UI.
fn content(content: &MessageContent) -> (MessageKind, String, Option<Media>) {
    let mini = |m: &Option<types::Minithumbnail>| m.as_ref().map(|m| m.data.clone()).unwrap_or_default();
    let thumb = |t: &Option<types::Thumbnail>| {
        t.as_ref().filter(|t| readable_thumbnail(t)).map(|t| FileState::of(&t.file)).unwrap_or_default()
    };
    // Below this the preview looks soft in a bubble: take a frame from the video.
    let blurry = |t: &Option<types::Thumbnail>| !t.as_ref().is_some_and(|t| readable_thumbnail(t) && t.width.max(t.height) >= SHARP_PREVIEW);
    match content {
        MessageContent::MessageText(m) => (MessageKind::Text, m.text.text.clone(), None),
        MessageContent::MessagePhoto(m) => {
            // The largest size that still fits a chat bubble (and the viewer) well.
            let sizes = &m.photo.sizes;
            let size = sizes
                .iter()
                .filter(|s| s.width.max(s.height) <= 1280)
                .last()
                .or(sizes.last());
            let media = size.map(|size| Media {
                file: FileState::of(&size.photo),
                mini: mini(&m.photo.minithumbnail),
                width: size.width,
                height: size.height,
                ..Default::default()
            });
            (MessageKind::Photo, m.caption.text.clone(), media)
        }
        MessageContent::MessageVideo(m) => {
            let v = &m.video;
            // A cover the sender picked is a real photo: sharper than the thumbnail.
            let cover = m.cover.as_ref().and_then(|c| c.sizes.iter().filter(|s| s.width.max(s.height) <= 1280).last());
            let sharp_cover = cover.is_some_and(|c| c.width.max(c.height) >= SHARP_PREVIEW);
            let media = Media {
                file: FileState::of(&v.video),
                thumb: cover.map(|c| FileState::of(&c.photo)).unwrap_or_else(|| thumb(&v.thumbnail)),
                frame_source: (!sharp_cover && blurry(&v.thumbnail)).then(|| v.video.clone()),
                mini: mini(&v.minithumbnail),
                width: v.width,
                height: v.height,
                duration: v.duration,
                file_name: v.file_name.clone(),
                ..Default::default()
            };
            (MessageKind::Video, m.caption.text.clone(), Some(media))
        }
        MessageContent::MessageAnimation(m) => {
            let a = &m.animation;
            let media = Media {
                file: FileState::of(&a.animation),
                thumb: thumb(&a.thumbnail),
                frame_source: blurry(&a.thumbnail).then(|| a.animation.clone()),
                mini: mini(&a.minithumbnail),
                width: a.width,
                height: a.height,
                duration: a.duration,
                file_name: a.file_name.clone(),
                ..Default::default()
            };
            (MessageKind::Animation, m.caption.text.clone(), Some(media))
        }
        MessageContent::MessageVideoNote(m) => {
            let v = &m.video_note;
            let media = Media {
                file: FileState::of(&v.video),
                thumb: thumb(&v.thumbnail),
                frame_source: blurry(&v.thumbnail).then(|| v.video.clone()),
                mini: mini(&v.minithumbnail),
                width: v.length,
                height: v.length,
                duration: v.duration,
                ..Default::default()
            };
            (MessageKind::VideoNote, String::new(), Some(media))
        }
        MessageContent::MessageDocument(m) => {
            let d = &m.document;
            let media = Media {
                file: FileState::of(&d.document),
                thumb: thumb(&d.thumbnail),
                mini: mini(&d.minithumbnail),
                file_name: d.file_name.clone(),
                ..Default::default()
            };
            (MessageKind::Document, m.caption.text.clone(), Some(media))
        }
        MessageContent::MessageAudio(m) => {
            let a = &m.audio;
            let name = match (a.performer.is_empty(), a.title.is_empty()) {
                (false, false) => format!("{} — {}", a.performer, a.title),
                (true, false) => a.title.clone(),
                _ => a.file_name.clone(),
            };
            let media = Media {
                file: FileState::of(&a.audio),
                thumb: thumb(&a.album_cover_thumbnail),
                mini: mini(&a.album_cover_minithumbnail),
                duration: a.duration,
                file_name: name,
                ..Default::default()
            };
            (MessageKind::Audio, m.caption.text.clone(), Some(media))
        }
        MessageContent::MessageVoiceNote(m) => {
            let v = &m.voice_note;
            let media = Media {
                file: FileState::of(&v.voice),
                duration: v.duration,
                waveform: unpack_waveform(&base64_decode(&v.waveform)),
                ..Default::default()
            };
            (MessageKind::Voice, m.caption.text.clone(), Some(media))
        }
        MessageContent::MessageSticker(m) => {
            let st = &m.sticker;
            let media = Media {
                file: FileState::of(&st.sticker),
                thumb: thumb(&st.thumbnail),
                width: st.width,
                height: st.height,
                animated: !matches!(st.format, tdlib_rs::enums::StickerFormat::Webp),
                lottie: matches!(st.format, tdlib_rs::enums::StickerFormat::Tgs),
                ..Default::default()
            };
            (MessageKind::Sticker, st.emoji.clone(), Some(media))
        }
        MessageContent::MessagePoll(m) => (MessageKind::Poll, m.poll.question.text.clone(), None),
        _ => (MessageKind::Other, String::new(), None),
    }
}

/// What to send for a local file, by its extension; TDLib still detects GIFs
/// and the like from the content.
/// Most items Telegram allows in one album.
const ALBUM_MAX: usize = 10;

fn file_extension(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Sent as a photo or a video (see `input_file_content`).
fn is_visual(path: &str) -> bool {
    matches!(file_extension(path).as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp" | "mp4" | "mov" | "mkv" | "webm" | "m4v")
}

/// Text typed by the user with its markdown turned into entities. TDLib's
/// `parseMarkdown` is lenient: text without markup comes back unchanged.
async fn formatted(text: String, client_id: i32) -> types::FormattedText {
    let plain = types::FormattedText { text, entities: Vec::new() };
    match functions::parse_markdown(plain.clone(), client_id).await {
        Ok(tdlib_rs::enums::FormattedText::FormattedText(parsed)) => parsed,
        Err(_) => plain,
    }
}

fn reply_input(reply_to: i64) -> Option<tdlib_rs::enums::InputMessageReplyTo> {
    (reply_to != 0).then(|| {
        tdlib_rs::enums::InputMessageReplyTo::Message(types::InputMessageReplyToMessage {
            message_id: reply_to,
            quote: None,
            checklist_task_id: 0,
        })
    })
}

fn input_file_content(path: String, caption: types::FormattedText) -> InputMessageContent {
    let caption = (!caption.text.is_empty()).then_some(caption);
    let extension = file_extension(&path);
    let file = tdlib_rs::enums::InputFile::Local(types::InputFileLocal { path });
    match extension.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "bmp" => {
            InputMessageContent::InputMessagePhoto(types::InputMessagePhoto {
                photo: file,
                thumbnail: None,
                added_sticker_file_ids: Vec::new(),
                width: 0,
                height: 0,
                caption,
                show_caption_above_media: false,
                self_destruct_type: None,
                has_spoiler: false,
            })
        }
        "mp4" | "mov" | "mkv" | "webm" | "m4v" => {
            InputMessageContent::InputMessageVideo(types::InputMessageVideo {
                video: file,
                thumbnail: None,
                cover: None,
                start_timestamp: 0,
                added_sticker_file_ids: Vec::new(),
                duration: 0,
                width: 0,
                height: 0,
                supports_streaming: true,
                caption,
                show_caption_above_media: false,
                self_destruct_type: None,
                has_spoiler: false,
            })
        }
        _ => InputMessageContent::InputMessageDocument(types::InputMessageDocument {
            document: file,
            thumbnail: None,
            disable_content_type_detection: false,
            caption,
        }),
    }
}

#[cfg(test)]
mod html_tests {
    use super::*;

    #[test]
    fn custom_emoji_falls_back_then_shows_picture() {
        let text = types::FormattedText {
            text: "hi 😀!".into(),
            entities: vec![entity(3, 2, T::CustomEmoji(types::TextEntityTypeCustomEmoji { custom_emoji_id: 42 }))],
        };
        let html = formatted_html(&text);
        assert_eq!(render_custom_emoji(&html, 20), "hi 😀!");
        custom_emoji_store().lock().unwrap().insert(42, CustomEmoji { fallback: "😀".into(), image: "/tmp/e.webp".into() });
        assert_eq!(render_custom_emoji(&html, 20), "hi <img src=\"file:///tmp/e.webp\" width=\"20\" height=\"20\" align=\"middle\">!");
    }
    use tdlib_rs::enums::TextEntityType as T;

    fn entity(offset: i32, length: i32, r#type: T) -> types::TextEntity {
        types::TextEntity { offset, length, r#type }
    }

    #[test]
    fn plain_text_stays_plain() {
        let text = types::FormattedText { text: "hi".into(), entities: vec![] };
        assert_eq!(formatted_html(&text), "");
    }

    #[test]
    fn links_and_nesting() {
        // "Привіт 👋 @lunar, see example.com <b>" with bold over "see example.com".
        let text = types::FormattedText {
            text: "Привіт 👋 @lunar, see example.com <b>\nnext".into(),
            entities: vec![
                entity(10, 6, T::Mention),
                entity(18, 15, T::Bold),
                entity(22, 11, T::Url),
            ],
        };
        assert_eq!(
            formatted_html(&text),
            "Привіт 👋 <a href=\"lunar:mention/lunar\">@lunar</a>, <b>see <a href=\"https://example.com\">example.com</a></b> &lt;b&gt;<br>next"
        );
    }

    #[test]
    fn hidden_and_overlapping() {
        let text = types::FormattedText {
            text: "click here now".into(),
            entities: vec![
                entity(0, 10, T::TextUrl(types::TextEntityTypeTextUrl { url: "https://evil.example/?a=1&b=2".into() })),
                entity(6, 8, T::Italic),
            ],
        };
        assert_eq!(
            formatted_html(&text),
            "<a href=\"lunar:open?https://evil.example/?a=1&amp;b=2\">click <i>here</i></a><i> now</i>"
        );
    }
}

#[cfg(test)]
mod access_tests {
    use super::*;

    fn perms(text: bool, photos: bool) -> types::ChatPermissions {
        types::ChatPermissions { can_send_basic_messages: text, can_send_photos: photos, ..Default::default() }
    }
    fn admin(post: bool) -> ChatMemberStatus {
        ChatMemberStatus::Administrator(types::ChatMemberStatusAdministrator {
            custom_title: String::new(),
            can_be_edited: false,
            rights: types::ChatAdministratorRights { can_post_messages: post, ..Default::default() },
        })
    }
    fn member() -> ChatMemberStatus {
        ChatMemberStatus::Member(types::ChatMemberStatusMember { member_until_date: 0 })
    }

    #[test]
    fn channels() {
        let p = perms(true, true);
        let reader = group_access(true, &member(), &p, true);
        assert_eq!((reader.can_send, reader.restriction), (false, Restriction::ReadOnly));
        assert!(group_access(true, &admin(true), &p, true).can_send);
        assert!(!group_access(true, &admin(false), &p, true).can_send);
        let left = group_access(true, &ChatMemberStatus::Left, &p, true);
        assert_eq!((left.can_join, left.restriction), (true, Restriction::NotMember));
    }

    #[test]
    fn groups() {
        let closed = group_access(false, &member(), &perms(false, false), true);
        assert_eq!((closed.can_send, closed.restriction), (false, Restriction::Restricted));
        let photos_only = group_access(false, &member(), &perms(false, true), true);
        assert_eq!((photos_only.can_send, photos_only.can_send_media), (false, true));
        // Admins ignore the group's restrictions.
        assert!(group_access(false, &admin(false), &perms(false, false), true).can_send);
        let banned = group_access(false, &ChatMemberStatus::Banned(types::ChatMemberStatusBanned { banned_until_date: 0 }), &perms(true, true), true);
        assert_eq!(banned.restriction, Restriction::Banned);
        // A discussion group that lets non-members write.
        let open = group_access(false, &ChatMemberStatus::Left, &perms(true, true), false);
        assert!(open.can_send && open.can_join);
    }
}

#[cfg(test)]
mod waveform_tests {
    use super::*;

    #[test]
    fn base64_round_trip() {
        for bytes in [&b""[..], b"a", b"ab", b"abc", b"abcd", &[0, 255, 7, 31, 200]] {
            assert_eq!(base64_decode(&base64_encode(bytes)), bytes);
        }
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_decode("TWE="), b"Ma");
    }

    #[test]
    fn waveform_round_trip() {
        let values: Vec<u8> = (0..100).map(|i| (i * 7 % 32) as u8).collect();
        let packed = pack_waveform(&values);
        assert_eq!(packed.len(), 63);
        assert_eq!(&unpack_waveform(&packed)[..100], &values[..]);
    }
}

#[cfg(test)]
mod picker_animation_tests {
    use super::*;

    fn ffmpeg(args: &[&str]) -> bool {
        std::process::Command::new("ffmpeg").args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).status().is_ok_and(|s| s.success())
    }

    /// Frames and whether the first one keeps transparency, read back with ffprobe.
    fn probe(webp: &str) -> (u32, u32) {
        let out = std::process::Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0", webp])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let mut parts = text.trim().split(',').map(|n| n.parse().unwrap_or(0));
        (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
    }

    #[tokio::test]
    async fn sticker_and_gif_become_small_webps() {
        if !ffmpeg(&["-version"]) {
            return;
        }
        let dir = std::env::temp_dir().join(format!("lunar-picker-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: tests in this module do not read the variable concurrently.
        unsafe { std::env::set_var("XDG_DATA_HOME", &dir) };
        let webm = dir.join("sticker.webm");
        let mp4 = dir.join("gif.mp4");
        assert!(ffmpeg(&["-f", "lavfi", "-i", "color=c=red@0.5:size=512x512:rate=30,format=yuva420p", "-t", "1",
            "-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p", webm.to_str().unwrap()]));
        assert!(ffmpeg(&["-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30", "-t", "1", "-pix_fmt", "yuv420p", mp4.to_str().unwrap()]));

        let sticker = small_animation(webm.to_str().unwrap()).await.expect("sticker preview");
        let gif = small_animation(mp4.to_str().unwrap()).await.expect("gif preview");
        assert_eq!(probe(&sticker), (PICKER_SIDE, PICKER_SIDE));
        assert_eq!(probe(&gif).0, PICKER_SIDE);
        // Made once: the second call finds it.
        assert_eq!(small_animation(mp4.to_str().unwrap()).await.as_deref(), Some(gif.as_str()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
