//! Qt side: `TgClient` is both the login state machine and the chat list model.
//!
//! QML:
//!     TgClient { id: tg }
//!     ListView { model: tg }          // roles: chatId, title, lastMessage, lastKind, date, unreadCount, isPinned, avatarId, avatarPath, avatarMini,
//!                                     // lastStatus (0 not ours, 1 sent, 2 read, 3 sending, 4 failed)
//!     tg.authState                     // "starting" | "phone" | "code" | "password" | "ready" | ...
//!
//! Notifications: TDLib picks the messages worth one (following the user's Telegram
//! notification settings) → `notificationReceived`; QML decides whether to show it
//! (Lunar's own switch, the chat already in front) and words it → `showNotification`.
//! A click → `notificationClicked`.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;

        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QAbstractListModel]
        #[qproperty(QString, auth_state, cxx_name = "authState")]
        #[qproperty(QString, error_text, cxx_name = "errorText")]
        #[qproperty(bool, busy)]
        #[qproperty(QString, qr_code, cxx_name = "qrCode")]
        #[qproperty(QString, calling_code, cxx_name = "callingCode")]
        /// Interface languages this build has translations for: "en,uk,…".
        #[qproperty(QString, languages, READ, CONSTANT)]
        // Side menu sections, as JSON (see `profile_json` and friends); "" until loaded.
        #[qproperty(QString, profile)]
        #[qproperty(QString, contacts)]
        #[qproperty(QString, calls)]
        #[qproperty(QString, notify_settings, cxx_name = "notifySettings")]
        /// [{chatId, title, muted, avatar}]: chats with
        /// their own notification settings.
        #[qproperty(QString, notify_exceptions, cxx_name = "notifyExceptions")]
        #[qproperty(QString, sessions)]
        /// JSON from `loadPrivacy()`: see `privacy_json`.
        #[qproperty(QString, privacy)]
        /// JSON from `loadBlocked()`: see `blocked_json`.
        #[qproperty(QString, blocked)]
        /// At the "emailcode" step: {email, length}, where the code went.
        #[qproperty(QString, email_code_info, cxx_name = "emailCodeInfo")]
        /// At the password step: {hint, recoveryEmail} ("" each when there is none).
        #[qproperty(QString, password_info, cxx_name = "passwordInfo")]
        /// JSON from `loadTwoStep()` and every change: {hasPassword, hint,
        /// hasRecoveryEmail, pendingEmail, codeLength}; "" until loaded.
        #[qproperty(QString, two_step, cxx_name = "twoStep")]
        /// JSON from `loadStorage()`: see `storage_json`; "" until loaded.
        #[qproperty(QString, storage)]
        /// JSON from `search()`: see `search_json`; "" while there is no query.
        #[qproperty(QString, search_results, cxx_name = "searchResults")]
        /// JSON from `loadChatInfo()`: see `chat_info_json`.
        #[qproperty(QString, chat_info, cxx_name = "chatInfo")]
        /// JSON from `loadMembers()`: {chatId, filter, members: [...]} (members
        /// as in `chatInfo`); "" while loading.
        #[qproperty(QString, chat_members, cxx_name = "chatMembers")]
        /// Unread messages outside muted chats, for the tray.
        #[qproperty(i32, unread_count, cxx_name = "unreadCount")]
        /// Which list the model shows: 0 all chats, -1 the archive, else a folder id.
        #[qproperty(i32, chat_list, cxx_name = "chatList")]
        /// [{id, name, unread}]: the user's chat folders, in their order.
        #[qproperty(QString, folders)]
        type TgClient = super::TgClientRust;
    }

    impl cxx_qt::Threading for TgClient {}

    // Login and paging, called from QML.
    extern "RustQt" {
        #[qinvokable]
        fn start(self: Pin<&mut TgClient>);
        #[qinvokable]
        #[cxx_name = "sendPhone"]
        fn send_phone(self: Pin<&mut TgClient>, phone: &QString);
        #[qinvokable]
        #[cxx_name = "sendCode"]
        fn send_code(self: Pin<&mut TgClient>, code: &QString);
        #[qinvokable]
        #[cxx_name = "sendPassword"]
        fn send_password(self: Pin<&mut TgClient>, password: &QString);
        #[qinvokable]
        #[cxx_name = "requestQr"]
        fn request_qr(self: Pin<&mut TgClient>);
        /// At the "email" step: where Telegram should mail login codes.
        #[qinvokable]
        #[cxx_name = "sendEmail"]
        fn send_email(self: Pin<&mut TgClient>, email: &QString);
        /// At the "emailcode" step: the code from that mail.
        #[qinvokable]
        #[cxx_name = "sendEmailCode"]
        fn send_email_code(self: Pin<&mut TgClient>, code: &QString);
        /// Forgot the password at login: mails a code to the recovery address
        /// (`recoveryCodeSent`).
        #[qinvokable]
        #[cxx_name = "requestPasswordRecovery"]
        fn request_password_recovery(self: Pin<&mut TgClient>);
        /// Logs in with the mailed code, setting a new password ("" for none).
        #[qinvokable]
        #[cxx_name = "recoverPassword"]
        fn recover_password(self: Pin<&mut TgClient>, code: &QString, new_password: &QString, hint: &QString);
        /// Two-step verification settings: fills `twoStep`.
        #[qinvokable]
        #[cxx_name = "loadTwoStep"]
        fn load_two_step(self: Pin<&mut TgClient>);
        /// Saves the profile; `profile` updates, or `profileFailed` says why not.
        #[qinvokable]
        #[cxx_name = "saveProfile"]
        fn save_profile(self: Pin<&mut TgClient>, first_name: &QString, last_name: &QString, bio: &QString, username: &QString);
        /// A local picture (a file:// URL) becomes the profile photo.
        #[qinvokable]
        #[cxx_name = "setProfilePhoto"]
        fn set_profile_photo(self: Pin<&mut TgClient>, url: &QUrl);
        #[qinvokable]
        #[cxx_name = "deleteProfilePhoto"]
        fn delete_profile_photo(self: Pin<&mut TgClient>);
        /// Adds a contact by phone number; `contacts` updates, or `contactFailed`.
        #[qinvokable]
        #[cxx_name = "addContact"]
        fn add_contact(self: Pin<&mut TgClient>, phone: &QString, first_name: &QString, last_name: &QString);
        /// Adds the user whose profile is open; `chatInfo` updates.
        #[qinvokable]
        #[cxx_name = "addUserContact"]
        fn add_user_contact(self: Pin<&mut TgClient>, user_id: f64);
        #[qinvokable]
        #[cxx_name = "removeContact"]
        fn remove_contact(self: Pin<&mut TgClient>, user_id: f64);
        /// Sets, changes or (with `new_password` "") removes the cloud password.
        /// `email` is the recovery address when `set_email`. `twoStep` updates, or
        /// `twoStepFailed` says why not.
        #[qinvokable]
        #[cxx_name = "setPassword"]
        fn set_password(self: Pin<&mut TgClient>, old_password: &QString, new_password: &QString, hint: &QString, set_email: bool, email: &QString);
        /// A new recovery address; Telegram mails it a code (`checkRecoveryCode`).
        #[qinvokable]
        #[cxx_name = "setRecoveryEmail"]
        fn set_recovery_email(self: Pin<&mut TgClient>, password: &QString, email: &QString);
        #[qinvokable]
        #[cxx_name = "checkRecoveryCode"]
        fn check_recovery_code(self: Pin<&mut TgClient>, code: &QString);
        #[qinvokable]
        #[cxx_name = "resendRecoveryCode"]
        fn resend_recovery_code(self: Pin<&mut TgClient>);
        #[qinvokable]
        #[cxx_name = "cancelRecoveryEmail"]
        fn cancel_recovery_email(self: Pin<&mut TgClient>);
        #[qinvokable]
        #[cxx_name = "openSavedMessages"]
        fn open_saved_messages(self: Pin<&mut TgClient>);
        #[qinvokable]
        #[cxx_name = "loadMore"]
        fn load_more(self: Pin<&mut TgClient>);
        /// Shows another chat list: 0 all chats, -1 the archive, else a folder id.
        #[qinvokable]
        #[cxx_name = "selectChatList"]
        fn select_chat_list(self: Pin<&mut TgClient>, list: i32);
        /// A list row shows a chat picture that is not downloaded yet.
        #[qinvokable]
        #[cxx_name = "downloadAvatar"]
        fn download_avatar(self: Pin<&mut TgClient>, file_id: i32);
    }

    // Side menu sections.
    extern "RustQt" {
        #[qinvokable]
        #[cxx_name = "loadProfile"]
        fn load_profile(self: Pin<&mut TgClient>);
        #[qinvokable]
        #[cxx_name = "loadContacts"]
        fn load_contacts(self: Pin<&mut TgClient>);
        #[qinvokable]
        #[cxx_name = "loadCalls"]
        fn load_calls(self: Pin<&mut TgClient>);
        #[qinvokable]
        #[cxx_name = "loadNotifySettings"]
        fn load_notify_settings(self: Pin<&mut TgClient>);
        /// Telegram's default for one kind of chat: 0 private, 1 groups, 2 channels.
        #[qinvokable]
        #[cxx_name = "setNotifyScope"]
        fn set_notify_scope(self: Pin<&mut TgClient>, scope: i32, muted: bool, show_preview: bool);
        /// Mute or unmute one chat, whatever its kind's default says.
        #[qinvokable]
        #[cxx_name = "setChatMuted"]
        fn set_chat_muted(self: Pin<&mut TgClient>, chat_id: f64, muted: bool);
        /// Fills `notifyExceptions`.
        #[qinvokable]
        #[cxx_name = "loadNotifyExceptions"]
        fn load_notify_exceptions(self: Pin<&mut TgClient>);
        /// The chat follows its kind's default again.
        #[qinvokable]
        #[cxx_name = "resetChatNotify"]
        fn reset_chat_notify(self: Pin<&mut TgClient>, chat_id: f64);
        #[qinvokable]
        #[cxx_name = "loadSessions"]
        fn load_sessions(self: Pin<&mut TgClient>);
        #[qinvokable]
        #[cxx_name = "terminateSession"]
        fn terminate_session(self: Pin<&mut TgClient>, session_id: &QString);
        #[qinvokable]
        #[cxx_name = "loadPrivacy"]
        fn load_privacy(self: Pin<&mut TgClient>);
        /// `setting` indexes the `privacy` JSON; level 0 everybody, 1 contacts, 2 nobody.
        #[qinvokable]
        #[cxx_name = "setPrivacyLevel"]
        fn set_privacy_level(self: Pin<&mut TgClient>, setting: i32, level: i32);
        #[qinvokable]
        #[cxx_name = "loadBlocked"]
        fn load_blocked(self: Pin<&mut TgClient>);
        #[qinvokable]
        fn unblock(self: Pin<&mut TgClient>, id: f64, is_user: bool);
        /// What is stored on this computer: fills `storage`.
        #[qinvokable]
        #[cxx_name = "loadStorage"]
        fn load_storage(self: Pin<&mut TgClient>);
        /// Deletes downloaded files of a kind ("photo", "video", ...; "" for all and
        /// Lunar's caches), from one chat or all (0); `storage` updates after.
        #[qinvokable]
        #[cxx_name = "clearStorage"]
        fn clear_storage(self: Pin<&mut TgClient>, category: &QString, chat_id: f64);
        /// Deletes files not opened for `keep_days` days and the oldest past
        /// `max_gb` gigabytes; 0 for no limit.
        #[qinvokable]
        #[cxx_name = "trimStorage"]
        fn trim_storage(self: Pin<&mut TgClient>, keep_days: i32, max_gb: i32);
        /// Messages deleted by others stay readable, marked deleted; off deletes
        /// the copies.
        #[qinvokable]
        #[cxx_name = "keepDeleted"]
        fn keep_deleted(self: Pin<&mut TgClient>, on: bool);
        /// A link clicked in a message: Telegram links and mentions open their chat
        /// (`chatReady`), anything else comes back as `openExternally`.
        /// The next channel with unread posts after `chat_id` in the chat list
        /// (wrapping around), as JSON {chatId, title, unread, avatar}; "" if none.
        #[qinvokable]
        #[cxx_name = "nextChannel"]
        fn next_channel(self: &TgClient, chat_id: f64) -> QString;
        /// Finds chats, public chats and messages: fills `searchResults`. A blank
        /// query clears them; answers to older queries are dropped.
        #[qinvokable]
        fn search(self: Pin<&mut TgClient>, query: &QString);
        /// A chat's profile, or a user's when `user_id` is not 0: fills `chatInfo`.
        #[qinvokable]
        #[cxx_name = "loadChatInfo"]
        fn load_chat_info(self: Pin<&mut TgClient>, chat_id: f64, user_id: f64);
        /// One list of a group's or channel's members: "all", "admins",
        /// "restricted" or "banned", matching `query`; fills `chatMembers`.
        #[qinvokable]
        #[cxx_name = "loadMembers"]
        fn load_members(self: Pin<&mut TgClient>, chat_id: f64, filter: &QString, query: &QString);
        /// Changes a group or channel the account administers (see `manage_action`
        /// for `action` and `value`); `chatInfo` reloads, or `manageFailed` says
        /// why not, or `chatDeleted` follows "delete".
        #[qinvokable]
        #[cxx_name = "manageChat"]
        fn manage_chat(self: Pin<&mut TgClient>, chat_id: f64, action: &QString, value: &QString);
        /// A local picture (a file:// URL) becomes a group's or channel's photo.
        #[qinvokable]
        #[cxx_name = "setChatPhoto"]
        fn set_chat_photo(self: Pin<&mut TgClient>, chat_id: f64, url: &QUrl);
        #[qinvokable]
        #[cxx_name = "openLink"]
        fn open_link(self: Pin<&mut TgClient>, link: &QString);
        /// Starts a secret chat with a user: answered by `chatReady`.
        #[qinvokable]
        #[cxx_name = "startSecretChat"]
        fn start_secret_chat(self: Pin<&mut TgClient>, user_id: f64);
        /// Opens the private chat with a user: answered by `chatReady`.
        #[qinvokable]
        #[cxx_name = "openUserChat"]
        fn open_user_chat(self: Pin<&mut TgClient>, user_id: f64);
        #[qinvokable]
        #[cxx_name = "logOut"]
        fn log_out(self: Pin<&mut TgClient>);
    }

    extern "RustQt" {
        /// A link for the system browser, after `openLink()`.
        /// The login recovery code went to this address (a pattern).
        #[qsignal]
        #[cxx_name = "recoveryCodeSent"]
        fn recovery_code_sent(self: Pin<&mut TgClient>, email: &QString);
        /// A two-step verification change failed: a TDLib error code.
        #[qsignal]
        #[cxx_name = "twoStepFailed"]
        fn two_step_failed(self: Pin<&mut TgClient>, error: &QString);
        /// Saving the profile failed: a TDLib error code (USERNAME_OCCUPIED...).
        #[qsignal]
        #[cxx_name = "profileFailed"]
        fn profile_failed(self: Pin<&mut TgClient>, error: &QString);
        /// A `manageChat()` or `loadMembers()` failed: a TDLib error code.
        #[qsignal]
        #[cxx_name = "manageFailed"]
        fn manage_failed(self: Pin<&mut TgClient>, error: &QString);
        /// A group or channel was deleted with `manageChat(id, "delete", "")`.
        #[qsignal]
        #[cxx_name = "chatDeleted"]
        fn chat_deleted(self: Pin<&mut TgClient>, chat_id: f64);
        /// Adding a contact failed: a TDLib error code or NOT_ON_TELEGRAM.
        #[qsignal]
        #[cxx_name = "contactFailed"]
        fn contact_failed(self: Pin<&mut TgClient>, error: &QString);
        #[qsignal]
        #[cxx_name = "openExternally"]
        fn open_externally(self: Pin<&mut TgClient>, url: &QString);
        /// A chat to open, after `openUserChat()` or `openLink()`.
        #[qsignal]
        #[cxx_name = "chatReady"]
        fn chat_ready(self: Pin<&mut TgClient>, chat_id: f64, title: &QString, avatar_path: &QString, avatar_mini: &QString);
        /// A file finished downloading; pages showing avatars by file id use it.
        #[qsignal]
        #[cxx_name = "fileReady"]
        fn file_ready(self: Pin<&mut TgClient>, file_id: i32, path: &QString);

        /// The chat with oneself, after `openSavedMessages()`.
        #[qsignal]
        #[cxx_name = "savedMessagesReady"]
        fn saved_messages_ready(self: Pin<&mut TgClient>, chat_id: f64);

        /// A message TDLib would notify about. `sender` is "" outside groups;
        /// `showPreview` false: the chat's settings hide the text.
        #[qsignal]
        #[cxx_name = "notificationReceived"]
        fn notification_received(
            self: Pin<&mut TgClient>,
            id: i32,
            chat_id: f64,
            title: &QString,
            sender: &QString,
            kind: &QString,
            text: &QString,
            show_preview: bool,
            avatar_path: &QString,
            silent: bool,
        );
        /// The user clicked a notification: open this chat.
        #[qsignal]
        #[cxx_name = "notificationClicked"]
        fn notification_clicked(
            self: Pin<&mut TgClient>,
            chat_id: f64,
            title: &QString,
            avatar_path: &QString,
            avatar_mini: &QString,
        );
    }

    extern "RustQt" {
        /// Puts up a desktop notification (after `notificationReceived`).
        #[qinvokable]
        #[cxx_name = "showNotification"]
        fn show_notification(
            self: Pin<&mut TgClient>,
            id: i32,
            chat_id: f64,
            title: &QString,
            body: &QString,
            image: &QString,
            silent: bool,
            /// Label of the reply field, "" for none.
            reply_label: &QString,
        );
    }

    unsafe extern "RustQt" {
        #[inherit]
        #[qsignal]
        #[cxx_name = "dataChanged"]
        fn data_changed(self: Pin<&mut TgClient>, top_left: &QModelIndex, bottom_right: &QModelIndex, roles: &QList_i32);
        #[inherit]
        fn index(self: &TgClient, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
    }

    // QAbstractListModel plumbing.
    extern "RustQt" {
        #[inherit]
        #[cxx_name = "beginInsertRows"]
        unsafe fn begin_insert_rows(self: Pin<&mut TgClient>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endInsertRows"]
        unsafe fn end_insert_rows(self: Pin<&mut TgClient>);
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        unsafe fn begin_remove_rows(self: Pin<&mut TgClient>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        unsafe fn end_remove_rows(self: Pin<&mut TgClient>);
        #[inherit]
        #[cxx_name = "beginMoveRows"]
        unsafe fn begin_move_rows(
            self: Pin<&mut TgClient>,
            source_parent: &QModelIndex,
            source_first: i32,
            source_last: i32,
            destination_parent: &QModelIndex,
            destination_child: i32,
        ) -> bool;
        #[inherit]
        #[cxx_name = "endMoveRows"]
        unsafe fn end_move_rows(self: Pin<&mut TgClient>);
        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut TgClient>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut TgClient>);

        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &TgClient, parent: &QModelIndex) -> i32;
        #[qinvokable]
        #[cxx_override]
        fn data(self: &TgClient, index: &QModelIndex, role: i32) -> QVariant;
        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &TgClient) -> QHash_i32_QByteArray;
    }
}

