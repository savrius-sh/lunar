import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// The profile of a user, bot, group or channel: picture, name, status or member
// count, then what is known (phone, username, bio or description, link,
// birthday), and for groups the members. A member opens their own profile on top;
// SectionPage's back arrow returns (`depth`, `pageTitle`, `back()`). Groups and
// channels the account administers get "Manage", whose pages (ManageChat) stack
// the same way.
//
//     ChatInfoSection { client: tg; theme: app; chatId: id; userId: 0; openChatId: id }
Item {
    id: sectionView

    property var client
    property var theme
    // What to show first: a chat, or a user when userId is not 0.
    property real chatId: 0
    property real userId: 0
    // The chat open behind the window: "Send message" there would do nothing.
    property real openChatId: 0

    signal chatRequested(real chatId, string title, string avatarPath, string avatarMini)
    // The chat is gone (deleted from "Manage"): close the window.
    signal closeRequested()

    // Profiles and manage pages opened one over another: [{chatId, userId, page,
    // arg}], page "" for a profile.
    property var history: []
    readonly property int depth: history.length
    readonly property var topEntry: history.length > 0 ? history[history.length - 1] : ({ page: "" })
    readonly property var info: client.chatInfo !== "" ? JSON.parse(client.chatInfo) : null
    readonly property string pageTitle: topEntry.page !== "" ? manageLoader.title : info ? info.title : ""

    function show(chatId, userId) {
        history = history.concat([{ chatId: chatId, userId: userId, page: "", arg: null }]);
        client.loadChatInfo(chatId, userId);
        flick.contentY = 0;
    }
    // A manage page of the chat shown now; `chatInfo` stays.
    function openPage(page, arg) {
        history = history.concat([{ chatId: topEntry.chatId, userId: 0, page: page, arg: arg }]);
    }
    function back() {
        if (history.length <= 1)
            return false;
        const left = history[history.length - 1];
        history = history.slice(0, -1);
        // Leaving a profile: the page below shows another chat or user.
        if (left.page === "") {
            client.loadChatInfo(topEntry.chatId, topEntry.userId);
            flick.contentY = 0;
        }
        return true;
    }

    // "online", "last seen today at 14:05", "last seen recently"...
    function presenceText(item) {
        switch (item.presence) {
        case "online":
            return qsTr("online");
        case "offline": {
            const seen = new Date(item.lastSeen * 1000);
            const today = new Date();
            const time = seen.toLocaleTimeString(Qt.locale(), "HH:mm");
            if (seen.toDateString() === today.toDateString())
                return qsTr("last seen today at %1").arg(time);
            const yesterday = new Date(today.getTime() - 24 * 3600 * 1000);
            if (seen.toDateString() === yesterday.toDateString())
                return qsTr("last seen yesterday at %1").arg(time);
            return qsTr("last seen %1").arg(seen.toLocaleDateString(Qt.locale(), "dd.MM.yy"));
        }
        case "recently":
            return qsTr("last seen recently");
        case "lastweek":
            return qsTr("last seen within a week");
        case "lastmonth":
            return qsTr("last seen within a month");
        default:
            return qsTr("last seen a long time ago");
        }
    }
    function subtitle(info) {
        switch (info.kind) {
        case "bot": return qsTr("bot");
        case "deleted": return qsTr("deleted account");
        case "group": return qsTr("%n member(s)", "", info.memberCount);
        case "channel": return qsTr("%n subscriber(s)", "", info.memberCount);
        default: return presenceText(info);
        }
    }
    // A link for "t.me/name" or an invite link, opened like links in messages.
    function linkText(info) {
        if (info.username !== "")
            return "t.me/" + info.username;
        return info.inviteLink.replace(/^https?:\/\//, "");
    }

    Component.onCompleted: show(chatId, userId)

    // A line of the profile: icon, the value (selectable), what it is underneath.
    component InfoRow: Item {
        id: infoRow

        property string iconName
        property string value
        property string richValue
        property string caption
        // Set for values that open something (links, usernames).
        property string link

        Layout.fillWidth: true
        visible: value !== "" || richValue !== ""
        implicitHeight: infoColumn.implicitHeight + 16

        Icon {
            anchors { left: parent.left; leftMargin: 20; top: parent.top; topMargin: 12 }
            name: infoRow.iconName
            color: sectionView.theme.muted
        }
        Column {
            id: infoColumn

            anchors { left: parent.left; leftMargin: 62; right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter }
            spacing: 2

            TextEdit {
                id: valueText

                width: parent.width
                readOnly: true
                selectByMouse: true
                wrapMode: Text.Wrap
                textFormat: infoRow.richValue !== "" || infoRow.link !== "" ? TextEdit.RichText : TextEdit.PlainText
                color: sectionView.theme.fg
                selectionColor: sectionView.theme.accent
                selectedTextColor: sectionView.theme.accentText
                font.pixelSize: 15
                text: {
                    const style = "<style>a { color: " + sectionView.theme.accent + "; text-decoration: none; }</style>";
                    if (infoRow.richValue !== "")
                        return style + infoRow.richValue;
                    if (infoRow.link !== "")
                        // The color inside the link too: Qt drops the style sheet's for a
                        // link that starts the text.
                        return style + "<a href=\"" + infoRow.link + "\"><span style=\"color: " + sectionView.theme.accent + "\">"
                            + infoRow.value.replace(/&/g, "&amp;").replace(/</g, "&lt;") + "</span></a>";
                    return infoRow.value;
                }
                onLinkActivated: link => sectionView.client.openLink(link)

                HoverHandler {
                    cursorShape: valueText.hoveredLink !== "" ? Qt.PointingHandCursor : Qt.IBeamCursor
                }
            }
            Text {
                color: sectionView.theme.muted
                font.pixelSize: 13
                text: infoRow.caption
            }
        }
    }

    BusyIndicator {
        anchors.centerIn: parent
        visible: sectionView.info === null && sectionView.topEntry.page === ""
        running: visible
    }

    Loader {
        id: manageLoader

        readonly property string title: item ? item.title : ""

        anchors.fill: parent
        active: sectionView.topEntry.page !== ""
        sourceComponent: ManageChat {
            client: sectionView.client
            theme: sectionView.theme
            info: sectionView.info
            entry: sectionView.topEntry
            onOpenPage: (page, arg) => sectionView.openPage(page, arg)
            onBack: sectionView.back()
            onProfileRequested: userId => sectionView.show(0, userId)
            onCloseRequested: sectionView.closeRequested()
        }
    }

    Flickable {
        id: flick

        anchors.fill: parent
        visible: sectionView.info !== null && sectionView.topEntry.page === ""
        contentHeight: column.implicitHeight + 16
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.vertical: ScrollBar {}

        ColumnLayout {
            id: column

            width: parent.width
            spacing: 0

            readonly property var info: sectionView.info || ({ avatar: {}, members: [] })

            // A new picture per profile: LiveAvatar starts its download when created.
            Repeater {
                model: sectionView.info ? [sectionView.info] : []

                LiveAvatar {
                    required property var modelData

                    Layout.alignment: Qt.AlignHCenter
                    Layout.topMargin: 8
                    Layout.preferredWidth: 96
                    Layout.preferredHeight: 96
                    client: sectionView.client
                    title: modelData.title
                    colorKey: modelData.userId || modelData.chatId
                    avatar: modelData.avatar
                }
            }
            Text {
                Layout.fillWidth: true
                Layout.topMargin: 12
                Layout.leftMargin: 20
                Layout.rightMargin: 20
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                color: sectionView.theme.fg
                font.pixelSize: 20
                font.weight: Font.DemiBold
                text: column.info.title || ""
            }
            Text {
                Layout.fillWidth: true
                Layout.topMargin: 2
                horizontalAlignment: Text.AlignHCenter
                color: column.info.presence === "online" ? sectionView.theme.accent : sectionView.theme.muted
                font.pixelSize: 14
                text: sectionView.info ? sectionView.subtitle(sectionView.info) : ""
            }

            // Write to them, or open the chat, unless it is the one already open:
            // tiles with an icon over a label, like Telegram's profile actions.
            RowLayout {
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: 16
                spacing: 10

            AbstractButton {
                id: messageButton

                Layout.preferredWidth: Math.max(112, tileLabel.implicitWidth + 32)
                Layout.preferredHeight: 64
                visible: sectionView.info !== null && sectionView.info.kind !== "deleted"
                         && (sectionView.info.chatId === 0 || sectionView.info.chatId !== sectionView.openChatId)
                hoverEnabled: true
                text: column.info.userId ? qsTr("Send message") : qsTr("Open chat")
                Accessible.name: text
                onClicked: {
                    const info = sectionView.info;
                    if (info.chatId !== 0)
                        sectionView.chatRequested(info.chatId, info.title, info.avatar.path || "", info.avatar.mini || "");
                    else
                        sectionView.client.openUserChat(info.userId);
                }

                contentItem: Item {
                    Column {
                        anchors.centerIn: parent
                        spacing: 6

                        Icon {
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: 22
                            height: 22
                            name: "chat"
                            color: sectionView.theme.accent
                        }
                        Text {
                            id: tileLabel

                            anchors.horizontalCenter: parent.horizontalCenter
                            color: sectionView.theme.accent
                            font.pixelSize: 13
                            font.weight: Font.DemiBold
                            text: messageButton.text
                        }
                    }
                }
                background: Rectangle {
                    radius: 14
                    color: messageButton.down ? sectionView.theme.surfaceHover
                         : messageButton.hovered ? sectionView.theme.surfaceHover : sectionView.theme.surface
                }
            }

            // An end-to-end encrypted chat with a person (not a bot, not oneself).
            AbstractButton {
                id: secretButton

                readonly property real myId: sectionView.client.profile !== "" ? JSON.parse(sectionView.client.profile).userId || 0 : 0

                Layout.preferredWidth: Math.max(112, secretLabel.implicitWidth + 32)
                Layout.preferredHeight: 64
                visible: sectionView.info !== null && sectionView.info.kind === "user" && (sectionView.info.userId || 0) !== 0
                         && sectionView.info.userId !== myId
                hoverEnabled: true
                text: qsTr("Secret chat")
                Accessible.name: text
                onClicked: sectionView.client.startSecretChat(sectionView.info.userId)

                contentItem: Item {
                    Column {
                        anchors.centerIn: parent
                        spacing: 6

                        Icon {
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: 22
                            height: 22
                            name: "lock"
                            color: sectionView.theme.accent
                        }
                        Text {
                            id: secretLabel

                            anchors.horizontalCenter: parent.horizontalCenter
                            color: sectionView.theme.accent
                            font.pixelSize: 13
                            font.weight: Font.DemiBold
                            text: secretButton.text
                        }
                    }
                }
                background: Rectangle {
                    radius: 14
                    color: secretButton.hovered ? sectionView.theme.surfaceHover : sectionView.theme.surface
                }
            }

            // Groups and channels the account owns or administers.
            AbstractButton {
                id: manageButton

                Layout.preferredWidth: Math.max(112, manageLabel.implicitWidth + 32)
                Layout.preferredHeight: 64
                visible: sectionView.info !== null && !sectionView.info.userId && sectionView.info.manage !== null
                         && sectionView.info.manage !== undefined
                hoverEnabled: true
                text: qsTr("Manage")
                Accessible.name: text
                onClicked: sectionView.openPage("manage", null)

                contentItem: Item {
                    Column {
                        anchors.centerIn: parent
                        spacing: 6

                        Icon {
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: 22
                            height: 22
                            name: "settings"
                            color: sectionView.theme.accent
                        }
                        Text {
                            id: manageLabel

                            anchors.horizontalCenter: parent.horizontalCenter
                            color: sectionView.theme.accent
                            font.pixelSize: 13
                            font.weight: Font.DemiBold
                            text: manageButton.text
                        }
                    }
                }
                background: Rectangle {
                    radius: 14
                    color: manageButton.hovered ? sectionView.theme.surfaceHover : sectionView.theme.surface
                }
            }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.topMargin: 16
                Layout.preferredHeight: 8
                color: sectionView.theme.bg
            }

            InfoRow {
                iconName: "phone"
                value: column.info.phone ? "+" + column.info.phone : ""
                caption: qsTr("Mobile")
            }
            InfoRow {
                iconName: "at"
                value: column.info.userId && column.info.username ? "@" + column.info.username : ""
                link: column.info.username ? "lunar:mention/" + column.info.username : ""
                caption: qsTr("Username")
            }
            InfoRow {
                iconName: "info"
                value: column.info.about || ""
                richValue: column.info.aboutHtml || ""
                caption: column.info.userId ? qsTr("Bio") : qsTr("Description")
            }
            InfoRow {
                iconName: "link"
                value: !column.info.userId && sectionView.info ? sectionView.linkText(sectionView.info) : ""
                link: column.info.username ? "https://t.me/" + column.info.username : (column.info.inviteLink || "")
                caption: column.info.username ? qsTr("Link") : qsTr("Invite link")
            }
            InfoRow {
                iconName: "gift"
                value: column.info.birthdate || ""
                caption: qsTr("Birthday")
            }
            InfoRow {
                iconName: "contacts"
                value: column.info.commonGroups > 0 ? qsTr("%n group(s) in common", "", column.info.commonGroups) : ""
            }

            // People (not bots): add to or remove from contacts.
            ItemDelegate {
                id: contactRow

                readonly property bool isContact: column.info.isContact === true

                Layout.fillWidth: true
                Layout.preferredHeight: 48
                visible: sectionView.info !== null && sectionView.info.kind === "user"
                onClicked: isContact ? sectionView.client.removeContact(column.info.userId)
                                     : sectionView.client.addUserContact(column.info.userId)

                background: Rectangle {
                    color: contactRow.hovered ? sectionView.theme.surfaceHover : "transparent"
                }
                contentItem: Item {
                    Icon {
                        id: contactIcon

                        anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
                        name: contactRow.isContact ? "trash" : "plus"
                        color: contactRow.isContact ? sectionView.theme.danger : sectionView.theme.accent
                    }
                    Text {
                        anchors { left: contactIcon.right; leftMargin: 16; verticalCenter: parent.verticalCenter }
                        color: contactRow.isContact ? sectionView.theme.danger : sectionView.theme.accent
                        font.pixelSize: 15
                        text: contactRow.isContact ? qsTr("Remove from contacts") : qsTr("Add to contacts")
                    }
                }
            }

            // Groups: who is in it.
            Text {
                Layout.fillWidth: true
                Layout.leftMargin: 20
                Layout.topMargin: 14
                Layout.bottomMargin: 4
                visible: column.info.members.length > 0
                color: sectionView.theme.accent
                font.pixelSize: 13
                font.weight: Font.DemiBold
                text: qsTr("Members")
            }
            Repeater {
                model: column.info.members

                ItemDelegate {
                    id: memberRow

                    required property var modelData

                    Layout.fillWidth: true
                    implicitHeight: 56
                    onClicked: sectionView.show(0, modelData.userId)

                    background: Rectangle {
                        color: memberRow.hovered ? sectionView.theme.surfaceHover : "transparent"
                    }
                    contentItem: Item {
                        LiveAvatar {
                            id: memberAvatar

                            anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
                            width: 40
                            height: 40
                            client: sectionView.client
                            title: memberRow.modelData.name
                            colorKey: memberRow.modelData.userId
                            avatar: memberRow.modelData.avatar
                        }
                        Column {
                            anchors { left: memberAvatar.right; leftMargin: 12; right: roleText.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                            spacing: 2

                            Text {
                                width: parent.width
                                elide: Text.ElideRight
                                color: sectionView.theme.fg
                                font.pixelSize: 15
                                text: memberRow.modelData.name
                            }
                            Text {
                                width: parent.width
                                elide: Text.ElideRight
                                color: memberRow.modelData.presence === "online" ? sectionView.theme.accent : sectionView.theme.muted
                                font.pixelSize: 12
                                text: sectionView.presenceText(memberRow.modelData)
                            }
                        }
                        Text {
                            id: roleText

                            anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
                            color: sectionView.theme.muted
                            font.pixelSize: 12
                            text: memberRow.modelData.title !== "" ? memberRow.modelData.title
                                : memberRow.modelData.role === "owner" ? qsTr("owner")
                                : memberRow.modelData.role === "admin" ? qsTr("admin") : ""
                        }
                    }
                }
            }
        }
    }
}
