import QtCore
import QtQuick
import QtQuick.Controls

// The whole UI below the app: theme, login and the main screen. Main.qml
// loads it, and reloads it when QML is edited live (see src/dev.rs), so nothing
// here may hold state that has to survive a reload except through `client`.
Item {
    id: app

    // TgClient, owned by Main.qml.
    required property var client

    // Night mode, notifications and interface language survive restarts
    // (~/.config/lunar/Lunar.conf).
    Settings {
        id: settings

        property bool dark: true
        // Lunar's own switch; which chats notify is up to the Telegram settings.
        property bool notifications: true
        // Closing the window keeps Lunar in the tray (Main.qml).
        property bool runInBackground: true
        // "" follows the system language.
        property string language: ""
        // Downloaded files: delete those not opened for this many days, and the
        // oldest past this many gigabytes; 0 keeps everything.
        property int keepMediaDays: 0
        property int maxCacheGb: 0
        // GIFs, video messages, short videos and animated stickers play by
        // themselves in the chat, silent and looping.
        property bool autoplayMedia: true
        // Messages deleted by others stay readable (lunar-tg's `kept`).
        property bool keepDeleted: false
    }

    property alias dark: settings.dark
    property alias notifications: settings.notifications
    property alias runInBackground: settings.runInBackground
    property alias keepMediaDays: settings.keepMediaDays
    property alias maxCacheGb: settings.maxCacheGb
    property alias autoplayMedia: settings.autoplayMedia
    property alias keepDeleted: settings.keepDeleted
    // Told at start too: the backend starts with keeping off.
    onKeepDeletedChanged: client.keepDeleted(keepDeleted)

    // Applies the storage limits at start, hourly and when they change; the
    // backend learns whether to keep deleted messages here too, once it runs.
    function trimStorage() {
        if (app.client.authState === "ready") {
            app.client.keepDeleted(settings.keepDeleted);
            app.client.trimStorage(settings.keepMediaDays, settings.maxCacheGb);
        }
    }
    Timer {
        interval: 3600 * 1000
        repeat: true
        running: app.client.authState === "ready"
        triggeredOnStart: true
        onTriggered: app.trimStorage()
    }

    // Cosmic palette (~/.config/cosmic) at night, a light lavender one by day.
    // Every page reads its colors from `app`, passed in as `theme`.
    readonly property color bg: dark ? "#05050f" : "#f7f6fd"
    readonly property color surface: dark ? "#12102a" : "#ebe8fa"
    // Modal windows: a step up from bg, with bg showing as bands between groups.
    readonly property color panel: dark ? "#0b0a1c" : "#ffffff"
    readonly property color surfaceHover: dark ? "#1c1838" : "#dfdbf5"
    readonly property color outgoing: dark ? "#2a2350" : "#d9d0ff"
    readonly property color fg: dark ? "#e8e6ff" : "#16132e"
    readonly property color muted: dark ? "#8f8bb8" : "#6b6790"
    readonly property color accent: dark ? "#c4b5fd" : "#6d55d6"
    // Text drawn on top of `accent`.
    readonly property color accentText: dark ? "#05050f" : "#ffffff"
    readonly property color danger: dark ? "#fb7185" : "#e11d48"

    // QQmlApplicationEngine loads i18n/qml_<language>.qm whenever this changes.
    function setLanguage(language) {
        settings.language = language;
        Qt.uiLanguage = language !== "" ? language : Qt.locale().name.split("_")[0];
    }

    // The Latin letter key (Qt.Key_A…Qt.Key_Z) a key event was pressed on, in any
    // layout: with a Cyrillic one, F arrives as "А", so shortcuts match the
    // physical key (XKB keycodes of a QWERTY keyboard) instead. Other keys come
    // back as they are.
    readonly property var latinCodes: ({
        24: Qt.Key_Q, 25: Qt.Key_W, 26: Qt.Key_E, 27: Qt.Key_R, 28: Qt.Key_T, 29: Qt.Key_Y, 30: Qt.Key_U, 31: Qt.Key_I, 32: Qt.Key_O, 33: Qt.Key_P,
        38: Qt.Key_A, 39: Qt.Key_S, 40: Qt.Key_D, 41: Qt.Key_F, 42: Qt.Key_G, 43: Qt.Key_H, 44: Qt.Key_J, 45: Qt.Key_K, 46: Qt.Key_L,
        52: Qt.Key_Z, 53: Qt.Key_X, 54: Qt.Key_C, 55: Qt.Key_V, 56: Qt.Key_B, 57: Qt.Key_N, 58: Qt.Key_M
    })
    function latinKey(event) {
        if (event.key >= Qt.Key_A && event.key <= Qt.Key_Z)
            return event.key;
        const latin = latinCodes[event.nativeScanCode];
        return latin !== undefined ? latin : event.key;
    }

    // Message text with a (translated) label for media; see tg::MessageKind.
    function messageText(kind, text) {
        const withText = (label) => text !== "" ? label + " " + text : label;
        switch (kind) {
        case "text": return text;
        case "photo": return withText("🖼 " + qsTr("Photo"));
        case "video": return withText("🎬 " + qsTr("Video"));
        case "document": return "📎 " + (text !== "" ? text : qsTr("File"));
        case "sticker": return (text !== "" ? text + " " : "") + qsTr("Sticker");
        case "voice": return withText("🎤 " + qsTr("Voice message"));
        case "animation": return withText("GIF");
        case "audio": return "🎵 " + (text !== "" ? text : qsTr("Audio"));
        case "videonote": return "📹 " + qsTr("Video message");
        case "poll": return "📊 " + text;
        default: return qsTr("Message");
        }
    }

    // TDLib errors come as server codes; the common ones get a readable text.
    function errorMessage(raw) {
        if (raw === "")
            return "";
        if (raw.startsWith("Too Many Requests") || raw.startsWith("FLOOD_WAIT"))
            return qsTr("Too many attempts, try again later");
        switch (raw) {
        case "PHONE_NUMBER_INVALID": return qsTr("Invalid phone number");
        case "USERNAME_OCCUPIED":
        case "USERNAME_PURCHASE_AVAILABLE": return qsTr("This username is taken");
        case "USERNAME_INVALID": return qsTr("A username has 5–32 characters: a–z, 0–9 and underscores, starting with a letter");
        case "USERNAME_NOT_MODIFIED": return "";
        case "FIRSTNAME_INVALID": return qsTr("Enter a first name");
        case "ABOUT_TOO_LONG": return qsTr("The bio is too long");
        case "NOT_ON_TELEGRAM": return qsTr("This number is not on Telegram");
        case "CONTACT_NAME_EMPTY": return qsTr("Enter a name");
        case "PHOTO_INVALID_DIMENSIONS":
        case "PHOTO_CROP_SIZE_SMALL":
        case "IMAGE_PROCESS_FAILED": return qsTr("This picture cannot be used");
        case "PHONE_NUMBER_BANNED": return qsTr("This phone number is banned");
        case "PHONE_CODE_INVALID": return qsTr("Wrong code");
        case "PHONE_CODE_EXPIRED": return qsTr("The code has expired, request a new one");
        case "PASSWORD_HASH_INVALID": return qsTr("Wrong password");
        case "CODE_INVALID":
        case "PASSWORD_RECOVERY_CODE_INVALID":
        case "EMAIL_VERIFY_CODE_INVALID":
        case "EMAIL_CODE_INVALID": return qsTr("Wrong code");
        case "PASSWORD_RECOVERY_EXPIRED":
        case "CODE_EXPIRED": return qsTr("The code has expired, request a new one");
        case "EMAIL_INVALID": return qsTr("Invalid email address");
        case "PASSWORD_MISSING": return qsTr("Two-step verification is off");
        case "CHAT_NOT_MODIFIED":
        case "CHAT_ABOUT_NOT_MODIFIED":
        case "CHAT_TITLE_NOT_MODIFIED": return "";
        case "CHAT_ADMIN_REQUIRED":
        case "CHAT_WRITE_FORBIDDEN": return qsTr("You don't have the rights for this");
        case "RIGHT_FORBIDDEN": return qsTr("You can't give rights you don't have");
        case "USER_PRIVACY_RESTRICTED": return qsTr("Some people's privacy settings don't let you add them; send them the invite link instead");
        case "USER_NOT_MUTUAL_CONTACT": return qsTr("Only mutual contacts can be added");
        case "USER_ALREADY_PARTICIPANT": return qsTr("Already a member");
        case "USERS_TOO_MUCH": return qsTr("The group is full");
        case "ADMINS_TOO_MUCH": return qsTr("Too many administrators");
        case "USER_CHANNELS_TOO_MUCH": return qsTr("This person is in too many groups and channels");
        case "CHANNELS_ADMIN_PUBLIC_TOO_MUCH": return qsTr("You have too many public groups and channels");
        case "CHAT_TITLE_EMPTY": return qsTr("Enter a name");
        case "CHAT_ABOUT_TOO_LONG": return qsTr("The description is too long");
        case "ADMIN_RANK_INVALID":
        case "ADMIN_RANK_EMOJI_NOT_ALLOWED": return qsTr("This title cannot be used");
        case "NEW_SALT_INVALID":
        case "NEW_SETTINGS_INVALID": return qsTr("Could not change the password, try again");
        default: return raw;
        }
    }

    Component.onCompleted: setLanguage(settings.language)

    Loader {
        anchors.fill: parent
        sourceComponent: app.client.authState === "ready" ? home : login
    }

    Component {
        id: login
        LoginPage { client: app.client; theme: app }
    }

    // Sidebar with the chat list on the left, the open chat on the right; a narrow
    // app shows one of them at a time. Side menu sections open as modal windows.
    Component {
        id: home

        Item {
            id: homeView

            // 0 while no chat is open (TDLib never uses 0 as a chat id).
            property real openChatId: 0
            property string openChatTitle: ""
            property string openChatAvatarPath: ""
            property string openChatAvatarMini: ""
            // Saved Messages shows a bookmark instead of one's own photo.
            property bool openChatSaved: false
            // A message to show in the open chat (picked in search); 0 for none.
            property real openChatMessageId: 0
            // Its forum topic, when the message is in one.
            property int openChatTopicId: 0
            // The side menu section open in a modal window: "settings", "contacts",
            // "profile", "calls"; "" for none.
            property string section: ""
            // Whose profile the "info" section shows.
            property real infoChatId: 0
            property real infoUserId: 0
            readonly property bool wide: width >= 720
            readonly property bool rightShown: openChatId !== 0

            function openChat(chatId, title, avatarPath, avatarMini, saved, messageId, topicId) {
                section = "";
                // Reset first, so picking the same message again still moves there.
                openChatMessageId = 0;
                openChatTopicId = topicId || 0;
                openChatTitle = title;
                openChatAvatarPath = avatarPath || "";
                openChatAvatarMini = avatarMini || "";
                openChatSaved = saved === true;
                openChatId = chatId;
                openChatMessageId = messageId || 0;
            }
            function closeRight() {
                openChatId = 0;
                openChatTitle = "";
            }

            Connections {
                target: app.client
                function onSavedMessagesReady(chatId) {
                    homeView.openChat(chatId, qsTr("Saved Messages"), "", "", true);
                }
                function onOpenExternally(url) {
                    Qt.openUrlExternally(url);
                }
                // A contact picked in the contacts section, or a link's chat.
                function onChatReady(chatId, title, avatarPath, avatarMini) {
                    homeView.openChat(chatId, title, avatarPath, avatarMini);
                }

                // TDLib already skipped muted chats; Lunar adds its own switch and
                // stays quiet about the chat the user is looking at.
                function onNotificationReceived(id, chatId, title, sender, kind, text, showPreview, avatarPath, silent) {
                    if (!app.notifications)
                        return;
                    const looking = Qt.application.state === Qt.ApplicationActive
                                  && homeView.openChatId === chatId;
                    if (looking)
                        return;
                    const body = !showPreview ? qsTr("New message")
                               : (sender !== "" ? sender + ": " : "") + app.messageText(kind, text);
                    app.client.showNotification(id, chatId, title, body, avatarPath, silent, qsTr("Reply"));
                }
                function onNotificationClicked(chatId, title, avatarPath, avatarMini) {
                    const window = app.Window.window;
                    if (window) {
                        window.show();
                        window.raise();
                        window.requestActivate();
                    }
                    homeView.openChat(chatId, title, avatarPath, avatarMini);
                }
            }

            ChatListPage {
                id: sidebar

                anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
                width: homeView.wide ? Math.max(280, Math.min(400, homeView.width * 0.34)) : homeView.width
                visible: homeView.wide || !homeView.rightShown
                client: app.client
                theme: app
                selectedChatId: homeView.openChatId
                onChatOpened: (chatId, title, avatarPath, avatarMini, messageId, topicId) => homeView.openChat(chatId, title, avatarPath, avatarMini, false, messageId, topicId)
                onMenuRequested: menu.open()
            }

            Rectangle {
                id: divider

                anchors { left: sidebar.right; top: parent.top; bottom: parent.bottom }
                width: homeView.wide ? 1 : 0
                visible: homeView.wide
                color: app.surface
            }

            Item {
                anchors { left: homeView.wide ? divider.right : parent.left; right: parent.right; top: parent.top; bottom: parent.bottom }
                visible: homeView.wide || homeView.rightShown

                Text {
                    anchors.centerIn: parent
                    visible: !homeView.rightShown
                    color: app.muted
                    font.pixelSize: 14
                    text: qsTr("Select a chat on the left")
                }

                // One ChatPage for all chats: switching only changes its chatId.
                Loader {
                    anchors.fill: parent
                    active: homeView.openChatId !== 0

                    sourceComponent: ChatPage {
                        theme: app
                        chatId: homeView.openChatId
                        focusMessageId: homeView.openChatMessageId
                        focusTopicId: homeView.openChatTopicId
                        title: homeView.openChatTitle
                        avatarPath: homeView.openChatAvatarPath
                        avatarMini: homeView.openChatAvatarMini
                        avatarIcon: homeView.openChatSaved ? "saved" : ""
                        showBack: !homeView.wide
                        onBack: homeView.closeRight()
                        // Telegram links and mentions open their chat (chatReady below);
                        // other addresses come back as openExternally.
                        onLinkActivated: link => app.client.openLink(link)
                        client: app.client
                        onInfoRequested: (chatId, userId) => {
                            homeView.infoChatId = chatId;
                            homeView.infoUserId = userId;
                            homeView.section = "info";
                        }
                        onChatRequested: (chatId, title, avatarPath, avatarMini) => homeView.openChat(chatId, title, avatarPath, avatarMini)
                    }
                }
            }

            // Opening a chat from contacts or calls closes the window.
            SectionPage {
                client: app.client
                theme: app
                section: homeView.section
                infoChatId: homeView.infoChatId
                infoUserId: homeView.infoUserId
                openChatId: homeView.openChatId
                onDismissed: homeView.section = ""
                onChatRequested: (chatId, title, avatarPath, avatarMini) => homeView.openChat(chatId, title, avatarPath, avatarMini)
            }

            SideMenu {
                id: menu

                theme: app
                languages: app.client.languages.split(",")
                height: homeView.height
                onSaved: app.client.openSavedMessages()
                onSectionChosen: (name) => homeView.section = name
            }
        }
    }
}