use core::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QVariant};

use lunar_notify::{Click, Notice, Notifier};
use lunar_tg::{
    AuthStep, Avatar, Backend, CallRow, ChatRow, Command, Contact, Event, NotifyScope, Profile, SessionRow,
    PrivacyLevel, PrivacyRow, BlockedRow, ChatInfo, StorageInfo, FoundChat, SearchResults, NOTIFY_SCOPES, PRIVACY_SETTINGS,
    AdminRights, ManageAction, MemberFilter, MemberRow, Permissions, ADMIN_RIGHT_KEYS, PERMISSION_KEYS,
};

// Qt::UserRole is 256.
const ROLE_CHAT_ID: i32 = 256;
const ROLE_TITLE: i32 = 257;
const ROLE_LAST_MESSAGE: i32 = 258;
const ROLE_DATE: i32 = 259;
const ROLE_UNREAD: i32 = 260;
const ROLE_PINNED: i32 = 261;
const ROLE_LAST_KIND: i32 = 262;
const ROLE_AVATAR_PATH: i32 = 263;
const ROLE_AVATAR_MINI: i32 = 264;
const ROLE_AVATAR_ID: i32 = 265;
const ROLE_LAST_STATUS: i32 = 266;
const ROLE_MUTED: i32 = 267;
/// Text typed there but not sent; "" for none.
const ROLE_DRAFT: i32 = 268;
const ROLE_SECRET: i32 = 269;

