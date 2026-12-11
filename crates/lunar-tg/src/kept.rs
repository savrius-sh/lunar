//! Deleted messages that stay readable (off unless the user turns it on).
//!
//! TDLib only says which messages were deleted, after it has dropped them. So
//! while this is on, Lunar keeps its own copy of every message it receives or
//! loads, for `WINDOW` days, in `kept/messages.sqlite` under the data folder.
//! When a message is deleted for good, its copy is marked deleted and kept,
//! with hard links (or copies) of its downloaded files in `kept/files`; the
//! chat goes on showing it, marked as deleted.
//!
//! Telegram's API terms forbid keeping self-destructing content, so secret
//! chats, messages with a self-destruct or auto-delete timer and protected
//! content (`can_be_saved` false) are never copied. Messages the user deletes
//! in Lunar go for real. Turning this off deletes everything kept.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use flate2::Compression;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use tdlib_rs::types;

/// How long copies of messages that are not deleted are kept, in seconds.
const WINDOW: i64 = 7 * 24 * 3600;

/// The open database while keeping is on.
static DB: Mutex<Option<Connection>> = Mutex::new(None);

fn dir() -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = tests::DIR.with(|d| d.borrow().clone()) {
        return dir;
    }
    crate::data_dir().join("kept")
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn open(path: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open(path)?;
    db.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         CREATE TABLE IF NOT EXISTS messages (
             chat_id INTEGER NOT NULL,
             id INTEGER NOT NULL,
             date INTEGER NOT NULL,
             deleted_at INTEGER NOT NULL DEFAULT 0,
             data BLOB NOT NULL,
             PRIMARY KEY (chat_id, id)
         ) WITHOUT ROWID;",
    )?;
    Ok(db)
}

/// Turns keeping on or off. Off closes the database and deletes all that was kept.
pub fn set_enabled(on: bool) {
    let mut db = DB.lock().unwrap();
    if on {
        if db.is_none() {
            let _ = std::fs::create_dir_all(dir().join("files"));
            match open(&dir().join("messages.sqlite")) {
                Ok(conn) => *db = Some(conn),
                Err(e) => eprintln!("lunar: cannot open kept messages: {e}"),
            }
        }
    } else {
        *db = None;
        let _ = std::fs::remove_dir_all(dir());
    }
}

pub fn enabled() -> bool {
    DB.lock().unwrap().is_some()
}

/// Secret chats' ids sit around -2·10¹² (`secret_chat_id`), clear of channels'.
fn is_secret_chat(chat_id: i64) -> bool {
    (chat_id + 2_000_000_000_000).abs() <= i32::MAX as i64 + 1
}

/// Whether a message may be copied at all (see the module's notes).
fn may_keep(message: &types::Message) -> bool {
    use tdlib_rs::enums::MessageContent as C;
    !is_secret_chat(message.chat_id)
        && message.can_be_saved
        && message.self_destruct_type.is_none()
        && message.auto_delete_in == 0.0
        && message.sending_state.is_none()
        && message.scheduling_state.is_none()
        && message.id > 0
        && !matches!(
            message.content,
            C::MessageExpiredPhoto | C::MessageExpiredVideo | C::MessageExpiredVideoNote | C::MessageExpiredVoiceNote
        )
}

fn pack(value: &Value) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), Compression::fast());
    let _ = encoder.write_all(value.to_string().as_bytes());
    encoder.finish().unwrap_or_default()
}

fn unpack(data: &[u8]) -> Option<Value> {
    use std::io::Read;
    let mut text = String::new();
    flate2::read::ZlibDecoder::new(data).read_to_string(&mut text).ok()?;
    serde_json::from_str(&text).ok()
}

/// Keeps (or refreshes) a copy of a message, unless it is already marked deleted.
pub fn remember(message: &types::Message) {
    let db = DB.lock().unwrap();
    let Some(db) = db.as_ref() else { return };
    if !may_keep(message) || (message.date as i64) < now() - WINDOW {
        return;
    }
    let Ok(value) = serde_json::to_value(message) else { return };
    store(db, message.chat_id, message.id, message.date as i64, &value);
}

fn store(db: &Connection, chat_id: i64, id: i64, date: i64, value: &Value) {
    let result = db.execute(
        "INSERT INTO messages (chat_id, id, date, data) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (chat_id, id) DO UPDATE SET data = excluded.data WHERE deleted_at = 0",
        params![chat_id, id, date, pack(value)],
    );
    if let Err(e) = result {
        eprintln!("lunar: cannot keep message {chat_id}/{id}: {e}");
    }
}

