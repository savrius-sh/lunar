import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs

// Managing a group or channel the account owns or administers, one page at a
// time as ChatInfoSection stacks them (its back arrow returns):
//   "manage"            name, description, public link, photo, settings, lists
//   "permissions"       what members may do
//   "members:<filter>"  all, admins, restricted or banned, with a menu per member
//   "admin", "restrict" one member's admin rights or restrictions (`arg`)
//   "add"               contacts to add
// Changes go to TgClient.manageChat(); `chatInfo` reloads after each, and the
// member lists with it. Failures show at the bottom.
//
//     ManageChat { client: tg; theme: app; info: chatInfo; entry: { page: "manage", arg: null } }
Item {
    id: manage

    property var client
    property var theme
    // The chat's `chatInfo`, parsed; its `manage` says what the account may do.
    property var info
    // The page and its argument together, so that a page never starts with the
    // previous page's argument.
    property var entry: ({ page: "", arg: null })
    readonly property string page: entry ? entry.page : ""
    // The member of "admin" and "restrict", or a blank one while the stack
    // changes under a page. Pages read it from `entry` itself: a binding on a
    // derived property could still hold the previous page's member.
    function memberOf(entry) {
        return entry && entry.arg ? entry.arg : { userId: 0, name: "", role: "", title: "", rights: {}, permissions: {} };
    }

    signal openPage(string page, var arg)
    signal back()
    signal profileRequested(real userId)
    signal closeRequested()

    readonly property var m: info && info.manage ? info.manage : null
    readonly property bool isChannel: info !== null && info !== undefined && info.kind === "channel"
    readonly property string pageKind: page.split(":")[0]
    readonly property string filter: page.split(":")[1] || ""
    readonly property real myId: client.profile !== "" ? JSON.parse(client.profile).userId || 0 : 0
    property string error: ""

    onPageChanged: error = ""

    function can(key) {
        return m !== null && (m.isOwner || m.rights[key] === true);
    }

    readonly property string title: {
        switch (pageKind) {
        case "manage": return isChannel ? qsTr("Manage channel") : qsTr("Manage group");
        case "permissions": return qsTr("Permissions");
        case "admin": return qsTr("Admin rights");
        case "restrict": return qsTr("Restrictions");
        case "add": return isChannel ? qsTr("Add subscribers") : qsTr("Add members");
        case "members":
            switch (filter) {
            case "admins": return qsTr("Administrators");
            case "restricted": return qsTr("Exceptions");
            case "banned": return qsTr("Removed users");
            default: return isChannel ? qsTr("Subscribers") : qsTr("Members");
            }
        default: return "";
        }
    }

    // What members may do, in PERMISSION_KEYS order.
    readonly property var permissionKeys: ["messages", "photos", "videos", "files", "music", "voice", "videoNotes",
        "stickers", "polls", "links", "invite", "pin", "changeInfo"]
    function permissionText(key) {
        switch (key) {
        case "messages": return qsTr("Send messages");
        case "photos": return qsTr("Send photos");
        case "videos": return qsTr("Send videos");
        case "files": return qsTr("Send files");
        case "music": return qsTr("Send music");
        case "voice": return qsTr("Send voice messages");
        case "videoNotes": return qsTr("Send video messages");
        case "stickers": return qsTr("Send stickers and GIFs");
        case "polls": return qsTr("Send polls");
        case "links": return qsTr("Embed links");
        case "invite": return qsTr("Add members");
        case "pin": return qsTr("Pin messages");
        case "changeInfo": return qsTr("Change group info");
        default: return key;
        }
    }

    // Admin rights that apply to this kind of chat.
    readonly property var rightKeys: isChannel
        ? ["changeInfo", "post", "edit", "delete", "invite", "postStories", "editStories", "deleteStories", "videoChats", "promote"]
        : ["changeInfo", "delete", "restrict", "invite", "pin", "postStories", "editStories", "deleteStories", "videoChats", "anonymous", "promote"]
    function rightText(key) {
        switch (key) {
        case "changeInfo": return isChannel ? qsTr("Change channel info") : qsTr("Change group info");
        case "post": return qsTr("Post messages");
        case "edit": return qsTr("Edit messages of others");
        case "delete": return isChannel ? qsTr("Delete messages of others") : qsTr("Delete messages");
        case "restrict": return qsTr("Ban users");
        case "invite": return isChannel ? qsTr("Add subscribers") : qsTr("Add members");
        case "pin": return qsTr("Pin messages");
        case "postStories": return qsTr("Post stories");
        case "editStories": return qsTr("Edit stories of others");
        case "deleteStories": return qsTr("Delete stories of others");
        case "videoChats": return isChannel ? qsTr("Manage live streams") : qsTr("Manage video chats");
        case "anonymous": return qsTr("Remain anonymous");
        case "promote": return qsTr("Add new admins");
        default: return key;
        }
    }

    function slowModeText(seconds) {
        if (seconds === 0)
            return qsTr("Off");
        if (seconds < 60)
            return qsTr("%1 s").arg(seconds);
        if (seconds < 3600)
            return qsTr("%1 min").arg(seconds / 60);
        return qsTr("%1 h").arg(seconds / 3600);
    }

    function act(action, value) {
        error = "";
        client.manageChat(info.chatId, action, value === undefined ? "" : String(value));
    }

    Connections {
        target: manage.client
        function onManageFailed(code) {
            manage.error = manage.theme.errorMessage(code);
        }
        function onChatDeleted(chatId) {
            if (manage.info && chatId === manage.info.chatId)
                manage.closeRequested();
        }
    }

    // Copies text without showing anything: TextEdit has the clipboard.
    TextEdit {
        id: clipboard

        visible: false
        function copyText(text) {
            clipboard.text = text;
            clipboard.selectAll();
            clipboard.copy();
        }
    }

    FileDialog {
        id: photoDialog

        title: manage.isChannel ? qsTr("Choose a channel photo") : qsTr("Choose a group photo")
        nameFilters: [qsTr("Images (*.jpg *.jpeg *.png *.webp)")]
        onAccepted: manage.client.setChatPhoto(manage.info.chatId, selectedFile)
    }

    // Asks before something that cannot be undone.
    Dialog {
        id: confirm

        property string text
        property var run

        function ask(title, text, okText, run) {
            confirm.title = title;
            confirm.text = text;
            confirm.run = run;
            okLabel = okText;
            open();
        }
        property string okLabel

        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.max(240, Math.min(360, manage.width - 40))
        modal: true
        standardButtons: Dialog.Cancel | Dialog.Ok
        onAboutToShow: {
            standardButton(Dialog.Ok).text = okLabel;
            standardButton(Dialog.Cancel).text = qsTr("Cancel");
        }
        palette.window: manage.theme.surface
        palette.windowText: manage.theme.fg
        palette.text: manage.theme.fg
        palette.button: manage.theme.surfaceHover
        palette.buttonText: manage.theme.fg
        palette.highlight: manage.theme.accent
        background: Rectangle {
            radius: 14
            color: manage.theme.surface
        }
        onAccepted: run()
        contentWidth: width - leftPadding - rightPadding
        contentHeight: confirmText.implicitHeight

        Label {
            id: confirmText

            width: confirm.contentWidth
            wrapMode: Text.Wrap
            color: manage.theme.muted
            text: confirm.text
        }
    }

    // A scrolling page; its children stack in a column.
    component Page: Flickable {
        default property alias content: pageColumn.data

        contentHeight: pageColumn.implicitHeight + 16
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.vertical: ScrollBar {}

        ColumnLayout {
            id: pageColumn

            width: parent.width
            spacing: 0
        }
    }

    // A small accent heading over a block.
    component Heading: Text {
        Layout.fillWidth: true
        Layout.leftMargin: 20
        Layout.topMargin: 14
        Layout.bottomMargin: 4
        color: manage.theme.accent
        font.pixelSize: 13
        font.weight: Font.DemiBold
    }

    // The gap between blocks.
    component Gap: Rectangle {
        Layout.fillWidth: true
        Layout.topMargin: 12
        Layout.preferredHeight: 8
        color: manage.theme.bg
    }

    // A text field with its name above it.
    component Field: ColumnLayout {
        property alias text: field.text
        property alias label: fieldLabel.text
        property alias placeholder: field.placeholderText
        property alias maximumLength: field.maximumLength

        Layout.fillWidth: true
        Layout.leftMargin: 20
        Layout.rightMargin: 20
        Layout.topMargin: 10
        spacing: 4

        Text {
            id: fieldLabel

            color: manage.theme.muted
            font.pixelSize: 12
        }
        TextField {
            id: field

            Layout.fillWidth: true
            color: manage.theme.fg
            placeholderTextColor: manage.theme.muted
            selectionColor: manage.theme.accent
            selectedTextColor: manage.theme.accentText
            font.pixelSize: 15
            leftPadding: 12
            background: Rectangle {
                radius: 10
                implicitHeight: 40
                color: manage.theme.surface
                border.width: 1
                border.color: field.activeFocus ? manage.theme.accent : "transparent"
            }
        }
    }

    // A row that opens something: icon, label, a count or value on the right.
    component NavRow: ItemDelegate {
        id: nav

        property string iconName
        property string value
        property bool danger: false

        Layout.fillWidth: true
        implicitHeight: 48
        Accessible.name: text

        background: Rectangle {
            color: nav.hovered ? manage.theme.surfaceHover : "transparent"
        }
        contentItem: Item {
            Icon {
                id: navIcon

                anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
                name: nav.iconName
                color: nav.danger ? manage.theme.danger : manage.theme.muted
            }
            Text {
                anchors { left: navIcon.right; leftMargin: 16; right: navValue.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                elide: Text.ElideRight
                color: nav.danger ? manage.theme.danger : manage.theme.fg
                font.pixelSize: 15
                text: nav.text
            }
            Text {
                id: navValue

                anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
                color: manage.theme.muted
                font.pixelSize: 14
                text: nav.value
            }
        }
    }

    // A filled accent button: "Save", "Add".
    component MainButton: Button {
        id: mainButton

        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: 16
        Layout.preferredWidth: Math.max(160, implicitWidth)
        Accessible.name: text

        contentItem: Text {
            horizontalAlignment: Text.AlignHCenter
            color: mainButton.enabled ? manage.theme.accentText : manage.theme.muted
            font.pixelSize: 15
            font.weight: Font.DemiBold
            text: mainButton.text
        }
        background: Rectangle {
            radius: 12
            implicitHeight: 40
            color: !mainButton.enabled ? manage.theme.surface
                 : mainButton.hovered ? Qt.lighter(manage.theme.accent, 1.1) : manage.theme.accent
        }
    }

    // Switches for a set of flags; `values` is a copy the page saves.
    component Flags: ColumnLayout {
        id: flags

        property var keys: []
        property var values: ({})
        property var label: key => key
        // Flags the account cannot give (an admin's own missing rights).
        property var locked: key => false

        function flip(key) {
            const next = Object.assign({}, values);
            next[key] = !next[key];
            values = next;
        }

        Layout.fillWidth: true
        spacing: 0

        Repeater {
            model: flags.keys

            ToggleRow {
                required property string modelData

                Layout.fillWidth: true
                theme: manage.theme
                text: flags.label(modelData)
                on: flags.values[modelData] === true
                enabled: !flags.locked(modelData)
                opacity: enabled ? 1 : 0.45
                onFlipped: flags.flip(modelData)
            }
        }
    }

    Loader {
        id: pageLoader

        anchors { left: parent.left; right: parent.right; top: parent.top; bottom: errorBar.top }
        active: manage.info !== null && manage.info !== undefined && manage.m !== null
        sourceComponent: {
            switch (manage.pageKind) {
            case "manage": return managePage;
            case "permissions": return permissionsPage;
            case "members": return membersPage;
            case "admin": return adminPage;
            case "restrict": return restrictPage;
            case "add": return addPage;
            default: return null;
            }
        }
    }

    BusyIndicator {
        anchors.centerIn: parent
        visible: !pageLoader.active
        running: visible
    }

    Rectangle {
        id: errorBar

        anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
        height: manage.error !== "" ? errorText.implicitHeight + 20 : 0
        visible: height > 0
        color: manage.theme.surface

        Text {
            id: errorText

            anchors { left: parent.left; right: parent.right; margins: 20; verticalCenter: parent.verticalCenter }
            wrapMode: Text.Wrap
            color: manage.theme.danger
            font.pixelSize: 13
            text: manage.error
        }
    }

    Component {
        id: managePage

        Page {
            id: overview

            readonly property var info: manage.info
            readonly property bool editable: manage.can("changeInfo")
            readonly property bool canLink: !manage.m.isBasic && manage.m.isOwner
            readonly property bool changed: titleField.text.trim() !== info.title || aboutField.text !== info.about
                                            || (canLink && linkField.text.trim().replace(/^@/, "") !== info.username)

            function save() {
                if (titleField.text.trim() !== info.title)
                    manage.act("title", titleField.text.trim());
                if (aboutField.text !== info.about)
                    manage.act("description", aboutField.text);
                if (canLink && linkField.text.trim().replace(/^@/, "") !== info.username)
                    manage.act("username", linkField.text.trim());
            }

            Field {
                id: titleField

                visible: overview.editable
                label: manage.isChannel ? qsTr("Channel name") : qsTr("Group name")
                maximumLength: 128
                Component.onCompleted: text = overview.info.title
            }
            Field {
                id: aboutField

                visible: overview.editable
                label: qsTr("Description")
                maximumLength: 255
                Component.onCompleted: text = overview.info.about
            }
            Field {
                id: linkField

                visible: overview.editable && overview.canLink
                label: qsTr("Public link: t.me/…; empty for a private one")
                placeholder: qsTr("username")
                maximumLength: 32
                Component.onCompleted: text = overview.info.username
            }
            RowLayout {
                Layout.leftMargin: 20
                Layout.rightMargin: 20
                Layout.topMargin: 12
                visible: overview.editable
                spacing: 20

                Text {
                    color: manage.theme.accent
                    font.pixelSize: 14
                    text: qsTr("Set photo")
                    TapHandler { onTapped: photoDialog.open() }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                }
                Text {
                    visible: (overview.info.avatar.id || 0) !== 0 || (overview.info.avatar.path || "") !== ""
                    color: manage.theme.danger
                    font.pixelSize: 14
                    text: qsTr("Remove photo")
                    TapHandler { onTapped: manage.act("deletePhoto") }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                }
            }
            MainButton {
                visible: overview.editable
                enabled: overview.changed && titleField.text.trim() !== ""
                text: qsTr("Save")
                onClicked: overview.save()
            }

            Gap { visible: overview.editable }

            ToggleRow {
                Layout.fillWidth: true
                visible: manage.isChannel && overview.editable
                theme: manage.theme
                iconName: "edit"
                text: qsTr("Sign messages")
                note: qsTr("Posts show who wrote them")
                on: manage.m.signMessages
                onFlipped: manage.act("signMessages", !manage.m.signMessages)
            }
            ToggleRow {
                Layout.fillWidth: true
                visible: !manage.isChannel && !manage.m.isBasic && overview.editable
                theme: manage.theme
                iconName: "clock"
                text: qsTr("Chat history for new members")
                note: manage.m.allHistory ? qsTr("New members see earlier messages") : qsTr("New members see only messages after they joined")
                on: manage.m.allHistory
                onFlipped: manage.act("allHistory", !manage.m.allHistory)
            }

            // Slow mode: how long each member waits between messages.
            Heading {
                visible: slowRow.visible
                text: qsTr("Slow mode")
            }
            Flow {
                id: slowRow

                Layout.fillWidth: true
                Layout.leftMargin: 20
                Layout.rightMargin: 20
                visible: !manage.isChannel && !manage.m.isBasic && manage.can("restrict")
                spacing: 6

                Repeater {
                    model: [0, 10, 30, 60, 300, 900, 3600]

                    AbstractButton {
                        id: chip

                        required property int modelData
                        readonly property bool current: manage.m.slowMode === modelData

                        width: chipText.implicitWidth + 20
                        height: 30
                        hoverEnabled: true
                        text: manage.slowModeText(modelData)
                        Accessible.name: qsTr("Slow mode: %1").arg(text)
                        onClicked: if (!current) manage.act("slowMode", modelData)

                        contentItem: Text {
                            id: chipText

                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                            color: chip.current ? manage.theme.accentText : manage.theme.fg
                            font.pixelSize: 13
                            text: chip.text
                        }
                        background: Rectangle {
                            radius: 15
                            color: chip.current ? manage.theme.accent : chip.hovered ? manage.theme.surfaceHover : manage.theme.surface
                        }
                    }
                }
            }

            Gap {}

            NavRow {
                visible: !manage.isChannel && manage.can("restrict")
                iconName: "key"
                text: qsTr("Permissions")
                onClicked: manage.openPage("permissions", null)
            }
            NavRow {
                iconName: "profile"
                text: qsTr("Administrators")
                value: manage.m.adminCount > 0 ? manage.m.adminCount : ""
                onClicked: manage.openPage("members:admins", null)
            }
            NavRow {
                iconName: "contacts"
                text: manage.isChannel ? qsTr("Subscribers") : qsTr("Members")
                value: overview.info.memberCount > 0 ? overview.info.memberCount : ""
                onClicked: manage.openPage("members:all", null)
            }
            NavRow {
                visible: !manage.m.isBasic && manage.can("restrict")
                iconName: "block"
                text: qsTr("Removed users")
                value: manage.m.bannedCount > 0 ? manage.m.bannedCount : ""
                onClicked: manage.openPage("members:banned", null)
            }

            // The primary invite link.
            Heading {
                visible: manage.can("invite")
                text: qsTr("Invite link")
            }
            TextEdit {
                Layout.fillWidth: true
                Layout.leftMargin: 20
                Layout.rightMargin: 20
                visible: manage.can("invite")
                readOnly: true
                selectByMouse: true
                wrapMode: Text.WrapAnywhere
                color: overview.info.inviteLink !== "" ? manage.theme.fg : manage.theme.muted
                selectionColor: manage.theme.accent
                selectedTextColor: manage.theme.accentText
                font.pixelSize: 15
                text: overview.info.inviteLink !== "" ? overview.info.inviteLink : qsTr("No link yet")
            }
            RowLayout {
                Layout.leftMargin: 20
                Layout.topMargin: 8
                visible: manage.can("invite")
                spacing: 20

                Text {
                    visible: overview.info.inviteLink !== ""
                    color: manage.theme.accent
                    font.pixelSize: 14
                    text: qsTr("Copy")
                    TapHandler { onTapped: clipboard.copyText(overview.info.inviteLink) }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                }
                Text {
                    color: manage.theme.accent
                    font.pixelSize: 14
                    text: overview.info.inviteLink !== "" ? qsTr("Reset link") : qsTr("Create link")
                    TapHandler {
                        onTapped: {
                            if (overview.info.inviteLink === "")
                                manage.act("resetLink");
                            else
                                confirm.ask(qsTr("Reset the invite link?"),
                                            qsTr("The current link will stop working, and a new one replaces it."),
                                            qsTr("Reset"), () => manage.act("resetLink"));
                        }
                    }
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                }
            }

            Gap { visible: manage.m.isOwner }

            NavRow {
                visible: manage.m.isOwner
                iconName: "trash"
                danger: true
                text: manage.isChannel ? qsTr("Delete channel") : qsTr("Delete group")
                onClicked: confirm.ask(manage.isChannel ? qsTr("Delete the channel?") : qsTr("Delete the group?"),
                                       manage.isChannel ? qsTr("All subscribers lose the channel and its posts. This cannot be undone.")
                                                        : qsTr("All members lose the group and its messages. This cannot be undone."),
                                       qsTr("Delete"), () => manage.act("delete"))
            }
        }
    }

    Component {
        id: permissionsPage

        Page {
            id: perms

            Heading { text: qsTr("What members can do") }
            Flags {
                id: permFlags

                keys: manage.permissionKeys
                label: key => manage.permissionText(key)
                Component.onCompleted: values = Object.assign({}, manage.m.permissions)
            }
            MainButton {
                enabled: JSON.stringify(permFlags.values) !== JSON.stringify(manage.m.permissions)
                text: qsTr("Save")
                onClicked: manage.act("permissions", JSON.stringify(permFlags.values))
            }

            Gap { visible: !manage.m.isBasic }

            NavRow {
                visible: !manage.m.isBasic
                iconName: "warning"
                text: qsTr("Exceptions")
                value: manage.m.restrictedCount > 0 ? manage.m.restrictedCount : ""
                onClicked: manage.openPage("members:restricted", null)
            }
        }
    }

    Component {
        id: membersPage

        Item {
            id: membersView

            readonly property var listed: {
                const raw = manage.client.chatMembers;
                if (raw === "")
                    return null;
                const data = JSON.parse(raw);
                return data.chatId === manage.info.chatId && data.filter === manage.filter ? data.members : null;
            }
            // The last list, kept while a new one loads.
            property var rows: []
            onListedChanged: if (listed !== null) rows = listed

            function reload() {
                manage.client.loadMembers(manage.info.chatId, manage.filter, search.text.trim());
            }
            Component.onCompleted: reload()

            Connections {
                target: manage.client
                // A change (promoted, removed...) reloads the profile: the list follows.
                function onChatInfoChanged() {
                    if (manage.client.chatInfo !== "")
                        membersView.reload();
                }
            }
            Timer {
                id: searchDelay

                interval: 300
                onTriggered: membersView.reload()
            }

            // The actions for one member, as the account's rights allow.
            function actions(member) {
                const list = [];
                const me = member.userId === manage.myId;
                const kind = manage.isChannel ? "channel" : "group";
                list.push({ text: qsTr("Open profile"), run: () => manage.profileRequested(member.userId) });
                if (me || member.role === "owner")
                    return list;
                const editableAdmin = member.role !== "admin" || member.canBeEdited || manage.m.isOwner;
                if (member.role === "admin" && editableAdmin && manage.can("promote")) {
                    list.push({ text: qsTr("Edit admin rights"), run: () => manage.openPage("admin", member) });
                    list.push({ text: qsTr("Dismiss admin"), run: () => manage.act("demote", member.userId) });
                }
                if ((member.role === "member" || member.role === "restricted") && manage.can("promote"))
                    list.push({ text: qsTr("Promote to admin"), run: () => manage.openPage("admin", member) });
                if ((member.role === "member" || member.role === "restricted") && !manage.isChannel && manage.can("restrict"))
                    list.push({ text: member.role === "restricted" ? qsTr("Edit restrictions") : qsTr("Restrict"),
                                run: () => manage.openPage("restrict", member) });
                if (member.role === "restricted" && manage.can("restrict"))
                    list.push({ text: qsTr("Remove restrictions"), run: () => manage.act("unrestrict", member.userId) });
                if (member.role === "banned" && manage.can("restrict"))
                    list.push({ text: qsTr("Unban"), run: () => manage.act("unban", member.userId) });
                if (member.role !== "banned" && editableAdmin && manage.can("restrict"))
                    list.push({ text: kind === "channel" ? qsTr("Remove from channel") : qsTr("Remove from group"), danger: true,
                                run: () => confirm.ask(qsTr("Remove %1?").arg(member.name),
                                                       manage.m.isBasic ? qsTr("They can be added again later.")
                                                                        : qsTr("They will not be able to come back by an invite link until unbanned."),
                                                       qsTr("Remove"), () => manage.act("remove", member.userId)) });
                return list;
            }

            TextField {
                id: search

                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 12 }
                visible: manage.filter !== "admins"
                height: visible ? implicitHeight : 0
                placeholderText: qsTr("Search")
                placeholderTextColor: manage.theme.muted
                color: manage.theme.fg
                selectionColor: manage.theme.accent
                selectedTextColor: manage.theme.accentText
                font.pixelSize: 15
                leftPadding: 12
                onTextChanged: searchDelay.restart()
                background: Rectangle {
                    radius: 10
                    implicitHeight: 38
                    color: manage.theme.surface
                    border.width: 1
                    border.color: search.activeFocus ? manage.theme.accent : "transparent"
                }
            }

            ListView {
                id: memberList

                anchors { left: parent.left; right: parent.right; top: search.bottom; topMargin: 8; bottom: parent.bottom }
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: membersView.rows
                ScrollBar.vertical: ScrollBar {}

                header: NavRow {
                    width: memberList.width
                    visible: manage.filter === "all" && manage.can("invite")
                    height: visible ? 48 : 0
                    iconName: "plus"
                    text: manage.isChannel ? qsTr("Add subscribers") : qsTr("Add members")
                    onClicked: manage.openPage("add", null)
                }

                delegate: ItemDelegate {
                    id: memberRow

                    required property var modelData

                    width: memberList.width
                    implicitHeight: 56
                    hoverEnabled: true
                    Accessible.name: modelData.name
                    onClicked: {
                        memberMenu.actions = membersView.actions(modelData);
                        memberMenu.popup();
                    }

                    background: Rectangle {
                        color: memberRow.hovered ? manage.theme.surfaceHover : "transparent"
                    }
                    contentItem: Item {
                        LiveAvatar {
                            id: memberAvatar

                            anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
                            width: 40
                            height: 40
                            client: manage.client
                            title: memberRow.modelData.name
                            colorKey: memberRow.modelData.userId
                            avatar: memberRow.modelData.avatar
                        }
                        Text {
                            anchors { left: memberAvatar.right; leftMargin: 12; right: roleText.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                            elide: Text.ElideRight
                            color: manage.theme.fg
                            font.pixelSize: 15
                            text: memberRow.modelData.name
                        }
                        Text {
                            id: roleText

                            anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
                            color: manage.theme.muted
                            font.pixelSize: 12
                            text: memberRow.modelData.title !== "" ? memberRow.modelData.title
                                : memberRow.modelData.role === "owner" ? qsTr("owner")
                                : memberRow.modelData.role === "admin" ? qsTr("admin")
                                : memberRow.modelData.role === "restricted" ? qsTr("restricted") : ""
                        }
                    }
                }
            }

            Text {
                anchors.centerIn: memberList
                visible: membersView.listed !== null && membersView.rows.length === 0
                color: manage.theme.muted
                font.pixelSize: 14
                text: search.text.trim() !== "" ? qsTr("Nobody found") : qsTr("Nobody here")
            }

            // Actions for the member clicked.
            Menu {
                id: memberMenu

                property var actions: []

                Repeater {
                    model: memberMenu.actions

                    MenuItem {
                        id: actionItem

                        required property var modelData

                        leftPadding: 14
                        rightPadding: 14
                        text: modelData.text
                        onTriggered: modelData.run()
                        contentItem: Text {
                            color: actionItem.modelData.danger ? manage.theme.danger : manage.theme.fg
                            font.pixelSize: 14
                            text: actionItem.text
                            verticalAlignment: Text.AlignVCenter
                        }
                        background: Rectangle {
                            implicitWidth: 220
                            radius: 8
                            color: actionItem.highlighted ? manage.theme.surfaceHover : "transparent"
                        }
                    }
                }
                background: Rectangle {
                    implicitWidth: 220
                    radius: 12
                    color: manage.theme.surface
                    border.width: 1
                    border.color: manage.theme.surfaceHover
                }
            }
        }
    }

    Component {
        id: adminPage

        Page {
            id: rightsView

            readonly property var member: manage.memberOf(manage.entry)
            readonly property bool isAdmin: member.role === "admin"

            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 20
                Layout.rightMargin: 20
                Layout.topMargin: 14
                elide: Text.ElideRight
                color: manage.theme.fg
                font.pixelSize: 17
                font.weight: Font.DemiBold
                text: rightsView.member.name
            }
            Heading { text: qsTr("What this admin can do") }
            Flags {
                id: rightFlags

                keys: manage.rightKeys
                label: key => manage.rightText(key)
                // An admin gives only rights they have themselves.
                locked: key => !manage.m.isOwner && manage.m.rights[key] !== true
                Component.onCompleted: {
                    if (rightsView.isAdmin) {
                        values = Object.assign({}, rightsView.member.rights);
                    } else {
                        // Telegram's defaults for a new admin: everything but
                        // adding admins and staying anonymous.
                        const v = {};
                        for (const key of manage.rightKeys)
                            v[key] = key !== "promote" && key !== "anonymous" && !locked(key);
                        values = v;
                    }
                }
            }
            Field {
                id: titleField

                visible: !manage.isChannel
                label: qsTr("Custom title")
                placeholder: qsTr("admin")
                maximumLength: 16
                Component.onCompleted: text = rightsView.member.title
            }
            MainButton {
                text: rightsView.isAdmin ? qsTr("Save") : qsTr("Promote")
                onClicked: {
                    manage.act("promote", JSON.stringify({ userId: rightsView.member.userId, rights: rightFlags.values,
                                                           title: titleField.text.trim() }));
                    manage.back();
                }
            }
            NavRow {
                Layout.topMargin: 12
                visible: rightsView.isAdmin
                iconName: "close"
                danger: true
                text: qsTr("Dismiss admin")
                onClicked: {
                    manage.act("demote", rightsView.member.userId);
                    manage.back();
                }
            }
        }
    }

    Component {
        id: restrictPage

        Page {
            id: restrictView

            readonly property var member: manage.memberOf(manage.entry)

            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 20
                Layout.rightMargin: 20
                Layout.topMargin: 14
                elide: Text.ElideRight
                color: manage.theme.fg
                font.pixelSize: 17
                font.weight: Font.DemiBold
                text: restrictView.member.name
            }
            Heading { text: qsTr("What this member can do") }
            Flags {
                id: memberFlags

                keys: manage.permissionKeys
                label: key => manage.permissionText(key)
                Component.onCompleted: values = Object.assign({}, restrictView.member.role === "restricted"
                                                                  ? restrictView.member.permissions : manage.m.permissions)
            }
            MainButton {
                text: qsTr("Save")
                onClicked: {
                    manage.act("restrict", JSON.stringify({ userId: restrictView.member.userId, permissions: memberFlags.values }));
                    manage.back();
                }
            }
        }
    }

    Component {
        id: addPage

        Item {
            id: addView

            readonly property var contacts: manage.client.contacts !== "" ? JSON.parse(manage.client.contacts) : []
            property var chosen: ({})
            readonly property int count: Object.keys(chosen).length

            Component.onCompleted: manage.client.loadContacts()

            ListView {
                id: contactList

                anchors { left: parent.left; right: parent.right; top: parent.top; bottom: addButton.top; bottomMargin: 8 }
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: addView.contacts
                ScrollBar.vertical: ScrollBar {}

                delegate: ItemDelegate {
                    id: contactRow

                    required property var modelData
                    readonly property bool picked: addView.chosen[modelData.userId] === true

                    width: contactList.width
                    implicitHeight: 56
                    hoverEnabled: true
                    Accessible.role: Accessible.CheckBox
                    Accessible.checked: picked
                    Accessible.name: modelData.name
                    onClicked: {
                        const next = Object.assign({}, addView.chosen);
                        if (picked)
                            delete next[modelData.userId];
                        else
                            next[modelData.userId] = true;
                        addView.chosen = next;
                    }

                    background: Rectangle {
                        color: contactRow.hovered ? manage.theme.surfaceHover : "transparent"
                    }
                    contentItem: Item {
                        LiveAvatar {
                            id: contactAvatar

                            anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
                            width: 40
                            height: 40
                            client: manage.client
                            title: contactRow.modelData.name
                            colorKey: contactRow.modelData.userId
                            avatar: contactRow.modelData.avatar
                        }
                        Text {
                            anchors { left: contactAvatar.right; leftMargin: 12; right: check.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                            elide: Text.ElideRight
                            color: manage.theme.fg
                            font.pixelSize: 15
                            text: contactRow.modelData.name
                        }
                        Rectangle {
                            id: check

                            anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
                            width: 22
                            height: 22
                            radius: 11
                            color: contactRow.picked ? manage.theme.accent : "transparent"
                            border.width: contactRow.picked ? 0 : 1.5
                            border.color: manage.theme.muted

                            Icon {
                                anchors.centerIn: parent
                                width: 16
                                height: 16
                                visible: contactRow.picked
                                name: "check"
                                color: manage.theme.accentText
                                strokeWidth: 2.2
                            }
                        }
                    }
                }
            }
            Text {
                anchors.centerIn: contactList
                visible: addView.contacts.length === 0
                color: manage.theme.muted
                font.pixelSize: 14
                text: qsTr("No contacts")
            }
            MainButton {
                id: addButton

                anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 12 }
                enabled: addView.count > 0
                text: addView.count > 0 ? qsTr("Add %n", "", addView.count) : qsTr("Add")
                onClicked: {
                    manage.act("addMembers", JSON.stringify(Object.keys(addView.chosen).map(Number)));
                    manage.back();
                }
            }
        }
    }
}