pub struct TgClientRust {
    auth_state: QString,
    error_text: QString,
    busy: bool,
    /// QR modules row by row, '1' dark and '0' light: a square of side sqrt(len).
    qr_code: QString,
    /// Phone calling code for the user's country by IP ("380"), empty until known.
    calling_code: QString,
    languages: QString,
    /// Sorted like Telegram does it: by `order`, largest first.
    /// The chats of `chat_list`, by their order in it.
    rows: Vec<ChatRow>,
    /// Every known chat, whatever list it is in.
    all: std::collections::HashMap<i64, ChatRow>,
    chat_list: i32,
    folders: QString,
    folder_list: Vec<lunar_tg::Folder>,
    list_unread: std::collections::HashMap<i32, i32>,
    profile: QString,
    contacts: QString,
    calls: QString,
    notify_settings: QString,
    notify_exceptions: QString,
    sessions: QString,
    privacy: QString,
    blocked: QString,
    storage: QString,
    password_info: QString,
    email_code_info: QString,
    two_step: QString,
    chat_info: QString,
    chat_members: QString,
    search_results: QString,
    /// The query `searchResults` should answer.
    search_query: String,
    unread_count: i32,
    backend: Option<&'static Backend>,
    notifier: Option<Notifier>,
}

impl Default for TgClientRust {
    fn default() -> Self {
        Self {
            auth_state: QString::from("starting"),
            error_text: QString::default(),
            busy: false,
            qr_code: QString::default(),
            calling_code: QString::default(),
            // Set by build.rs from the i18n/*.ts files it compiled.
            languages: QString::from(env!("LUNAR_LANGUAGES")),
            rows: Vec::new(),
            all: std::collections::HashMap::new(),
            chat_list: lunar_tg::MAIN_LIST,
            folders: QString::default(),
            folder_list: Vec::new(),
            list_unread: std::collections::HashMap::new(),
            profile: QString::default(),
            contacts: QString::default(),
            calls: QString::default(),
            notify_settings: QString::default(),
            notify_exceptions: QString::default(),
            sessions: QString::default(),
            privacy: QString::default(),
            blocked: QString::default(),
            storage: QString::default(),
            password_info: QString::default(),
            email_code_info: QString::default(),
            two_step: QString::default(),
            chat_info: QString::default(),
            chat_members: QString::default(),
            search_results: QString::default(),
            search_query: String::new(),
            unread_count: 0,
            backend: None,
            notifier: None,
        }
    }
}