/// An edit: the copy gets the new content.
pub fn update_content(chat_id: i64, id: i64, content: &tdlib_rs::enums::MessageContent) {
    let db = DB.lock().unwrap();
    let Some(db) = db.as_ref() else { return };
    let Some((date, mut value)) = load(db, chat_id, id, false) else { return };
    let Ok(content) = serde_json::to_value(content) else { return };
    value["content"] = content;
    store(db, chat_id, id, date, &value);
}

fn load(db: &Connection, chat_id: i64, id: i64, deleted: bool) -> Option<(i64, Value)> {
    let sql = if deleted {
        "SELECT date, data FROM messages WHERE chat_id = ?1 AND id = ?2 AND deleted_at > 0"
    } else {
        "SELECT date, data FROM messages WHERE chat_id = ?1 AND id = ?2 AND deleted_at = 0"
    };
    let row: Option<(i64, Vec<u8>)> =
        db.query_row(sql, params![chat_id, id], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok()?;
    let (date, data) = row?;
    Some((date, unpack(&data)?))
}

/// The user deleted these in Lunar: they go for real, with their kept files.
pub fn forget(chat_id: i64, ids: &[i64]) {
    let db = DB.lock().unwrap();
    let Some(db) = db.as_ref() else { return };
    let files = dir().join("files");
    for &id in ids {
        if let Some((_, value)) = load(db, chat_id, id, true) {
            remove_files(&value, &files);
        }
        let _ = db.execute("DELETE FROM messages WHERE chat_id = ?1 AND id = ?2", params![chat_id, id]);
    }
}

/// Deletes the files under `files` that a kept message points to.
fn remove_files(value: &Value, files: &Path) {
    match value {
        Value::Object(map) => {
            if let Some(path) = map.get("local").and_then(|l| l["path"].as_str()) {
                if Path::new(path).starts_with(files) {
                    let _ = std::fs::remove_file(path);
                }
            }
            map.values().for_each(|item| remove_files(item, files));
        }
        Value::Array(items) => items.iter().for_each(|item| remove_files(item, files)),
        _ => {}
    }
}

/// Messages deleted for good: their copies are marked deleted and returned (with
/// their files kept), to be shown instead of removed. Ids without a copy are not
/// in the answer.
pub fn mark_deleted(chat_id: i64, ids: &[i64]) -> Vec<types::Message> {
    let db = DB.lock().unwrap();
    let Some(db) = db.as_ref() else { return Vec::new() };
    let files = dir().join("files");
    let mut kept = Vec::new();
    for &id in ids {
        let Some((_, mut value)) = load(db, chat_id, id, false) else { continue };
        keep_files(&mut value, &files);
        let result = db.execute(
            "UPDATE messages SET deleted_at = ?3, data = ?4 WHERE chat_id = ?1 AND id = ?2",
            params![chat_id, id, now(), pack(&value)],
        );
        if result.is_err() {
            continue;
        }
        if let Ok(message) = serde_json::from_value(value) {
            kept.push(message);
        }
    }
    kept
}

/// Kept deleted messages of a chat with ids in `low..=high`, newest first.
pub fn deleted_between(chat_id: i64, low: i64, high: i64) -> Vec<types::Message> {
    let db = DB.lock().unwrap();
    let Some(db) = db.as_ref() else { return Vec::new() };
    let Ok(mut query) = db.prepare(
        "SELECT data FROM messages WHERE chat_id = ?1 AND deleted_at > 0 AND id BETWEEN ?2 AND ?3 ORDER BY id DESC",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = query.query_map(params![chat_id, low, high], |r| r.get::<_, Vec<u8>>(0)) else { return Vec::new() };
    rows.flatten().filter_map(|data| serde_json::from_value(unpack(&data)?).ok()).collect()
}

/// Whether this message is a kept deleted one.
pub fn is_deleted(chat_id: i64, id: i64) -> bool {
    let db = DB.lock().unwrap();
    let Some(db) = db.as_ref() else { return false };
    db.query_row("SELECT 1 FROM messages WHERE chat_id = ?1 AND id = ?2 AND deleted_at > 0", params![chat_id, id], |_| Ok(()))
        .optional()
        .ok()
        .flatten()
        .is_some()
}

/// Drops copies of messages, not deleted, that are older than `WINDOW`.
pub fn trim() {
    let db = DB.lock().unwrap();
    let Some(db) = db.as_ref() else { return };
    let _ = db.execute("DELETE FROM messages WHERE deleted_at = 0 AND date < ?1", params![now() - WINDOW]);
}

/// Every file of a message (TDLib's `file` objects, wherever they are in it):
/// downloaded ones are linked (or copied) into `files` and point there; the rest
/// lose their local part. All get id 0, since TDLib's file ids are only good for
/// one run, and nothing should try to download them.
fn keep_files(value: &mut Value, files: &Path) {
    match value {
        Value::Object(map) => {
            if map.contains_key("local") && map.contains_key("remote") && map.contains_key("id") {
                let completed = map["local"]["is_downloading_completed"].as_bool().unwrap_or(false);
                let path = map["local"]["path"].as_str().unwrap_or("").to_string();
                let unique = map["remote"]["unique_id"].as_str().unwrap_or("").to_string();
                let kept = if completed && !path.is_empty() { keep_file(Path::new(&path), &unique, files) } else { None };
                map.insert("id".into(), Value::from(0));
                let local = &mut map["local"];
                local["can_be_downloaded"] = Value::from(false);
                local["is_downloading_active"] = Value::from(false);
                match kept {
                    Some(kept) => local["path"] = Value::from(kept),
                    None => {
                        local["path"] = Value::from("");
                        local["is_downloading_completed"] = Value::from(false);
                        local["downloaded_size"] = Value::from(0);
                        local["downloaded_prefix_size"] = Value::from(0);
                    }
                }
                return;
            }
            for item in map.values_mut() {
                keep_files(item, files);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| keep_files(item, files)),
        _ => {}
    }
}

/// A hard link when the file is on the same disk (instant, no space), else a copy.
fn keep_file(path: &Path, unique: &str, files: &Path) -> Option<String> {
    let name: String = unique.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    let name = if name.is_empty() { format!("{}", now()) } else { name };
    let extension = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let target = files.join(format!("{name}{extension}"));
    if !target.exists() && std::fs::hard_link(path, &target).is_err() {
        std::fs::copy(path, &target).ok()?;
    }
    Some(target.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// Instead of the data folder, which other tests change through the environment.
        pub static DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    }
    /// One test at a time may use the shared database.
    static ONE: Mutex<()> = Mutex::new(());

    fn file(id: i32, path: &str, unique: &str) -> types::File {
        types::File {
            id,
            size: 4,
            local: types::LocalFile {
                path: path.into(),
                is_downloading_completed: !path.is_empty(),
                can_be_downloaded: true,
                downloaded_size: 4,
                ..Default::default()
            },
            remote: types::RemoteFile { unique_id: unique.into(), ..Default::default() },
            ..Default::default()
        }
    }

    fn photo_message(chat_id: i64, id: i64, picture: &str) -> types::Message {
        use tdlib_rs::enums::{MessageContent, MessageSender};
        types::Message {
            id,
            sender_id: MessageSender::User(types::MessageSenderUser { user_id: 42 }),
            chat_id,
            sending_state: None,
            scheduling_state: None,
            is_outgoing: false,
            is_pinned: false,
            is_from_offline: false,
            can_be_saved: true,
            has_timestamped_media: false,
            is_channel_post: false,
            is_paid_star_suggested_post: false,
            is_paid_ton_suggested_post: false,
            contains_unread_mention: false,
            date: now() as i32,
            edit_date: 0,
            forward_info: None,
            import_info: None,
            interaction_info: None,
            unread_reactions: Vec::new(),
            fact_check: None,
            suggested_post_info: None,
            reply_to: None,
            topic_id: None,
            self_destruct_type: None,
            self_destruct_in: 0.0,
            auto_delete_in: 0.0,
            via_bot_user_id: 0,
            sender_business_bot_user_id: 0,
            sender_boost_count: 0,
            paid_message_star_count: 0,
            author_signature: String::new(),
            media_album_id: 1234567890123,
            effect_id: 0,
            restriction_info: None,
            summary_language_code: String::new(),
            content: MessageContent::MessagePhoto(types::MessagePhoto {
                photo: types::Photo {
                    sizes: vec![
                        types::PhotoSize { photo: file(7, picture, "AQADsmall"), width: 90, height: 90, ..Default::default() },
                        types::PhotoSize { photo: file(8, "", "AQADbig"), width: 1280, height: 1280, ..Default::default() },
                    ],
                    ..Default::default()
                },
                caption: types::FormattedText { text: "котик".into(), entities: Vec::new() },
                ..Default::default()
            }),
            reply_markup: None,
        }
    }

    #[test]
    fn a_deleted_message_stays_with_its_picture() {
        let _one = ONE.lock().unwrap();
        let base = std::env::temp_dir().join(format!("lunar-kept-flow-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        DIR.with(|d| *d.borrow_mut() = Some(base.join("kept")));
        let picture = base.join("small.jpg");
        std::fs::write(&picture, b"jpeg").unwrap();
        let chat = -1_002_043_618_568;

        // Off: nothing is kept.
        remember(&photo_message(chat, 1 << 20, picture.to_str().unwrap()));
        assert!(mark_deleted(chat, &[1 << 20]).is_empty());

        set_enabled(true);
        remember(&photo_message(chat, 2 << 20, picture.to_str().unwrap()));
        remember(&photo_message(chat, 3 << 20, picture.to_str().unwrap()));
        let mut secret = photo_message(crate::secret_chat_id(9), 4 << 20, "");
        remember(&secret);
        secret.chat_id = chat;
        secret.self_destruct_type = Some(tdlib_rs::enums::MessageSelfDestructType::Immediately);
        secret.id = 5 << 20;
        remember(&secret);

        let kept = mark_deleted(chat, &[2 << 20, 5 << 20, 6 << 20]);
        assert_eq!(kept.len(), 1, "only the plain message has a copy");
        let tdlib_rs::enums::MessageContent::MessagePhoto(photo) = &kept[0].content else { panic!("not a photo") };
        assert_eq!(photo.caption.text, "котик");
        assert_eq!(kept[0].media_album_id, 1234567890123);
        let small = &photo.photo.sizes[0].photo;
        assert_eq!(small.id, 0);
        assert!(small.local.path.starts_with(base.join("kept").to_str().unwrap()));
        assert_eq!(std::fs::read(&small.local.path).unwrap(), b"jpeg");
        assert_eq!(photo.photo.sizes[1].photo.local.path, "");
        // The original may go; the kept file stays.
        std::fs::remove_file(&picture).unwrap();
        assert!(Path::new(&small.local.path).exists());

        assert!(is_deleted(chat, 2 << 20));
        assert!(!is_deleted(chat, 3 << 20));
        assert_eq!(deleted_between(chat, 1, i64::MAX).len(), 1);
        assert!(deleted_between(chat, 3 << 20, i64::MAX).is_empty());

        // Deleting the copy in Lunar removes it and its file.
        forget(chat, &[2 << 20]);
        assert!(!is_deleted(chat, 2 << 20));
        assert!(!Path::new(&small.local.path).exists());

        // Off deletes everything kept.
        set_enabled(false);
        assert!(!base.join("kept").exists());
        DIR.with(|d| *d.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn secret_chats_are_told_apart() {
        assert!(is_secret_chat(crate::secret_chat_id(5)));
        assert!(is_secret_chat(crate::secret_chat_id(i32::MAX)));
        assert!(!is_secret_chat(-1_002_043_618_568));
        assert!(!is_secret_chat(-1_997_852_516_352 + 1));
        assert!(!is_secret_chat(123_456_789));
    }

    #[test]
    fn files_of_a_deleted_message_are_kept_or_dropped() {
        let base = std::env::temp_dir().join(format!("lunar-kept-test-{}", std::process::id()));
        let files = base.join("files");
        std::fs::create_dir_all(&files).unwrap();
        let photo = base.join("photo.jpg");
        std::fs::write(&photo, b"jpeg").unwrap();
        let file = |id: i32, path: &str, done: bool, unique: &str| {
            serde_json::json!({"id": id, "size": 4, "expected_size": 4,
                "local": {"path": path, "can_be_downloaded": true, "is_downloading_active": false,
                          "is_downloading_completed": done, "downloaded_size": 4, "downloaded_prefix_size": 4},
                "remote": {"unique_id": unique}})
        };
        let mut message = serde_json::json!({"content": {"photo": {"sizes": [
            {"photo": file(7, photo.to_str().unwrap(), true, "AQADabc")},
            {"photo": file(8, "", false, "AQADbig")},
        ]}}});
        keep_files(&mut message, &files);
        let sizes = &message["content"]["photo"]["sizes"];
        let kept = sizes[0]["photo"]["local"]["path"].as_str().unwrap();
        assert_eq!(kept, files.join("AQADabc.jpg").to_str().unwrap());
        assert_eq!(std::fs::read(kept).unwrap(), b"jpeg");
        assert_eq!(sizes[0]["photo"]["id"], 0);
        assert_eq!(sizes[1]["photo"]["id"], 0);
        assert_eq!(sizes[1]["photo"]["local"]["path"], "");
        assert_eq!(sizes[1]["photo"]["local"]["can_be_downloaded"], false);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn copies_round_trip_and_get_marked() {
        let db = open(Path::new(":memory:")).unwrap();
        let value = serde_json::json!({"id": 10, "text": "привіт"});
        store(&db, -100, 10, now(), &value);
        store(&db, -100, 11, now(), &serde_json::json!({"id": 11}));
        assert_eq!(load(&db, -100, 10, false).unwrap().1, value);
        db.execute("UPDATE messages SET deleted_at = 1 WHERE id = 10", []).unwrap();
        // A deleted copy is no longer overwritten.
        store(&db, -100, 10, now(), &serde_json::json!({"id": 10, "text": "змінено"}));
        assert_eq!(load(&db, -100, 10, true).unwrap().1, value);
        assert!(load(&db, -100, 11, true).is_none());
    }
}
