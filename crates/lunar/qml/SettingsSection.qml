import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

import lunar

// "Settings": a menu that opens sub-pages inside the same window. On top, the
// account card; below, groups of rows separated by bands: my account,
// notifications, privacy (who sees what, blocked users), data and storage (what
// is on disk, clearing it, cache limits), devices, background (tray, launch at
// login), appearance, language; then logging out.
//
// SectionPage reads `pageTitle` and `depth` for its header and calls `back()`.
Item {
    id: sectionView

    property var client
    // The App root: colors plus `dark`, `notifications`, `setLanguage()`.
    property var theme

    readonly property int depth: stack.depth
    readonly property string pageTitle: stack.currentItem && stack.currentItem.title ? stack.currentItem.title : ""

    readonly property var profile: client.profile !== "" ? JSON.parse(client.profile) : null
    readonly property var scopes: client.notifySettings !== "" ? JSON.parse(client.notifySettings) : []
    readonly property var notifyExceptions: client.notifyExceptions !== "" ? JSON.parse(client.notifyExceptions) : []
    readonly property var sessions: client.sessions !== "" ? JSON.parse(client.sessions) : null
    readonly property var privacy: client.privacy !== "" ? JSON.parse(client.privacy) : []
    readonly property var blocked: client.blocked !== "" ? JSON.parse(client.blocked) : null
    readonly property var storage: client.storage !== "" ? JSON.parse(client.storage) : null
    readonly property var twoStep: client.twoStep !== "" ? JSON.parse(client.twoStep) : null
    // Everything on disk: downloads, the message database, Lunar's caches.
    readonly property real storageTotal: storage ? storage.categories.reduce((sum, c) => sum + c.size, 0)
                                                   + storage.database + storage.ownCache : 0
    readonly property var categoryNames: ({
        photo: qsTr("Photos"), video: qsTr("Videos"), videonote: qsTr("Video messages"),
        voice: qsTr("Voice messages"), audio: qsTr("Music"), document: qsTr("Files"),
        sticker: qsTr("Stickers and GIFs"), avatar: qsTr("Profile photos"), other: qsTr("Other")
    })
    readonly property var categoryColors: ({
        photo: "#60a5fa", video: "#a78bfa", videonote: "#f472b6", voice: "#34d399", audio: "#fbbf24",
        document: "#fb923c", sticker: "#2dd4bf", avatar: "#f87171", other: "#94a3b8"
    })
    readonly property var keepChoices: [{ days: 3, name: qsTr("3 days") }, { days: 7, name: qsTr("1 week") },
                                        { days: 30, name: qsTr("1 month") }, { days: 0, name: qsTr("Forever") }]
    readonly property var sizeChoices: [{ gb: 5, name: qsTr("5 GB") }, { gb: 16, name: qsTr("16 GB") },
                                        { gb: 32, name: qsTr("32 GB") }, { gb: 0, name: qsTr("No limit") }]

    function formatBytes(bytes) {
        const units = [qsTr("B"), qsTr("KB"), qsTr("MB"), qsTr("GB")];
        let value = Math.max(0, bytes);
        let i = 0;
        while (value >= 1024 && i < units.length - 1) {
            value /= 1024;
            ++i;
        }
        return (i === 0 ? value : value.toFixed(value < 10 ? 1 : 0)) + " " + units[i];
    }

    // In the order of TgClient's `privacy` JSON (PRIVACY_SETTINGS in tg.rs).
    readonly property var privacyTitles: ({
        phone: { title: qsTr("Phone Number"), question: qsTr("Who can see my phone number?") },
        status: { title: qsTr("Last Seen & Online"), question: qsTr("Who can see my last seen time?") },
        photo: { title: qsTr("Profile Photos"), question: qsTr("Who can see my profile photos?") },
        bio: { title: qsTr("Bio"), question: qsTr("Who can see my bio?") },
        birthdate: { title: qsTr("Date of Birth"), question: qsTr("Who can see my date of birth?") },
        forwards: { title: qsTr("Forwarded Messages"), question: qsTr("Who can add a link to my account when forwarding my messages?") },
        calls: { title: qsTr("Calls"), question: qsTr("Who can call me?") },
        invites: { title: qsTr("Groups & Channels"), question: qsTr("Who can add me to groups and channels?") }
    })
    readonly property var levelNames: [qsTr("Everybody"), qsTr("My Contacts"), qsTr("Nobody")]

    // "My Contacts (-2, +1)": the level, then exceptions set in Telegram's apps.
    function privacyValue(row) {
        if (!row)
            return "";
        const extra = [];
        if (row.restricted > 0 && row.level !== 2)
            extra.push("−" + row.restricted);
        if (row.allowed > 0 && row.level !== 0)
            extra.push("+" + row.allowed);
        return levelNames[row.level] + (extra.length > 0 ? " (" + extra.join(", ") + ")" : "");
    }

    // Back to the previous page; false on the main one.
    function back() {
        if (stack.depth <= 1)
            return false;
        stack.pop();
        return true;
    }
    function scope(name) {
        return scopes.find(s => s.scope === name) || { muted: false, showPreview: true };
    }
    function scopeIndex(name) {
        return ["private", "group", "channel"].indexOf(name);
    }
    function languageName(code) {
        // Qt calls "en" "American English"; the source language is just English.
        if (code === "en")
            return "English";
        const name = Qt.locale(code).nativeLanguageName;
        return name.charAt(0).toUpperCase() + name.slice(1);
    }
    function formatDate(unix) {
        const date = new Date(unix * 1000);
        if (date.toDateString() === new Date().toDateString())
            return date.toLocaleTimeString(Qt.locale(), "HH:mm");
        return date.toLocaleDateString(Qt.locale(), "dd.MM.yy");
    }

    Component.onCompleted: {
        client.loadProfile();
        client.loadNotifySettings();
        client.loadSessions();
        client.loadPrivacy();
        client.loadBlocked();
        client.loadTwoStep();
    }

    // --- Building blocks ---------------------------------------------------

    // Space between groups of rows.
    component Band: Rectangle {
        Layout.fillWidth: true
        Layout.preferredHeight: 8
        color: sectionView.theme.bg
    }
    component Heading: Text {
        Layout.fillWidth: true
        Layout.leftMargin: 20
        Layout.topMargin: 14
        Layout.bottomMargin: 4
        color: sectionView.theme.accent
        font.pixelSize: 13
        font.weight: Font.DemiBold
    }
    // A menu row: icon, label, and an optional value on the right.
    component MenuRow: ItemDelegate {
        id: menuRow

        property string iconName
        property string value
        property color tint: sectionView.theme.fg

        Layout.fillWidth: true
        implicitHeight: 44
        leftPadding: 20
        rightPadding: 20

        contentItem: RowLayout {
            spacing: 18

            Icon {
                visible: menuRow.iconName !== ""
                name: menuRow.iconName
                color: menuRow.tint === sectionView.theme.fg ? sectionView.theme.muted : menuRow.tint
            }
            Text {
                Layout.fillWidth: true
                elide: Text.ElideRight
                color: menuRow.tint
                font.pixelSize: 15
                text: menuRow.text
            }
            Text {
                visible: menuRow.value !== ""
                color: sectionView.theme.accent
                font.pixelSize: 15
                text: menuRow.value
            }
        }
        background: Rectangle {
            color: menuRow.hovered ? sectionView.theme.surfaceHover : "transparent"
        }
    }
    // A sub-page: scrolls, rows top to bottom.
    // A text field in a settings form.
    component FormField: TextField {
        id: formField

        Layout.fillWidth: true
        Layout.leftMargin: 20
        Layout.rightMargin: 20
        Layout.topMargin: 8
        color: sectionView.theme.fg
        placeholderTextColor: sectionView.theme.muted
        font.pixelSize: 15
        leftPadding: 14
        rightPadding: 14
        topPadding: 10
        bottomPadding: 10
        background: Rectangle {
            radius: 10
            color: sectionView.theme.surface
            border.width: 1
            border.color: formField.activeFocus ? sectionView.theme.accent : "transparent"
        }
    }
    // The main button of a settings form.
    component FormButton: Button {
        id: formButton

        property bool danger: false

        Layout.fillWidth: true
        Layout.leftMargin: 20
        Layout.rightMargin: 20
        Layout.topMargin: 14
        contentItem: Text {
            text: formButton.text
            color: formButton.danger ? "#ffffff" : sectionView.theme.accentText
            font.pixelSize: 15
            font.weight: Font.DemiBold
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle {
            implicitHeight: 42
            radius: 10
            color: formButton.danger ? sectionView.theme.danger : sectionView.theme.accent
            opacity: formButton.enabled ? (formButton.down ? 0.8 : 1) : 0.4
        }
    }
    // A paragraph of explanation under a heading or a form.
    component Note: Text {
        Layout.fillWidth: true
        Layout.leftMargin: 20
        Layout.rightMargin: 20
        Layout.topMargin: 6
        wrapMode: Text.Wrap
        color: sectionView.theme.muted
        font.pixelSize: 13
    }

    component SubPage: Flickable {
        property string title
        default property alias rows: column.data

        contentHeight: column.implicitHeight + 16
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.vertical: ScrollBar {}

        ColumnLayout {
            id: column

            width: parent.width
            spacing: 0
        }
    }

    StackView {
        id: stack

        anchors.fill: parent
        initialItem: mainPage
    }

    // --- Main page ---------------------------------------------------------

    Component {
        id: mainPage

        SubPage {
            // The account card: photo, name, phone, username.
            ItemDelegate {
                id: card

                Layout.fillWidth: true
                implicitHeight: 104
                leftPadding: 20
                rightPadding: 20
                onClicked: stack.push(accountPage)

                contentItem: RowLayout {
                    spacing: 18

                    LiveAvatar {
                        Layout.preferredWidth: 72
                        Layout.preferredHeight: 72
                        client: sectionView.client
                        title: sectionView.profile ? sectionView.profile.firstName : ""
                        colorKey: sectionView.profile ? sectionView.profile.userId : 0
                        avatar: sectionView.profile ? sectionView.profile.avatar : ({})
                    }
                    Column {
                        Layout.fillWidth: true
                        spacing: 3

                        Text {
                            width: parent.width
                            elide: Text.ElideRight
                            color: sectionView.theme.fg
                            font.pixelSize: 17
                            font.weight: Font.DemiBold
                            text: sectionView.profile ? (sectionView.profile.firstName + " " + sectionView.profile.lastName).trim() : ""
                        }
                        Text {
                            color: sectionView.theme.fg
                            font.pixelSize: 14
                            text: sectionView.profile && sectionView.profile.phone !== "" ? "+" + sectionView.profile.phone : ""
                        }
                        Text {
                            visible: text !== ""
                            color: sectionView.theme.muted
                            font.pixelSize: 14
                            text: sectionView.profile && sectionView.profile.username !== "" ? "@" + sectionView.profile.username : ""
                        }
                    }
                }
                background: Rectangle {
                    color: card.hovered ? sectionView.theme.surfaceHover : "transparent"
                }
            }

            Band {}

            MenuRow {
                iconName: "profile"
                text: qsTr("My Account")
                onClicked: stack.push(accountPage)
            }
            MenuRow {
                iconName: "bell"
                text: qsTr("Notifications")
                onClicked: stack.push(notificationsPage)
            }
            MenuRow {
                iconName: "lock"
                text: qsTr("Privacy and Security")
                onClicked: stack.push(privacyPage)
            }
            MenuRow {
                iconName: "storage"
                text: qsTr("Data and Storage")
                value: sectionView.storage ? sectionView.formatBytes(sectionView.storageTotal) : ""
                onClicked: {
                    sectionView.client.loadStorage();
                    stack.push(storagePage);
                }
            }
            MenuRow {
                iconName: "devices"
                text: qsTr("Devices")
                value: sectionView.sessions ? String(sectionView.sessions.length) : ""
                onClicked: stack.push(devicesPage)
            }
            MenuRow {
                iconName: "tray"
                text: qsTr("Background")
                onClicked: stack.push(backgroundPage)
            }
            MenuRow {
                iconName: "moon"
                text: qsTr("Appearance")
                onClicked: stack.push(appearancePage)
            }
            MenuRow {
                iconName: "language"
                text: qsTr("Language")
                value: sectionView.languageName(Qt.uiLanguage)
                onClicked: stack.push(languagePage)
            }

            Band {}

            MenuRow {
                iconName: "logout"
                text: qsTr("Log out of Lunar")
                tint: sectionView.theme.danger
                onClicked: {
                    confirm.sessionId = "";
                    confirm.open();
                }
            }

            Band {}

            Text {
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: 12
                color: sectionView.theme.muted
                font.pixelSize: 12
                text: Qt.application.name + " " + Qt.application.version
            }
        }
    }

    // --- Sub-pages ---------------------------------------------------------

    Component {
        id: accountPage

        ProfileSection {
            readonly property string title: qsTr("My Account")
            client: sectionView.client
            theme: sectionView.theme
        }
    }

    Component {
        id: notificationsPage

        SubPage {
            title: qsTr("Notifications")

            Heading { text: qsTr("This computer") }
            ToggleRow {
                Layout.fillWidth: true
                theme: sectionView.theme
                iconName: "bell"
                text: qsTr("Desktop notifications")
                note: qsTr("On this computer only")
                on: sectionView.theme.notifications
                onFlipped: sectionView.theme.notifications = !sectionView.theme.notifications
            }

            Band { Layout.topMargin: 8 }

            Heading { text: qsTr("For your Telegram account, on all devices:") }
            ScopeRows { scope: "private"; iconName: "profile"; title: qsTr("Private chats") }
            ScopeRows { scope: "group"; iconName: "contacts"; title: qsTr("Groups") }
            ScopeRows { scope: "channel"; iconName: "channel"; title: qsTr("Channels") }

            Component.onCompleted: sectionView.client.loadNotifyExceptions()

            // Chats with their own setting, which the defaults above do not change.
            Band {
                Layout.topMargin: 8
                visible: sectionView.notifyExceptions.length > 0
            }
            Heading {
                visible: sectionView.notifyExceptions.length > 0
                text: qsTr("Exceptions")
            }
            Repeater {
                model: sectionView.notifyExceptions

                Item {
                    id: exceptionRow

                    required property var modelData

                    Layout.fillWidth: true
                    implicitHeight: 60

                    LiveAvatar {
                        anchors { left: parent.left; leftMargin: 20; verticalCenter: parent.verticalCenter }
                        width: 42
                        height: 42
                        client: sectionView.client
                        title: exceptionRow.modelData.title
                        colorKey: exceptionRow.modelData.chatId
                        avatar: exceptionRow.modelData.avatar
                    }
                    Column {
                        anchors { left: parent.left; leftMargin: 76; right: resetButton.left; rightMargin: 12; verticalCenter: parent.verticalCenter }
                        spacing: 2

                        Text {
                            width: parent.width
                            elide: Text.ElideRight
                            color: sectionView.theme.fg
                            font.pixelSize: 15
                            font.weight: Font.DemiBold
                            text: exceptionRow.modelData.title
                        }
                        Text {
                            width: parent.width
                            elide: Text.ElideRight
                            color: sectionView.theme.muted
                            font.pixelSize: 13
                            text: exceptionRow.modelData.muted ? qsTr("Muted") : qsTr("Notifications on")
                        }
                    }
                    Button {
                        id: resetButton

                        anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
                        flat: true
                        text: qsTr("Reset")
                        onClicked: sectionView.client.resetChatNotify(exceptionRow.modelData.chatId)
                        contentItem: Text {
                            color: sectionView.theme.accent
                            font.pixelSize: 13
                            text: resetButton.text
                        }
                    }
                }
            }
        }
    }

    // Telegram's defaults for one kind of chat; chats with their own settings
    // (exceptions) keep them.
    component ScopeRows: ColumnLayout {
        id: scopeRows

        property string scope
        property string title
        property string iconName
        readonly property var value: sectionView.scope(scope)

        Layout.fillWidth: true
        spacing: 0

        ToggleRow {
            Layout.fillWidth: true
            theme: sectionView.theme
            iconName: scopeRows.iconName
            text: scopeRows.title
            on: !scopeRows.value.muted
            onFlipped: sectionView.client.setNotifyScope(sectionView.scopeIndex(scopeRows.scope), !scopeRows.value.muted, scopeRows.value.showPreview)
        }
        ToggleRow {
            Layout.fillWidth: true
            // Under the label of the row above.
            leftPadding: 60
            visible: !scopeRows.value.muted
            theme: sectionView.theme
            text: qsTr("Message preview")
            on: scopeRows.value.showPreview
            onFlipped: sectionView.client.setNotifyScope(sectionView.scopeIndex(scopeRows.scope), scopeRows.value.muted, !scopeRows.value.showPreview)
        }
    }

    Component {
        id: privacyPage

        SubPage {
            title: qsTr("Privacy and Security")

            MenuRow {
                iconName: "key"
                text: qsTr("Two-Step Verification")
                value: sectionView.twoStep ? (sectionView.twoStep.hasPassword ? qsTr("On") : qsTr("Off")) : ""
                onClicked: {
                    sectionView.client.loadTwoStep();
                    stack.push(twoStepPage);
                }
            }
            MenuRow {
                iconName: "block"
                text: qsTr("Blocked Users")
                value: sectionView.blocked ? String(sectionView.blocked.length) : ""
                onClicked: stack.push(blockedPage)
            }

            Band { Layout.topMargin: 4 }

            Heading { text: qsTr("Privacy") }
            BusyIndicator {
                Layout.alignment: Qt.AlignHCenter
                visible: sectionView.privacy.length === 0
                running: visible
            }
            Repeater {
                model: sectionView.privacy

                MenuRow {
                    required property var modelData
                    required property int index

                    text: sectionView.privacyTitles[modelData.setting].title
                    value: sectionView.privacyValue(modelData)
                    onClicked: stack.push(privacyChoicePage, { setting: index })
                }
            }

            Band { Layout.topMargin: 8 }

            Heading { text: qsTr("Deleted messages") }
            ToggleRow {
                Layout.fillWidth: true
                theme: sectionView.theme
                iconName: "trash"
                text: qsTr("Keep deleted messages")
                note: qsTr("Messages deleted by others stay in the chat, marked as deleted. Copies are kept only on this computer, for messages from the last 7 days that Lunar has received. Secret chats and self-destructing messages are never kept. Turning this off deletes the copies.")
                on: sectionView.theme.keepDeleted
                onFlipped: sectionView.theme.keepDeleted = !sectionView.theme.keepDeleted
            }
        }
    }

    // Two-step verification: the cloud password asked after the login code.
    // `mode` picks the form: "" (overview), "set", "change", "email", "off".
    Component {
        id: twoStepPage

        SubPage {
            id: twoStepView

            property string mode: ""
            property bool waiting: false
            property string error: ""
            readonly property var ts: sectionView.twoStep

            function run(action) {
                error = "";
                waiting = true;
                action();
            }
            function show(newMode) {
                mode = newMode;
                error = "";
                for (const f of [currentField, newField, repeatField, hintField, emailField, codeField])
                    f.text = "";
            }
            // New password and its repeat must match.
            readonly property bool passwordsMatch: newField.text === repeatField.text

            title: qsTr("Two-Step Verification")

            Connections {
                target: sectionView.client
                function onTwoStepChanged() {
                    if (twoStepView.waiting) {
                        twoStepView.waiting = false;
                        twoStepView.show("");
                    }
                }
                function onTwoStepFailed(error) {
                    twoStepView.waiting = false;
                    twoStepView.error = sectionView.theme.errorMessage(error);
                }
            }

            BusyIndicator {
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: 16
                visible: twoStepView.ts === null || twoStepView.waiting
                running: visible
            }

            // A new recovery address waits for the code mailed to it.
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                visible: twoStepView.ts !== null && twoStepView.ts.pendingEmail !== "" && twoStepView.mode === ""

                Heading { text: qsTr("Confirm recovery email") }
                Note { text: twoStepView.ts ? qsTr("Enter the code sent to %1.").arg(twoStepView.ts.pendingEmail) : "" }
                FormField {
                    id: codeField

                    placeholderText: qsTr("Code")
                    inputMethodHints: Qt.ImhDigitsOnly
                    onAccepted: confirmButton.clicked()
                }
                FormButton {
                    id: confirmButton

                    text: qsTr("Confirm")
                    enabled: codeField.text.trim() !== "" && !twoStepView.waiting
                    onClicked: twoStepView.run(() => sectionView.client.checkRecoveryCode(codeField.text))
                }
                RowLayout {
                    Layout.leftMargin: 20
                    Layout.rightMargin: 20
                    Layout.topMargin: 6

                    Button {
                        flat: true
                        palette.buttonText: sectionView.theme.accent
                        text: qsTr("Resend code")
                        onClicked: twoStepView.run(() => sectionView.client.resendRecoveryCode())
                    }
                    Button {
                        flat: true
                        palette.buttonText: sectionView.theme.accent
                        text: qsTr("Cancel")
                        onClicked: twoStepView.run(() => sectionView.client.cancelRecoveryEmail())
                    }
                }
                Band { Layout.topMargin: 12 }
            }

            // Overview.
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                visible: twoStepView.ts !== null && twoStepView.mode === ""

                Note {
                    Layout.topMargin: 14
                    text: twoStepView.ts && twoStepView.ts.hasPassword
                          ? qsTr("Two-step verification is on. Logging in on a new device asks for your cloud password after the code.")
                          : qsTr("Two-step verification is off. With a cloud password, a login code alone is not enough to get into your account.")
                }
                Note {
                    visible: twoStepView.ts !== null && twoStepView.ts.hasPassword && twoStepView.ts.hint !== ""
                    text: twoStepView.ts ? qsTr("Hint: %1").arg(twoStepView.ts.hint) : ""
                }
                Item { Layout.preferredHeight: 10 }
                MenuRow {
                    visible: twoStepView.ts !== null && !twoStepView.ts.hasPassword
                    iconName: "key"
                    text: qsTr("Set password")
                    onClicked: twoStepView.show("set")
                }
                MenuRow {
                    visible: twoStepView.ts !== null && twoStepView.ts.hasPassword
                    iconName: "key"
                    text: qsTr("Change password")
                    onClicked: twoStepView.show("change")
                }
                MenuRow {
                    visible: twoStepView.ts !== null && twoStepView.ts.hasPassword
                    iconName: "at"
                    text: twoStepView.ts && twoStepView.ts.hasRecoveryEmail ? qsTr("Change recovery email") : qsTr("Set recovery email")
                    onClicked: twoStepView.show("email")
                }
                MenuRow {
                    visible: twoStepView.ts !== null && twoStepView.ts.hasPassword
                    iconName: "lock"
                    text: qsTr("Turn off")
                    tint: sectionView.theme.danger
                    onClicked: twoStepView.show("off")
                }
                Note {
                    visible: twoStepView.ts !== null && twoStepView.ts.hasPassword && !twoStepView.ts.hasRecoveryEmail
                    text: qsTr("No recovery email: if you forget the password, it cannot be recovered.")
                }
            }

            // Forms.
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                visible: twoStepView.mode !== ""

                Heading {
                    text: ({ set: qsTr("Set password"), change: qsTr("Change password"),
                             email: qsTr("Recovery email"), off: qsTr("Turn off two-step verification") })[twoStepView.mode] || ""
                }
                FormField {
                    id: currentField

                    visible: twoStepView.mode === "change" || twoStepView.mode === "email" || twoStepView.mode === "off"
                    placeholderText: qsTr("Current password")
                    echoMode: TextInput.Password
                }
                FormField {
                    id: newField

                    visible: twoStepView.mode === "set" || twoStepView.mode === "change"
                    placeholderText: qsTr("New password")
                    echoMode: TextInput.Password
                }
                FormField {
                    id: repeatField

                    visible: newField.visible
                    placeholderText: qsTr("Repeat new password")
                    echoMode: TextInput.Password
                }
                Note {
                    visible: newField.visible && repeatField.text !== "" && !twoStepView.passwordsMatch
                    color: sectionView.theme.danger
                    text: qsTr("Passwords do not match")
                }
                FormField {
                    id: hintField

                    visible: newField.visible
                    placeholderText: qsTr("Hint (optional)")
                }
                FormField {
                    id: emailField

                    visible: twoStepView.mode === "set" || twoStepView.mode === "email"
                    placeholderText: twoStepView.mode === "set" ? qsTr("Recovery email (optional)") : qsTr("Recovery email")
                    inputMethodHints: Qt.ImhEmailCharactersOnly
                }
                Note {
                    visible: emailField.visible
                    text: qsTr("Telegram mails a code to confirm it. The address lets you recover a forgotten password.")
                }
                Note {
                    visible: twoStepView.mode === "off"
                    text: qsTr("Logging in on a new device will need only the code. The recovery email is removed too.")
                }
                Note {
                    visible: twoStepView.error !== ""
                    color: sectionView.theme.danger
                    text: twoStepView.error
                }
                FormButton {
                    danger: twoStepView.mode === "off"
                    text: twoStepView.mode === "off" ? qsTr("Turn off") : qsTr("Save")
                    enabled: !twoStepView.waiting && (
                        twoStepView.mode === "set" ? newField.text !== "" && twoStepView.passwordsMatch
                        : twoStepView.mode === "change" ? currentField.text !== "" && newField.text !== "" && twoStepView.passwordsMatch
                        : twoStepView.mode === "email" ? currentField.text !== "" && emailField.text.trim() !== ""
                        : currentField.text !== "")
                    onClicked: {
                        const c = sectionView.client;
                        if (twoStepView.mode === "set")
                            twoStepView.run(() => c.setPassword("", newField.text, hintField.text, emailField.text.trim() !== "", emailField.text));
                        else if (twoStepView.mode === "change")
                            twoStepView.run(() => c.setPassword(currentField.text, newField.text, hintField.text, false, ""));
                        else if (twoStepView.mode === "email")
                            twoStepView.run(() => c.setRecoveryEmail(currentField.text, emailField.text));
                        else
                            twoStepView.run(() => c.setPassword(currentField.text, "", "", false, ""));
                    }
                }
                Button {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.topMargin: 4
                    flat: true
                    palette.buttonText: sectionView.theme.accent
                    text: qsTr("Cancel")
                    onClicked: twoStepView.show("")
                }
            }
        }
    }

    // One privacy setting: everybody / my contacts / nobody. Exceptions made in
    // other Telegram apps stay as they are.
    Component {
        id: privacyChoicePage

        SubPage {
            id: choicePage

            property int setting: 0
            readonly property var row: sectionView.privacy[setting]
            readonly property var names: row ? sectionView.privacyTitles[row.setting] : ({})

            title: names.title || ""

            Heading { text: choicePage.names.question || "" }
            Repeater {
                model: sectionView.levelNames

                ItemDelegate {
                    id: levelItem

                    required property string modelData
                    required property int index

                    Layout.fillWidth: true
                    implicitHeight: 48
                    leftPadding: 20
                    rightPadding: 20
                    onClicked: {
                        if (!choicePage.row || choicePage.row.level !== index)
                            sectionView.client.setPrivacyLevel(choicePage.setting, index);
                    }

                    contentItem: RowLayout {
                        Text {
                            Layout.fillWidth: true
                            color: sectionView.theme.fg
                            font.pixelSize: 15
                            text: levelItem.modelData
                        }
                        Icon {
                            visible: choicePage.row && choicePage.row.level === levelItem.index
                            width: 18
                            height: 18
                            strokeWidth: 2
                            name: "check"
                            color: sectionView.theme.accent
                        }
                    }
                    background: Rectangle {
                        color: levelItem.hovered ? sectionView.theme.surfaceHover : "transparent"
                    }
                }
            }
            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 20
                Layout.rightMargin: 20
                Layout.topMargin: 10
                visible: choicePage.row && (choicePage.row.allowed > 0 || choicePage.row.restricted > 0)
                wrapMode: Text.Wrap
                color: sectionView.theme.muted
                font.pixelSize: 13
                text: choicePage.row ? qsTr("Exceptions from other Telegram apps are kept: %1 always allowed, %2 never allowed.")
                                       .arg(choicePage.row.allowed).arg(choicePage.row.restricted) : ""
            }
        }
    }

    Component {
        id: blockedPage

        SubPage {
            title: qsTr("Blocked Users")

            BusyIndicator {
                Layout.alignment: Qt.AlignHCenter
                visible: sectionView.blocked === null
                running: visible
            }
            Text {
                Layout.fillWidth: true
                Layout.topMargin: 24
                visible: sectionView.blocked !== null && sectionView.blocked.length === 0
                horizontalAlignment: Text.AlignHCenter
                color: sectionView.theme.muted
                font.pixelSize: 14
                text: qsTr("No blocked users")
            }
            Repeater {
                model: sectionView.blocked || []

                Item {
                    id: blockedRow

                    required property var modelData

                    Layout.fillWidth: true
                    implicitHeight: 60

                    LiveAvatar {
                        anchors { left: parent.left; leftMargin: 20; verticalCenter: parent.verticalCenter }
                        width: 42
                        height: 42
                        client: sectionView.client
                        title: blockedRow.modelData.name
                        colorKey: blockedRow.modelData.id
                        avatar: blockedRow.modelData.avatar
                    }
                    Column {
                        anchors { left: parent.left; leftMargin: 76; right: unblockButton.left; rightMargin: 12; verticalCenter: parent.verticalCenter }
                        spacing: 2

                        Text {
                            width: parent.width
                            elide: Text.ElideRight
                            color: sectionView.theme.fg
                            font.pixelSize: 15
                            font.weight: Font.DemiBold
                            text: blockedRow.modelData.name
                        }
                        Text {
                            visible: text !== ""
                            width: parent.width
                            elide: Text.ElideRight
                            color: sectionView.theme.muted
                            font.pixelSize: 13
                            text: blockedRow.modelData.username !== "" ? "@" + blockedRow.modelData.username : ""
                        }
                    }
                    Button {
                        id: unblockButton

                        anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
                        flat: true
                        text: qsTr("Unblock")
                        onClicked: sectionView.client.unblock(blockedRow.modelData.id, blockedRow.modelData.isUser)
                        contentItem: Text {
                            color: sectionView.theme.accent
                            font.pixelSize: 13
                            text: unblockButton.text
                        }
                        background: Rectangle {
                            radius: 14
                            color: unblockButton.hovered ? sectionView.theme.surfaceHover : "transparent"
                        }
                    }
                }
            }
        }
    }

    Component {
        id: devicesPage

        SubPage {
            title: qsTr("Devices")

            BusyIndicator {
                Layout.alignment: Qt.AlignHCenter
                visible: sectionView.sessions === null
                running: visible
            }
            Repeater {
                model: sectionView.sessions || []

                Item {
                    id: device

                    required property var modelData
                    required property int index

                    Layout.fillWidth: true
                    implicitHeight: deviceText.implicitHeight + 24 + (heading.visible ? heading.height : 0)

                    // "This device" over the first one, "Other devices" over the second.
                    Text {
                        id: heading

                        x: 20
                        y: 12
                        visible: device.index <= 1 && !(device.index === 1 && sectionView.sessions[0] && !sectionView.sessions[0].current)
                        height: visible ? implicitHeight + 8 : 0
                        color: sectionView.theme.accent
                        font.pixelSize: 13
                        font.weight: Font.DemiBold
                        text: device.modelData.current ? qsTr("This device") : qsTr("Other devices")
                    }
                    Column {
                        id: deviceText

                        anchors { left: parent.left; leftMargin: 20; right: endButton.left; rightMargin: 12; top: heading.bottom; topMargin: 12 }
                        spacing: 2

                        Text {
                            width: parent.width
                            elide: Text.ElideRight
                            color: sectionView.theme.fg
                            font.pixelSize: 15
                            font.weight: Font.DemiBold
                            text: device.modelData.device !== "" ? device.modelData.device : device.modelData.platform
                        }
                        Text {
                            width: parent.width
                            elide: Text.ElideRight
                            color: sectionView.theme.muted
                            font.pixelSize: 13
                            text: [device.modelData.app, device.modelData.location].filter(t => t !== "").join(" · ")
                        }
                        Text {
                            visible: !device.modelData.current
                            color: sectionView.theme.muted
                            font.pixelSize: 12
                            text: qsTr("Active %1").arg(sectionView.formatDate(device.modelData.lastActive))
                        }
                    }
                    Button {
                        id: endButton

                        anchors { right: parent.right; rightMargin: 16; verticalCenter: deviceText.verticalCenter }
                        visible: !device.modelData.current
                        flat: true
                        text: qsTr("Log out")
                        onClicked: {
                            confirm.sessionId = device.modelData.id;
                            confirm.deviceName = device.modelData.device;
                            confirm.open();
                        }
                        contentItem: Text {
                            color: sectionView.theme.danger
                            font.pixelSize: 13
                            text: endButton.text
                        }
                        background: Rectangle {
                            radius: 14
                            color: endButton.hovered ? sectionView.theme.surfaceHover : "transparent"
                        }
                    }
                }
            }
        }
    }

    Component {
        id: backgroundPage

        SubPage {
            title: qsTr("Background")

            Desktop {
                id: desktop
            }

            ToggleRow {
                Layout.fillWidth: true
                theme: sectionView.theme
                iconName: "tray"
                text: qsTr("Keep running in the background")
                note: qsTr("Closing the window leaves Lunar in the tray, with notifications")
                on: sectionView.theme.runInBackground
                onFlipped: sectionView.theme.runInBackground = !sectionView.theme.runInBackground
            }
            ToggleRow {
                Layout.fillWidth: true
                theme: sectionView.theme
                iconName: "power"
                text: qsTr("Launch at login")
                note: qsTr("Starts hidden in the tray")
                on: desktop.autostart
                onFlipped: desktop.setAutostart(!desktop.autostart)
            }
        }
    }

    Component {
        id: storagePage

        SubPage {
            id: storageView

            title: qsTr("Data and Storage")

            Heading { text: qsTr("Storage usage") }
            BusyIndicator {
                Layout.alignment: Qt.AlignHCenter
                visible: sectionView.storage === null
                running: visible
            }
            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 20
                visible: sectionView.storage !== null
                color: sectionView.theme.fg
                font.pixelSize: 22
                font.weight: Font.DemiBold
                text: sectionView.formatBytes(sectionView.storageTotal)
            }
            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 20
                Layout.rightMargin: 20
                visible: sectionView.storage !== null
                wrapMode: Text.Wrap
                color: sectionView.theme.muted
                font.pixelSize: 13
                text: qsTr("Lunar uses this much on this computer. Media and files stay on Telegram's servers: anything cleared downloads again when you open it.")
            }
            // One bar, split by kind of file.
            Row {
                Layout.fillWidth: true
                Layout.leftMargin: 20
                Layout.rightMargin: 20
                Layout.topMargin: 12
                Layout.preferredHeight: 8
                visible: sectionView.storage !== null && sectionView.storageTotal > 0
                spacing: 2

                Repeater {
                    model: sectionView.storage ? sectionView.storage.categories : []

                    Rectangle {
                        required property var modelData

                        height: 8
                        radius: 3
                        width: Math.max(3, (parent.width - 2 * 9) * modelData.size / sectionView.storageTotal)
                        color: sectionView.categoryColors[modelData.category]
                    }
                }
            }

            Item { Layout.preferredHeight: 8 }

            // Each kind: color, name, size; clicking clears it.
            Repeater {
                model: sectionView.storage ? sectionView.storage.categories : []

                ItemDelegate {
                    id: categoryRow

                    required property var modelData

                    Layout.fillWidth: true
                    implicitHeight: 44
                    leftPadding: 20
                    rightPadding: 20
                    onClicked: clearConfirm.ask(modelData.category, 0, sectionView.categoryNames[modelData.category], modelData.size)

                    contentItem: RowLayout {
                        spacing: 14

                        Rectangle {
                            Layout.preferredWidth: 12
                            Layout.preferredHeight: 12
                            radius: 6
                            color: sectionView.categoryColors[categoryRow.modelData.category]
                        }
                        Text {
                            Layout.fillWidth: true
                            color: sectionView.theme.fg
                            font.pixelSize: 15
                            text: sectionView.categoryNames[categoryRow.modelData.category]
                        }
                        Text {
                            color: sectionView.theme.accent
                            font.pixelSize: 15
                            text: sectionView.formatBytes(categoryRow.modelData.size)
                        }
                    }
                    background: Rectangle {
                        color: categoryRow.hovered ? sectionView.theme.surfaceHover : "transparent"
                    }
                }
            }
            MenuRow {
                visible: sectionView.storage !== null && sectionView.storage.ownCache > 0
                iconName: "smile"
                text: qsTr("Emoji and video previews")
                value: sectionView.storage ? sectionView.formatBytes(sectionView.storage.ownCache) : ""
                enabled: false
            }
            MenuRow {
                visible: sectionView.storage !== null
                iconName: "chat"
                text: qsTr("Message database")
                value: sectionView.storage ? sectionView.formatBytes(sectionView.storage.database) : ""
                enabled: false
            }
            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 20
                Layout.rightMargin: 20
                visible: sectionView.storage !== null
                wrapMode: Text.Wrap
                color: sectionView.theme.muted
                font.pixelSize: 12
                text: qsTr("Chats and messages kept for a fast start and offline reading; it shrinks when you log out.")
            }
            MenuRow {
                Layout.topMargin: 6
                visible: sectionView.storage !== null
                iconName: "trash"
                text: qsTr("Clear entire cache")
                tint: sectionView.theme.danger
                onClicked: clearConfirm.ask("", 0, "", sectionView.storageTotal - sectionView.storage.database)
            }

            Band { Layout.topMargin: 8 }

            Heading { text: qsTr("Media") }
            ToggleRow {
                Layout.fillWidth: true
                theme: sectionView.theme
                iconName: "play"
                text: qsTr("Autoplay media")
                note: qsTr("GIFs, video messages, short videos and animated stickers play in the chat, without sound")
                on: sectionView.theme.autoplayMedia
                onFlipped: sectionView.theme.autoplayMedia = !sectionView.theme.autoplayMedia
            }

            Band { Layout.topMargin: 8 }

            Heading { text: qsTr("Cache limits") }
            MenuRow {
                id: keepRow

                iconName: "clock"
                text: qsTr("Keep media")
                value: (sectionView.keepChoices.find(c => c.days === sectionView.theme.keepMediaDays) || sectionView.keepChoices[3]).name
                onClicked: limitMenu.openFor("days", keepRow)
            }
            MenuRow {
                id: sizeRow

                iconName: "storage"
                text: qsTr("Maximum cache size")
                value: (sectionView.sizeChoices.find(c => c.gb === sectionView.theme.maxCacheGb) || sectionView.sizeChoices[3]).name
                onClicked: limitMenu.openFor("size", sizeRow)
            }
            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 20
                Layout.rightMargin: 20
                Layout.topMargin: 4
                wrapMode: Text.Wrap
                color: sectionView.theme.muted
                font.pixelSize: 12
                text: qsTr("Files you have not opened for that long, and the oldest ones past the size, are deleted from this computer. Checked at start and every hour.")
            }

            Band { Layout.topMargin: 8 }

            Heading {
                visible: sectionView.storage !== null && sectionView.storage.chats.length > 0
                text: qsTr("Chats")
            }
            Repeater {
                model: sectionView.storage ? sectionView.storage.chats : []

                ItemDelegate {
                    id: chatRow

                    required property var modelData

                    Layout.fillWidth: true
                    implicitHeight: 56
                    leftPadding: 20
                    rightPadding: 20
                    onClicked: clearConfirm.ask("", chatRow.modelData.chatId, chatRow.modelData.title, chatRow.modelData.size)

                    contentItem: RowLayout {
                        spacing: 14

                        LiveAvatar {
                            Layout.preferredWidth: 38
                            Layout.preferredHeight: 38
                            client: sectionView.client
                            title: chatRow.modelData.title
                            colorKey: chatRow.modelData.chatId
                            avatar: chatRow.modelData.avatar
                        }
                        Text {
                            Layout.fillWidth: true
                            elide: Text.ElideRight
                            color: sectionView.theme.fg
                            font.pixelSize: 15
                            text: chatRow.modelData.title
                        }
                        Text {
                            color: sectionView.theme.accent
                            font.pixelSize: 15
                            text: sectionView.formatBytes(chatRow.modelData.size)
                        }
                    }
                    background: Rectangle {
                        color: chatRow.hovered ? sectionView.theme.surfaceHover : "transparent"
                    }
                }
            }
        }
    }

    // Choices for the two cache limits.
    Menu {
        id: limitMenu

        property string kind: "days"

        function openFor(kind, item) {
            limitMenu.kind = kind;
            popup(item, item.width - width - 12, item.height);
        }

        Repeater {
            model: limitMenu.kind === "days" ? sectionView.keepChoices : sectionView.sizeChoices

            MenuItem {
                required property var modelData

                text: modelData.name
                checkable: true
                checked: limitMenu.kind === "days" ? modelData.days === sectionView.theme.keepMediaDays
                                                   : modelData.gb === sectionView.theme.maxCacheGb
                onTriggered: {
                    if (limitMenu.kind === "days")
                        sectionView.theme.keepMediaDays = modelData.days;
                    else
                        sectionView.theme.maxCacheGb = modelData.gb;
                    sectionView.theme.trimStorage();
                    sectionView.client.loadStorage();
                }
            }
        }
    }

    // Asks before deleting downloads: of a kind, of a chat, or everything.
    Dialog {
        id: clearConfirm

        property string category: ""
        property real chatId: 0
        property string what: ""
        property real bytes: 0

        function ask(category, chatId, what, size) {
            clearConfirm.category = category;
            clearConfirm.chatId = chatId;
            clearConfirm.what = what;
            clearConfirm.bytes = size;
            open();
        }

        anchors.centerIn: parent
        width: Math.max(240, Math.min(360, sectionView.width - 40))
        modal: true
        title: category === "" && chatId === 0 ? qsTr("Clear entire cache?")
             : chatId !== 0 ? qsTr("Clear files of %1?").arg(what) : qsTr("Clear %1?").arg(what)
        standardButtons: Dialog.Cancel | Dialog.Ok
        // Qt's own button names come untranslated: ours instead.
        onAboutToShow: {
            standardButton(Dialog.Ok).text = qsTr("Clear");
            standardButton(Dialog.Cancel).text = qsTr("Cancel");
        }
        palette.window: sectionView.theme.surface
        palette.windowText: sectionView.theme.fg
        palette.text: sectionView.theme.fg
        palette.button: sectionView.theme.surfaceHover
        palette.buttonText: sectionView.theme.fg
        palette.highlight: sectionView.theme.accent
        background: Rectangle {
            radius: 14
            color: sectionView.theme.surface
        }
        onAccepted: sectionView.client.clearStorage(category, chatId)

        // An explicit content size: letting the Dialog derive it from a wrapped
        // label makes a binding loop.
        contentWidth: width - leftPadding - rightPadding
        contentHeight: clearText.implicitHeight

        Label {
            id: clearText

            width: clearConfirm.contentWidth
            wrapMode: Text.Wrap
            color: sectionView.theme.muted
            text: qsTr("About %1 will be freed. The files stay in Telegram and download again when opened.")
                  .arg(sectionView.formatBytes(clearConfirm.bytes))
        }
    }

    Component {
        id: appearancePage

        SubPage {
            title: qsTr("Appearance")

            ToggleRow {
                Layout.fillWidth: true
                theme: sectionView.theme
                iconName: "moon"
                text: qsTr("Night Mode")
                on: sectionView.theme.dark
                onFlipped: sectionView.theme.dark = !sectionView.theme.dark
            }
        }
    }

    Component {
        id: languagePage

        SubPage {
            title: qsTr("Language")

            Repeater {
                model: sectionView.client.languages.split(",")

                ItemDelegate {
                    id: languageItem

                    required property string modelData

                    Layout.fillWidth: true
                    implicitHeight: 48
                    leftPadding: 20
                    rightPadding: 20
                    onClicked: sectionView.theme.setLanguage(modelData)

                    contentItem: RowLayout {
                        Text {
                            Layout.fillWidth: true
                            color: sectionView.theme.fg
                            font.pixelSize: 15
                            text: sectionView.languageName(languageItem.modelData)
                        }
                        Icon {
                            visible: Qt.uiLanguage === languageItem.modelData
                            width: 18
                            height: 18
                            strokeWidth: 2
                            name: "check"
                            color: sectionView.theme.accent
                        }
                    }
                    background: Rectangle {
                        color: languageItem.hovered ? sectionView.theme.surfaceHover : "transparent"
                    }
                }
            }
        }
    }

    // Asks before logging out this device ("" session) or another one.
    Dialog {
        id: confirm

        property string sessionId: ""
        property string deviceName: ""

        anchors.centerIn: parent
        width: Math.max(240, Math.min(360, sectionView.width - 40))
        modal: true
        title: sessionId === "" ? qsTr("Log out of Lunar?") : qsTr("Log out %1?").arg(deviceName)
        standardButtons: Dialog.Cancel | Dialog.Ok
        // Qt's own button names come untranslated: ours instead.
        onAboutToShow: {
            standardButton(Dialog.Ok).text = qsTr("Log out");
            standardButton(Dialog.Cancel).text = qsTr("Cancel");
        }
        palette.window: sectionView.theme.surface
        palette.windowText: sectionView.theme.fg
        palette.text: sectionView.theme.fg
        palette.button: sectionView.theme.surfaceHover
        palette.buttonText: sectionView.theme.fg
        palette.highlight: sectionView.theme.accent
        background: Rectangle {
            radius: 14
            color: sectionView.theme.surface
        }
        onAccepted: {
            if (sessionId === "")
                sectionView.client.logOut();
            else
                sectionView.client.terminateSession(sessionId);
        }

        contentWidth: width - leftPadding - rightPadding
        contentHeight: confirmText.implicitHeight

        Label {
            id: confirmText

            width: confirm.contentWidth
            wrapMode: Text.Wrap
            color: sectionView.theme.muted
            text: confirm.sessionId === "" ? qsTr("You will need to log in again to use Lunar.")
                                           : qsTr("That device will need to log in again.")
        }
    }
}