impl qobject::TgClient {
    fn start(mut self: Pin<&mut Self>) {
        if self.backend.is_some() {
            return;
        }
        // Events come from TDLib threads; queue them onto the Qt thread.
        let qt_thread = self.qt_thread();
        let backend = Backend::start(move |event| {
            let _ = qt_thread.queue(move |client| client.apply(event));
        });
        self.as_mut().rust_mut().backend = Some(backend);

        let qt_thread = self.qt_thread();
        let reply_thread = self.qt_thread();
        let notifier = Notifier::start(
            move |click| {
                let _ = qt_thread.queue(move |client| client.clicked(click));
            },
            move |reply| {
                let _ = reply_thread.queue(move |client| {
                    client.request(Command::SendMessage { chat_id: reply.chat_id, text: reply.text });
                });
            },
        );
        self.as_mut().rust_mut().notifier = Some(notifier);
    }

    fn show_notification(
        self: Pin<&mut Self>,
        id: i32,
        chat_id: f64,
        title: &QString,
        body: &QString,
        image: &QString,
        silent: bool,
        reply_label: &QString,
    ) {
        if let Some(notifier) = &self.notifier {
            notifier.show(Notice {
                key: id,
                chat_id: chat_id as i64,
                title: title.to_string(),
                body: body.to_string(),
                image: image.to_string(),
                silent,
                reply_label: reply_label.to_string(),
            });
        }
    }

    fn clicked(mut self: Pin<&mut Self>, click: Click) {
        // Wayland: Qt raises the window with this token on requestActivate().
        if let Some(token) = click.token {
            // SAFETY: on the Qt thread, right before the window reads it; no other
            // thread of Lunar reads or writes the environment.
            unsafe { std::env::set_var("XDG_ACTIVATION_TOKEN", token) };
        }
        let row = self.all.get(&click.chat_id);
        let title = QString::from(row.map_or(&click.title, |r| &r.title));
        let path = QString::from(row.map_or("", |r| r.avatar.file.path.as_str()));
        let mini = QString::from(row.map_or("", |r| r.avatar.mini.as_str()));
        self.as_mut().notification_clicked(click.chat_id as f64, &title, &path, &mini);
    }

    fn send_phone(self: Pin<&mut Self>, phone: &QString) {
        self.send(Command::Phone(phone.to_string().trim().to_owned()));
    }

    fn send_code(self: Pin<&mut Self>, code: &QString) {
        self.send(Command::Code(code.to_string().trim().to_owned()));
    }

    fn send_password(self: Pin<&mut Self>, password: &QString) {
        self.send(Command::Password(password.to_string()));
    }

    fn request_qr(self: Pin<&mut Self>) {
        self.send(Command::RequestQr);
    }

    fn open_saved_messages(self: Pin<&mut Self>) {
        if let Some(backend) = &self.backend {
            backend.send(Command::OpenSavedMessages);
        }
    }

    /// Requests that don't put the login spinner up.
    fn send_email(self: Pin<&mut Self>, email: &QString) {
        self.send(Command::Email(email.to_string().trim().to_owned()));
    }

    fn send_email_code(self: Pin<&mut Self>, code: &QString) {
        self.send(Command::EmailCode(code.to_string().trim().to_owned()));
    }

    fn request_password_recovery(self: Pin<&mut Self>) {
        self.send(Command::RequestPasswordRecovery);
    }

    fn recover_password(self: Pin<&mut Self>, code: &QString, new_password: &QString, hint: &QString) {
        self.send(Command::RecoverPassword {
            code: code.to_string().trim().to_owned(),
            new_password: new_password.to_string(),
            hint: hint.to_string().trim().to_owned(),
        });
    }

    fn load_two_step(self: Pin<&mut Self>) {
        self.request(Command::LoadTwoStep);
    }

    fn save_profile(self: Pin<&mut Self>, first_name: &QString, last_name: &QString, bio: &QString, username: &QString) {
        self.request(Command::SaveProfile {
            first_name: first_name.to_string(),
            last_name: last_name.to_string(),
            bio: bio.to_string(),
            username: username.to_string(),
        });
    }

    fn set_profile_photo(self: Pin<&mut Self>, url: &cxx_qt_lib::QUrl) {
        if let Some(path) = url.to_local_file() {
            self.request(Command::SetProfilePhoto(path.to_string()));
        }
    }

    fn delete_profile_photo(self: Pin<&mut Self>) {
        self.request(Command::DeleteProfilePhoto);
    }

    fn add_contact(self: Pin<&mut Self>, phone: &QString, first_name: &QString, last_name: &QString) {
        let phone: String = phone.to_string().chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
        self.request(Command::AddContact {
            phone,
            first_name: first_name.to_string().trim().to_owned(),
            last_name: last_name.to_string().trim().to_owned(),
        });
    }

    fn add_user_contact(self: Pin<&mut Self>, user_id: f64) {
        self.request(Command::AddUserContact(user_id as i64));
    }

    fn remove_contact(self: Pin<&mut Self>, user_id: f64) {
        self.request(Command::RemoveContact(user_id as i64));
    }

    fn set_password(self: Pin<&mut Self>, old_password: &QString, new_password: &QString, hint: &QString, set_email: bool, email: &QString) {
        self.request(Command::SetPassword {
            old: old_password.to_string(),
            new: new_password.to_string(),
            hint: hint.to_string().trim().to_owned(),
            email: set_email.then(|| email.to_string().trim().to_owned()),
        });
    }

    fn set_recovery_email(self: Pin<&mut Self>, password: &QString, email: &QString) {
        self.request(Command::SetRecoveryEmail { password: password.to_string(), email: email.to_string().trim().to_owned() });
    }

    fn check_recovery_code(self: Pin<&mut Self>, code: &QString) {
        self.request(Command::CheckRecoveryCode(code.to_string().trim().to_owned()));
    }

    fn resend_recovery_code(self: Pin<&mut Self>) {
        self.request(Command::ResendRecoveryCode);
    }

    fn cancel_recovery_email(self: Pin<&mut Self>) {
        self.request(Command::CancelRecoveryEmail);
    }

    fn request(&self, command: Command) {
        if let Some(backend) = &self.backend {
            backend.send(command);
        }
    }

    fn load_profile(self: Pin<&mut Self>) {
        self.request(Command::LoadProfile);
    }

    fn load_contacts(self: Pin<&mut Self>) {
        self.request(Command::LoadContacts);
    }

    fn load_calls(self: Pin<&mut Self>) {
        self.request(Command::LoadCalls);
    }

    fn load_notify_settings(self: Pin<&mut Self>) {
        self.request(Command::LoadNotifySettings);
    }

    fn set_notify_scope(self: Pin<&mut Self>, scope: i32, muted: bool, show_preview: bool) {
        if scope >= 0 {
            self.request(Command::SetNotifyScope { scope: scope as usize, muted, show_preview });
        }
    }

    fn set_chat_muted(self: Pin<&mut Self>, chat_id: f64, muted: bool) {
        self.request(Command::SetChatMuted { chat_id: chat_id as i64, muted });
    }

    fn load_notify_exceptions(self: Pin<&mut Self>) {
        self.request(Command::LoadNotifyExceptions);
    }

    fn reset_chat_notify(self: Pin<&mut Self>, chat_id: f64) {
        self.request(Command::ResetChatNotify(chat_id as i64));
    }

    fn load_sessions(self: Pin<&mut Self>) {
        self.request(Command::LoadSessions);
    }

    /// The id as the `sessions` JSON gives it: a string, too big for a JS number.
    fn terminate_session(self: Pin<&mut Self>, session_id: &QString) {
        if let Ok(id) = session_id.to_string().parse::<i64>() {
            self.request(Command::TerminateSession(id));
        }
    }

    fn load_privacy(self: Pin<&mut Self>) {
        self.request(Command::LoadPrivacy);
    }

    fn set_privacy_level(self: Pin<&mut Self>, setting: i32, level: i32) {
        if let (Ok(setting), Some(level)) = (usize::try_from(setting), PrivacyLevel::from_index(level)) {
            self.request(Command::SetPrivacy { setting, level });
        }
    }

    fn load_blocked(self: Pin<&mut Self>) {
        self.request(Command::LoadBlocked);
    }

    fn load_storage(self: Pin<&mut Self>) {
        self.request(Command::LoadStorage);
    }

    fn clear_storage(self: Pin<&mut Self>, category: &QString, chat_id: f64) {
        self.request(Command::ClearStorage { category: category.to_string(), chat_id: chat_id as i64 });
    }

    fn keep_deleted(self: Pin<&mut Self>, on: bool) {
        self.request(Command::KeepDeleted(on));
    }

    fn trim_storage(self: Pin<&mut Self>, keep_days: i32, max_gb: i32) {
        self.request(Command::TrimStorage { keep_days, max_bytes: max_gb.max(0) as i64 * (1 << 30) });
    }

    fn next_channel(&self, chat_id: f64) -> QString {
        let current = chat_id as i64;
        let at = self.rows.iter().position(|r| r.id == current).map_or(0, |i| i + 1);
        let (after, before) = self.rows.split_at(at.min(self.rows.len()));
        let next = before
            .iter()
            .chain(after)
            .find(|r| r.is_channel && r.unread_count > 0 && r.id != current);
        match next {
            Some(r) => QString::from(
                &serde_json::json!({
                    "chatId": r.id,
                    "title": r.title,
                    "unread": r.unread_count,
                    "avatar": avatar_json(&r.avatar),
                })
                .to_string(),
            ),
            None => QString::default(),
        }
    }

    fn search(mut self: Pin<&mut Self>, query: &QString) {
        let query = query.to_string().trim().to_owned();
        self.as_mut().rust_mut().search_query = query.clone();
        if query.is_empty() {
            self.as_mut().set_search_results(QString::default());
        } else {
            self.request(Command::Search(query));
        }
    }

    fn load_chat_info(mut self: Pin<&mut Self>, chat_id: f64, user_id: f64) {
        // The previous profile must not show while this one loads.
        self.as_mut().set_chat_info(QString::default());
        self.request(Command::LoadChatInfo { chat_id: chat_id as i64, user_id: user_id as i64 });
    }

    fn load_members(mut self: Pin<&mut Self>, chat_id: f64, filter: &QString, query: &QString) {
        let filter = match filter.to_string().as_str() {
            "admins" => MemberFilter::Admins,
            "restricted" => MemberFilter::Restricted,
            "banned" => MemberFilter::Banned,
            _ => MemberFilter::All,
        };
        self.as_mut().set_chat_members(QString::default());
        self.request(Command::LoadMembers { chat_id: chat_id as i64, filter, query: query.to_string() });
    }

    fn manage_chat(self: Pin<&mut Self>, chat_id: f64, action: &QString, value: &QString) {
        match manage_action(&action.to_string(), &value.to_string()) {
            Some(action) => self.request(Command::Manage { chat_id: chat_id as i64, action }),
            None => eprintln!("lunar: unknown manageChat({action}, {value})"),
        }
    }

    fn set_chat_photo(self: Pin<&mut Self>, chat_id: f64, url: &cxx_qt_lib::QUrl) {
        if let Some(path) = url.to_local_file() {
            self.request(Command::Manage { chat_id: chat_id as i64, action: ManageAction::Photo(path.to_string()) });
        }
    }

    fn open_link(self: Pin<&mut Self>, link: &QString) {
        self.request(Command::OpenLink(link.to_string()));
    }

    fn unblock(self: Pin<&mut Self>, id: f64, is_user: bool) {
        self.request(Command::Unblock { id: id as i64, is_user });
    }

    fn start_secret_chat(self: Pin<&mut Self>, user_id: f64) {
        self.request(Command::StartSecretChat(user_id as i64));
    }

    fn open_user_chat(self: Pin<&mut Self>, user_id: f64) {
        self.request(Command::OpenUserChat(user_id as i64));
    }

    fn log_out(self: Pin<&mut Self>) {
        self.request(Command::LogOut);
    }

    fn download_avatar(self: Pin<&mut Self>, file_id: i32) {
        if let Some(backend) = &self.backend {
            if file_id != 0 {
                backend.send(Command::DownloadAvatar(file_id));
            }
        }
    }

    fn load_more(self: Pin<&mut Self>) {
        if let Some(backend) = &self.backend {
            backend.send(Command::LoadMoreChats(self.chat_list));
        }
    }

    fn select_chat_list(mut self: Pin<&mut Self>, list: i32) {
        if list == self.chat_list {
            return;
        }
        let mut rows: Vec<ChatRow> = self.all.values().filter(|r| r.position(list).is_some()).cloned().collect();
        rows.sort_by_key(|r| std::cmp::Reverse(order_in(r, list)));
        unsafe {
            self.as_mut().begin_reset_model();
            self.as_mut().rust_mut().rows = rows;
            self.as_mut().end_reset_model();
        }
        self.as_mut().set_chat_list(list);
        if let Some(backend) = &self.backend {
            backend.send(Command::LoadMoreChats(list));
        }
    }

    fn publish_folders(mut self: Pin<&mut Self>) {
        let items: Vec<serde_json::Value> = self
            .folder_list
            .iter()
            .map(|f| serde_json::json!({ "id": f.id, "name": f.name, "unread": self.list_unread.get(&f.id).copied().unwrap_or(0) }))
            .collect();
        self.as_mut().set_folders(QString::from(&serde_json::Value::Array(items).to_string()));
    }

    /// Login commands show a spinner until TDLib answers with a new state or an error.
    fn send(mut self: Pin<&mut Self>, command: Command) {
        if let Some(backend) = &self.backend {
            backend.send(command);
            self.as_mut().set_error_text(QString::default());
            self.as_mut().set_busy(true);
        }
    }

    fn apply(mut self: Pin<&mut Self>, event: Event) {
        match event {
            Event::Auth(step) => {
                self.as_mut().set_busy(false);
                // Logged out: nothing of the old account may stay on screen.
                if !matches!(step, AuthStep::Ready) {
                    self.as_mut().forget_account();
                }
                self.as_mut().set_auth_state(QString::from(step.as_str()));
            }
            Event::Profile(profile) => self.as_mut().set_profile(QString::from(&profile_json(&profile))),
            Event::Contacts(contacts) => self.as_mut().set_contacts(QString::from(&contacts_json(&contacts))),
            Event::Calls(calls) => self.as_mut().set_calls(QString::from(&calls_json(&calls))),
            Event::NotifyExceptions(list) => {
                let items: Vec<serde_json::Value> = list
                    .iter()
                    .map(|e| {
                        serde_json::json!({
                            "chatId": e.chat_id as f64,
                            "title": e.title,
                            "muted": e.muted,
                            "avatar": avatar_json(&e.avatar),
                        })
                    })
                    .collect();
                self.as_mut().set_notify_exceptions(QString::from(&serde_json::Value::Array(items).to_string()));
            }
            Event::NotifySettings(scopes) => {
                self.as_mut().set_notify_settings(QString::from(&notify_json(&scopes)))
            }
            Event::Sessions(sessions) => self.as_mut().set_sessions(QString::from(&sessions_json(&sessions))),
            Event::Privacy(rows) => self.as_mut().set_privacy(QString::from(&privacy_json(&rows))),
            Event::Search(results) => {
                if results.query == self.search_query {
                    self.as_mut().set_search_results(QString::from(&search_json(&results)));
                }
            }
            Event::ChatInfo(info) => self.as_mut().set_chat_info(QString::from(&chat_info_json(&info))),
            Event::Members { chat_id, filter, members } => {
                let filter = match filter {
                    MemberFilter::All => "all",
                    MemberFilter::Admins => "admins",
                    MemberFilter::Restricted => "restricted",
                    MemberFilter::Banned => "banned",
                };
                let json = serde_json::json!({
                    "chatId": chat_id,
                    "filter": filter,
                    "members": members.iter().map(member_json).collect::<Vec<_>>(),
                });
                self.as_mut().set_chat_members(QString::from(&json.to_string()));
            }
            Event::ManageError(error) => self.as_mut().manage_failed(&QString::from(&error)),
            Event::ChatDeleted(chat_id) => self.as_mut().chat_deleted(chat_id as f64),
            Event::OpenExternally(url) => self.as_mut().open_externally(&QString::from(&url)),
            Event::Blocked(rows) => self.as_mut().set_blocked(QString::from(&blocked_json(&rows))),
            Event::Storage(info) => self.as_mut().set_storage(QString::from(&storage_json(&info))),
            Event::ChatReady { chat_id, title, avatar } => {
                self.as_mut().chat_ready(
                    chat_id as f64,
                    &QString::from(&title),
                    &QString::from(&avatar.file.path),
                    &QString::from(&avatar.mini),
                );
            }
            Event::UnreadCount(count) => self.as_mut().set_unread_count(count),
            Event::FileReady(file) => self.as_mut().file_ready(file.id, &QString::from(&file.path)),
            Event::QrLink(link) => {
                let modules = qr_modules(&link);
                self.as_mut().set_qr_code(QString::from(&modules));
            }
            Event::SavedMessages(chat_id) => self.as_mut().saved_messages_ready(chat_id as f64),
            Event::PasswordInfo { hint, recovery_email } => {
                let json = serde_json::json!({ "hint": hint, "recoveryEmail": recovery_email });
                self.as_mut().set_password_info(QString::from(&json.to_string()));
            }
            Event::EmailCodeSent { email, length } => {
                let json = serde_json::json!({ "email": email, "length": length });
                self.as_mut().set_email_code_info(QString::from(&json.to_string()));
            }
            Event::RecoveryCodeSent(email) => {
                self.as_mut().set_busy(false);
                self.as_mut().recovery_code_sent(&QString::from(&email));
            }
            Event::TwoStep(state) => {
                let json = serde_json::json!({
                    "hasPassword": state.has_password,
                    "hint": state.hint,
                    "hasRecoveryEmail": state.has_recovery_email,
                    "pendingEmail": state.pending_email,
                    "codeLength": state.code_length,
                });
                self.as_mut().set_two_step(QString::from(&json.to_string()));
            }
            Event::TwoStepError(error) => self.as_mut().two_step_failed(&QString::from(&error)),
            Event::ProfileError(error) => self.as_mut().profile_failed(&QString::from(&error)),
            Event::ContactError(error) => self.as_mut().contact_failed(&QString::from(&error)),
            Event::CallingCode(code) => self.as_mut().set_calling_code(QString::from(&code)),
            Event::Error(message) => {
                self.as_mut().set_busy(false);
                self.as_mut().set_error_text(QString::from(&message));
            }
            Event::ChatUpserted(row) => self.upsert(row),
            Event::ChatRemoved(id) => {
                self.as_mut().rust_mut().all.remove(&id);
                self.as_mut().remove_chat(id);
            }
            Event::Folders(folders) => {
                // A removed folder that was open: back to all chats.
                let list = self.chat_list;
                if list > 0 && !folders.iter().any(|f| f.id == list) {
                    self.as_mut().select_chat_list(lunar_tg::MAIN_LIST);
                }
                self.as_mut().rust_mut().folder_list = folders;
                self.as_mut().publish_folders();
            }
            Event::ListUnread { list, count } => {
                self.as_mut().rust_mut().list_unread.insert(list, count);
                if list > 0 {
                    self.as_mut().publish_folders();
                }
            }
            Event::Notice(n) => {
                self.as_mut().notification_received(
                    n.id,
                    n.chat_id as f64,
                    &QString::from(&n.chat_title),
                    &QString::from(&n.sender_name),
                    &QString::from(n.kind.as_str()),
                    &QString::from(&n.text),
                    n.show_preview,
                    &QString::from(&n.chat_avatar.file.path),
                    n.silent,
                );
            }
            Event::NoticesRemoved(ids) => {
                if let Some(notifier) = &self.notifier {
                    for id in ids {
                        notifier.close(id);
                    }
                }
            }
        }
    }

    fn forget_account(mut self: Pin<&mut Self>) {
        if !self.rows.is_empty() {
            let last = self.rows.len() as i32 - 1;
            unsafe {
                self.as_mut().begin_remove_rows(&QModelIndex::default(), 0, last);
                self.as_mut().rust_mut().rows.clear();
                self.as_mut().end_remove_rows();
            }
        }
        self.as_mut().set_unread_count(0);
        self.as_mut().rust_mut().all.clear();
        self.as_mut().rust_mut().folder_list.clear();
        self.as_mut().rust_mut().list_unread.clear();
        self.as_mut().set_chat_list(lunar_tg::MAIN_LIST);
        for set in [Self::set_folders] {
            set(self.as_mut(), QString::default());
        }
        for set in [Self::set_profile, Self::set_contacts, Self::set_calls, Self::set_notify_settings, Self::set_notify_exceptions, Self::set_sessions, Self::set_privacy, Self::set_blocked, Self::set_chat_info, Self::set_search_results, Self::set_storage, Self::set_two_step] {
            set(self.as_mut(), QString::default());
        }
    }

    /// A changed chat: its row updates in place, moves, appears or goes, so the
    /// view keeps its scroll position and delegates.
    fn upsert(mut self: Pin<&mut Self>, row: ChatRow) {
        self.as_mut().rust_mut().all.insert(row.id, row.clone());
        let list = self.chat_list;
        let Some(order) = row.position(list).map(|p| p.order) else {
            self.as_mut().remove_chat(row.id);
            return;
        };
        let old = self.rows.iter().position(|r| r.id == row.id);
        // Where it goes among the other rows.
        let target = self
            .rows
            .iter()
            .filter(|r| r.id != row.id)
            .take_while(|r| order_in(r, list) > order)
            .count();
        let root = QModelIndex::default();
        match old {
            None => unsafe {
                self.as_mut().begin_insert_rows(&root, target as i32, target as i32);
                self.as_mut().rust_mut().rows.insert(target, row);
                self.as_mut().end_insert_rows();
            },
            Some(old) => {
                if old != target {
                    // Qt's destination is an index in the list before the move.
                    let destination = if target > old { target + 1 } else { target };
                    unsafe {
                        if self.as_mut().begin_move_rows(&root, old as i32, old as i32, &root, destination as i32) {
                            let moved = self.as_mut().rust_mut().rows.remove(old);
                            self.as_mut().rust_mut().rows.insert(target, moved);
                            self.as_mut().end_move_rows();
                        }
                    }
                }
                let at = self.rows.iter().position(|r| r.id == row.id).unwrap_or(target);
                self.as_mut().rust_mut().rows[at] = row;
                let index = self.index(at as i32, 0, &root);
                self.as_mut().data_changed(&index, &index, &cxx_qt_lib::QList::default());
            }
        }
    }

    fn remove_chat(mut self: Pin<&mut Self>, id: i64) {
        if let Some(at) = self.rows.iter().position(|r| r.id == id) {
            let at = at as i32;
            unsafe {
                self.as_mut().begin_remove_rows(&QModelIndex::default(), at, at);
                self.as_mut().rust_mut().rows.remove(at as usize);
                self.as_mut().end_remove_rows();
            }
        }
    }

    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        self.rows.len() as i32
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(row) = self.rows.get(index.row() as usize) else {
            return QVariant::default();
        };
        match role {
            // QML numbers are doubles: a 52-bit id fits, so pass it as f64.
            ROLE_CHAT_ID => QVariant::from(&(row.id as f64)),
            ROLE_TITLE => QVariant::from(&QString::from(&row.title)),
            ROLE_LAST_MESSAGE => QVariant::from(&QString::from(&row.last_message)),
            ROLE_DATE => QVariant::from(&(row.date as f64)),
            ROLE_UNREAD => QVariant::from(&row.unread_count),
            ROLE_PINNED => QVariant::from(&row.position(self.chat_list).is_some_and(|p| p.is_pinned)),
            ROLE_LAST_KIND => QVariant::from(&QString::from(row.last_kind.as_str())),
            ROLE_AVATAR_PATH => QVariant::from(&QString::from(&row.avatar.file.path)),
            ROLE_AVATAR_MINI => QVariant::from(&QString::from(&row.avatar.mini)),
            ROLE_AVATAR_ID => QVariant::from(&row.avatar.file.id),
            ROLE_LAST_STATUS => QVariant::from(&(row.last_status as i32)),
            ROLE_MUTED => QVariant::from(&row.is_muted),
            ROLE_DRAFT => QVariant::from(&QString::from(&row.draft)),
            ROLE_SECRET => QVariant::from(&row.is_secret),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        roles.insert(ROLE_CHAT_ID, QByteArray::from("chatId"));
        roles.insert(ROLE_TITLE, QByteArray::from("title"));
        roles.insert(ROLE_LAST_MESSAGE, QByteArray::from("lastMessage"));
        roles.insert(ROLE_DATE, QByteArray::from("date"));
        roles.insert(ROLE_UNREAD, QByteArray::from("unreadCount"));
        roles.insert(ROLE_PINNED, QByteArray::from("isPinned"));
        roles.insert(ROLE_LAST_KIND, QByteArray::from("lastKind"));
        roles.insert(ROLE_AVATAR_PATH, QByteArray::from("avatarPath"));
        roles.insert(ROLE_AVATAR_MINI, QByteArray::from("avatarMini"));
        roles.insert(ROLE_AVATAR_ID, QByteArray::from("avatarId"));
        roles.insert(ROLE_LAST_STATUS, QByteArray::from("lastStatus"));
        roles.insert(ROLE_MUTED, QByteArray::from("isMuted"));
        roles.insert(ROLE_DRAFT, QByteArray::from("draft"));
        roles.insert(ROLE_SECRET, QByteArray::from("isSecret"));
        roles
    }
}

/// Encodes `text` as a QR code for QML: modules row by row, '1' dark, '0' light.
fn qr_modules(text: &str) -> String {
    match qrcode::QrCode::new(text) {
        Ok(code) => code
            .to_colors()
            .iter()
            .map(|color| if *color == qrcode::Color::Dark { '1' } else { '0' })
            .collect(),
        Err(_) => String::new(),
    }
}

// --- JSON for the side menu sections -----------------------------------------
// Avatars are {id, path, mini}: file id (for `downloadAvatar` / `fileReady`), local
// path once downloaded, base64 preview. Ids and times are numbers (unix seconds).

fn avatar_json(avatar: &Avatar) -> serde_json::Value {
    serde_json::json!({ "id": avatar.file.id, "path": avatar.file.path, "mini": avatar.mini })
}

/// {userId, firstName, lastName, username, phone, bio, avatar}
fn profile_json(p: &Profile) -> String {
    serde_json::json!({
        "userId": p.user_id,
        "firstName": p.first_name,
        "lastName": p.last_name,
        "username": p.username,
        "phone": p.phone,
        "bio": p.bio,
        "avatar": avatar_json(&p.avatar),
    })
    .to_string()
}

/// [{userId, name, username, presence, lastSeen, avatar}]; presence: see `Presence::parts`.
fn contacts_json(contacts: &[Contact]) -> String {
    let items: Vec<serde_json::Value> = contacts
        .iter()
        .map(|c| {
            let (presence, last_seen) = c.presence.parts();
            serde_json::json!({
                "userId": c.user_id,
                "name": c.name,
                "username": c.username,
                "presence": presence,
                "lastSeen": last_seen,
                "avatar": avatar_json(&c.avatar),
            })
        })
        .collect();
    serde_json::Value::Array(items).to_string()
}

/// [{messageId, chatId, title, avatar, outgoing, video, missed, duration, date}]
fn calls_json(calls: &[CallRow]) -> String {
    let items: Vec<serde_json::Value> = calls
        .iter()
        .map(|c| {
            serde_json::json!({
                "messageId": c.message_id,
                "chatId": c.chat_id,
                "title": c.title,
                "avatar": avatar_json(&c.avatar),
                "outgoing": c.outgoing,
                "video": c.video,
                "missed": c.missed,
                "duration": c.duration,
                "date": c.date,
            })
        })
        .collect();
    serde_json::Value::Array(items).to_string()
}

/// [{scope: "private" | "group" | "channel", muted, showPreview}]
fn notify_json(scopes: &[NotifyScope]) -> String {
    let items: Vec<serde_json::Value> = scopes
        .iter()
        .zip(NOTIFY_SCOPES)
        .map(|(s, name)| serde_json::json!({ "scope": name, "muted": s.muted, "showPreview": s.show_preview }))
        .collect();
    serde_json::Value::Array(items).to_string()
}

/// [{id, current, app, device, platform, location, lastActive}]
fn sessions_json(sessions: &[SessionRow]) -> String {
    let items: Vec<serde_json::Value> = sessions
        .iter()
        .map(|s| {
            serde_json::json!({
                // A string: session ids do not fit a JS number.
                "id": s.id.to_string(),
                "current": s.current,
                "app": s.app,
                "device": s.device,
                "platform": s.platform,
                "location": s.location,
                "lastActive": s.last_active,
            })
        })
        .collect();
    serde_json::Value::Array(items).to_string()
}

/// [{setting: "phone" | "status" | ..., level: 0 everybody | 1 contacts | 2 nobody, allowed, restricted}]
fn privacy_json(rows: &[PrivacyRow]) -> String {
    let items: Vec<serde_json::Value> = rows
        .iter()
        .zip(PRIVACY_SETTINGS)
        .map(|(r, name)| {
            serde_json::json!({
                "setting": name,
                "level": r.level as i32,
                "allowed": r.allowed,
                "restricted": r.restricted,
            })
        })
        .collect();
    serde_json::Value::Array(items).to_string()
}

/// [{id, isUser, name, username, avatar}]
fn blocked_json(rows: &[BlockedRow]) -> String {
    let items: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "isUser": r.is_user,
                "name": r.name,
                "username": r.username,
                "avatar": avatar_json(&r.avatar),
            })
        })
        .collect();
    serde_json::Value::Array(items).to_string()
}

/// {key: bool} for each of `keys`.
fn flags_json(keys: &[&str], values: &[bool]) -> serde_json::Value {
    serde_json::Value::Object(keys.iter().zip(values).map(|(k, v)| (k.to_string(), (*v).into())).collect())
}

/// The flags named in a {key: bool} object; missing ones are false.
fn flags_from<const N: usize>(keys: &[&str; N], value: &serde_json::Value) -> [bool; N] {
    std::array::from_fn(|i| value.get(keys[i]).and_then(|v| v.as_bool()).unwrap_or(false))
}

/// {userId, name, avatar, presence, lastSeen, role, title, canBeEdited,
/// rights: {..ADMIN_RIGHT_KEYS}, permissions: {..PERMISSION_KEYS}}
fn member_json(m: &MemberRow) -> serde_json::Value {
    let (presence, last_seen) = m.presence.parts();
    serde_json::json!({
        "userId": m.user_id,
        "name": m.name,
        "avatar": avatar_json(&m.avatar),
        "presence": presence,
        "lastSeen": last_seen,
        "role": m.role,
        "title": m.title,
        "canBeEdited": m.can_be_edited,
        "rights": flags_json(&ADMIN_RIGHT_KEYS, &m.rights.0),
        "permissions": flags_json(&PERMISSION_KEYS, &m.permissions.0),
    })
}

/// `manageChat()`'s action and value: "title", "description", "username" (text);
/// "deletePhoto", "resetLink", "delete" (no value); "slowMode" (seconds);
/// "signMessages", "allHistory" ("true"/"false"); "permissions" ({key: bool});
/// "addMembers" ([userId]); "demote", "unrestrict", "remove", "unban" (userId);
/// "promote" ({userId, rights: {key: bool}, title}); "restrict" ({userId,
/// permissions: {key: bool}}).
fn manage_action(action: &str, value: &str) -> Option<ManageAction> {
    let json = || serde_json::from_str::<serde_json::Value>(value).ok();
    let id = || value.parse::<f64>().ok().map(|v| v as i64);
    let user_id = |v: &serde_json::Value| v.get("userId").and_then(|v| v.as_f64()).map(|v| v as i64);
    Some(match action {
        "title" => ManageAction::Title(value.to_string()),
        "description" => ManageAction::Description(value.to_string()),
        "username" => ManageAction::Username(value.trim().trim_start_matches('@').to_string()),
        "deletePhoto" => ManageAction::DeletePhoto,
        "resetLink" => ManageAction::ResetLink,
        "delete" => ManageAction::Delete,
        "slowMode" => ManageAction::SlowMode(value.parse().ok()?),
        "signMessages" => ManageAction::SignMessages(value == "true"),
        "allHistory" => ManageAction::AllHistory(value == "true"),
        "permissions" => ManageAction::Permissions(Permissions(flags_from(&PERMISSION_KEYS, &json()?))),
        "addMembers" => ManageAction::AddMembers(
            json()?.as_array()?.iter().filter_map(|v| v.as_f64()).map(|v| v as i64).collect(),
        ),
        "demote" => ManageAction::Demote(id()?),
        "unrestrict" => ManageAction::Unrestrict(id()?),
        "remove" => ManageAction::Remove(id()?),
        "unban" => ManageAction::Unban(id()?),
        "promote" => {
            let v = json()?;
            ManageAction::Promote {
                user_id: user_id(&v)?,
                rights: AdminRights(flags_from(&ADMIN_RIGHT_KEYS, v.get("rights")?)),
                title: v.get("title").and_then(|t| t.as_str()).unwrap_or("").to_string(),
            }
        }
        "restrict" => {
            let v = json()?;
            ManageAction::Restrict {
                user_id: user_id(&v)?,
                permissions: Permissions(flags_from(&PERMISSION_KEYS, v.get("permissions")?)),
            }
        }
        _ => return None,
    })
}

/// {kind, chatId, userId, title, avatar, presence, lastSeen, memberCount, username,
/// phone, about, aboutHtml, birthdate, inviteLink, isContact, commonGroups,
/// members: [see `member_json`], manage: null or {isOwner, isBasic, rights,
/// permissions, slowMode, signMessages, allHistory, adminCount, restrictedCount,
/// bannedCount}}
fn chat_info_json(info: &ChatInfo) -> String {
    let (presence, last_seen) = info.presence.map(|p| p.parts()).unwrap_or(("", 0));
    let members: Vec<serde_json::Value> = info.members.iter().map(member_json).collect();
    let manage = info.manage.as_ref().map(|m| {
        serde_json::json!({
            "isOwner": m.is_owner,
            "isBasic": m.is_basic,
            "rights": flags_json(&ADMIN_RIGHT_KEYS, &m.rights.0),
            "permissions": flags_json(&PERMISSION_KEYS, &m.permissions.0),
            "slowMode": m.slow_mode,
            "signMessages": m.sign_messages,
            "allHistory": m.all_history,
            "adminCount": m.admin_count,
            "restrictedCount": m.restricted_count,
            "bannedCount": m.banned_count,
        })
    });
    serde_json::json!({
        "kind": info.kind,
        "chatId": info.chat_id,
        "userId": info.user_id,
        "title": info.title,
        "avatar": avatar_json(&info.avatar),
        "presence": presence,
        "lastSeen": last_seen,
        "memberCount": info.member_count,
        "username": info.username,
        "phone": info.phone,
        "about": info.about,
        "aboutHtml": info.about_html,
        "birthdate": info.birthdate,
        "inviteLink": info.invite_link,
        "isContact": info.is_contact,
        "commonGroups": info.common_groups,
        "members": members,
        "manage": manage,
    })
    .to_string()
}

/// {query, chats: [chat], global: [chat], messages: [{chatId, messageId, title,
/// avatar, kind, text, date}]}; chat: {chatId, title, avatar, kind, username, memberCount}.
fn search_json(results: &SearchResults) -> String {
    let chat = |c: &FoundChat| {
        serde_json::json!({
            "chatId": c.chat_id,
            "title": c.title,
            "avatar": avatar_json(&c.avatar),
            "kind": c.kind,
            "username": c.username,
            "memberCount": c.member_count,
        })
    };
    let messages: Vec<serde_json::Value> = results
        .messages
        .iter()
        .map(|m| {
            serde_json::json!({
                "chatId": m.chat_id,
                "messageId": m.message_id,
                "title": m.chat_title,
                "avatar": avatar_json(&m.avatar),
                "kind": m.kind.as_str(),
                "text": m.text,
                "date": m.date,
                "topicId": m.topic,
            })
        })
        .collect();
    serde_json::json!({
        "query": results.query,
        "chats": results.chats.iter().map(chat).collect::<Vec<_>>(),
        "global": results.global.iter().map(chat).collect::<Vec<_>>(),
        "messages": messages,
    })
    .to_string()
}

/// {database, ownCache, categories: [{category, size, count}], chats: [{chatId,
/// title, avatar, size, count}]}; sizes in bytes.
fn storage_json(info: &StorageInfo) -> String {
    let categories: Vec<serde_json::Value> = info
        .by_category
        .iter()
        .map(|c| serde_json::json!({ "category": c.category, "size": c.size, "count": c.count }))
        .collect();
    let chats: Vec<serde_json::Value> = info
        .chats
        .iter()
        .map(|c| {
            serde_json::json!({
                "chatId": c.chat_id,
                "title": c.title,
                "avatar": avatar_json(&c.avatar),
                "size": c.size,
                "count": c.count,
            })
        })
        .collect();
    serde_json::json!({
        "database": info.database,
        "ownCache": info.own_cache,
        "categories": categories,
        "chats": chats,
    })
    .to_string()
}


/// A row's order in a chat list; 0 when it is not in it.
fn order_in(row: &ChatRow, list: i32) -> i64 {
    row.position(list).map_or(0, |p| p.order)
}

#[cfg(test)]
mod manage_tests {
    use super::*;

    #[test]
    fn manage_actions_parse() {
        assert!(matches!(manage_action("title", "Нова назва"), Some(ManageAction::Title(t)) if t == "Нова назва"));
        assert!(matches!(manage_action("username", " @lunar_chat "), Some(ManageAction::Username(u)) if u == "lunar_chat"));
        assert!(matches!(manage_action("slowMode", "30"), Some(ManageAction::SlowMode(30))));
        assert!(matches!(manage_action("remove", "1234567890123"), Some(ManageAction::Remove(1234567890123))));
        let Some(ManageAction::Permissions(p)) = manage_action("permissions", r#"{"messages": true, "pin": true}"#) else { panic!() };
        assert!(p.0[0] && p.0[11] && !p.0[1]);
        let Some(ManageAction::Promote { user_id, rights, title }) =
            manage_action("promote", r#"{"userId": 42, "rights": {"delete": true, "promote": true}, "title": "Модератор"}"#)
        else {
            panic!()
        };
        assert_eq!((user_id, title.as_str()), (42, "Модератор"));
        assert!(rights.get("delete") && rights.get("promote") && !rights.get("changeInfo"));
        assert!(matches!(manage_action("addMembers", "[1, 2]"), Some(ManageAction::AddMembers(ids)) if ids == [1, 2]));
        assert!(manage_action("promote", "not json").is_none());
        assert!(manage_action("nonsense", "").is_none());
    }

    #[test]
    fn member_flags_round_trip() {
        let rights = AdminRights([true, false, true, false, true, false, true, false, true, false, true, false, true]);
        let json = flags_json(&ADMIN_RIGHT_KEYS, &rights.0);
        assert_eq!(AdminRights(flags_from(&ADMIN_RIGHT_KEYS, &json)), rights);
    }
}
