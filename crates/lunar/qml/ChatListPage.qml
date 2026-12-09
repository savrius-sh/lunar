import QtQuick
import QtQuick.Controls

// Main chat list. ListView only creates delegates for visible rows, so long lists
// stay cheap; reaching the end asks TDLib for the next page. Typing in the search
// field swaps the list for results: the account's chats, public chats and
// channels found on Telegram, and messages.
Item {
    id: page

    required property var client
    required property var theme

    // Highlighted row: the chat open next to the list.
    property real selectedChatId: 0

    // messageId: a message to show (picked in search), 0 for the usual place.
    signal chatOpened(real chatId, string title, string avatarPath, string avatarMini, real messageId, int topicId)
    signal menuRequested()

    readonly property bool searching: searchField.text.trim() !== ""
    readonly property var results: client.searchResults !== "" ? JSON.parse(client.searchResults) : null
    // Results as one list: section headings, chats, messages.
    readonly property var resultRows: {
        if (!results)
            return [];
        const rows = [];
        const add = (heading, items, type) => {
            if (items.length === 0)
                return;
            rows.push({ type: "heading", text: heading });
            for (const item of items)
                rows.push(Object.assign({ type: type }, item));
        };
        add(qsTr("Chats"), results.chats, "chat");
        add(qsTr("Global search"), results.global, "chat");
        add(qsTr("Messages"), results.messages, "message");
        return rows;
    }

    function clearSearch() {
        searchField.clear();
        page.client.search("");
    }
    function chatSubtitle(chat) {
        const name = chat.username !== "" ? "@" + chat.username : "";
        switch (chat.kind) {
        case "channel": return [name, qsTr("%n subscriber(s)", "", chat.memberCount)].filter(t => t !== "").join(", ");
        case "group": return [name, qsTr("%n member(s)", "", chat.memberCount)].filter(t => t !== "").join(", ");
        case "bot": return name !== "" ? name : qsTr("bot");
        default: return name;
        }
    }
    // The message text with the query in bold, as rich text.
    function highlight(text, query) {
        const escape = t => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
        const at = query !== "" ? text.toLowerCase().indexOf(query.toLowerCase()) : -1;
        if (at < 0)
            return escape(text);
        // Start a little before the match so it stays on the one visible line.
        const from = Math.max(0, at - 20);
        return (from > 0 ? "…" : "") + escape(text.slice(from, at)) + "<b>" + escape(text.slice(at, at + query.length)) + "</b>"
            + escape(text.slice(at + query.length));
    }

    function escapeHtml(text) {
        return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    }

    // Today: 14:05. This week: Mon. Older: 03.11.
    function formatDate(unix) {
        if (!unix)
            return "";
        const d = new Date(unix * 1000);
        const now = new Date();
        if (d.toDateString() === now.toDateString())
            return d.toLocaleTimeString(Qt.locale(), "HH:mm");
        if (now - d < 6 * 24 * 3600 * 1000)
            return d.toLocaleDateString(Qt.locale(), "ddd");
        return d.toLocaleDateString(Qt.locale(), "dd.MM");
    }


    Rectangle {
        id: header

        anchors { left: parent.left; right: parent.right; top: parent.top }
        height: 56
        color: page.theme.bg

        ToolButton {
            id: menuButton

            anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
            width: 40
            height: 40
            onClicked: page.menuRequested()
            Accessible.name: qsTr("Menu")

            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    name: "menu"
                    color: page.theme.fg
                }
            }
            background: Rectangle {
                radius: 20
                color: menuButton.hovered ? page.theme.surfaceHover : "transparent"
            }
        }
        Text {
            anchors { left: menuButton.right; leftMargin: 10; verticalCenter: parent.verticalCenter }
            color: page.theme.fg
            font.pixelSize: 20
            font.weight: Font.DemiBold
            text: qsTr("Chats")
        }
        Text {
            anchors { right: parent.right; rightMargin: 20; verticalCenter: parent.verticalCenter }
            color: page.theme.danger
            font.pixelSize: 12
            elide: Text.ElideRight
            width: Math.min(implicitWidth, parent.width / 2)
            text: page.theme.errorMessage(page.client.errorText)
        }
    }

    TextField {
        id: searchField

        anchors { left: parent.left; right: parent.right; top: header.bottom; leftMargin: 12; rightMargin: 12 }
        placeholderText: qsTr("Search")
        placeholderTextColor: page.theme.muted
        color: page.theme.fg
        selectionColor: page.theme.accent
        selectedTextColor: page.theme.accentText
        font.pixelSize: 14
        leftPadding: 36
        rightPadding: 32
        // Asks once typing pauses, not on every key.
        onTextChanged: searchTimer.restart()
        Keys.onEscapePressed: page.clearSearch()

        background: Rectangle {
            implicitHeight: 36
            radius: 18
            color: page.theme.surface
            border.width: 1
            border.color: searchField.activeFocus ? page.theme.accent : "transparent"
        }
        Icon {
            anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
            width: 16
            height: 16
            name: "search"
            color: page.theme.muted
        }
        ToolButton {
            id: clearButton

            anchors { right: parent.right; rightMargin: 4; verticalCenter: parent.verticalCenter }
            visible: searchField.text !== ""
            width: 28
            height: 28
            Accessible.name: qsTr("Clear search")
            onClicked: page.clearSearch()
            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    width: 14
                    height: 14
                    name: "close"
                    color: page.theme.muted
                    strokeWidth: 2
                }
            }
            background: Rectangle {
                radius: 14
                color: clearButton.hovered ? page.theme.surfaceHover : "transparent"
            }
        }
        Timer {
            id: searchTimer

            interval: 350
            onTriggered: page.client.search(searchField.text)
        }
    }

    // Search results, instead of the chat list while there is a query.
    ListView {
        id: resultList

        anchors { left: parent.left; right: parent.right; top: searchField.bottom; topMargin: 8; bottom: parent.bottom }
        visible: page.searching
        clip: true
        model: page.resultRows
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}

        delegate: ItemDelegate {
            id: result

            required property var modelData
            readonly property bool isHeading: modelData.type === "heading"
            readonly property bool isMessage: modelData.type === "message"

            width: ListView.view.width
            height: isHeading ? 32 : 64
            enabled: !isHeading
            onClicked: {
                page.chatOpened(modelData.chatId, modelData.title, modelData.avatar.path || "", modelData.avatar.mini || "",
                                result.isMessage ? modelData.messageId : 0, result.isMessage ? modelData.topicId || 0 : 0);
                page.clearSearch();
            }

            background: Rectangle {
                color: result.isHeading ? page.theme.bg : result.hovered ? page.theme.surfaceHover : "transparent"
            }
            contentItem: Item {
                Text {
                    anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
                    visible: result.isHeading
                    color: page.theme.accent
                    font.pixelSize: 13
                    font.weight: Font.DemiBold
                    text: result.isHeading ? result.modelData.text : ""
                }
                LiveAvatar {
                    id: resultAvatar

                    anchors { left: parent.left; leftMargin: 6; verticalCenter: parent.verticalCenter }
                    visible: !result.isHeading
                    width: 44
                    height: 44
                    client: page.client
                    title: result.modelData.title || ""
                    colorKey: result.modelData.chatId || 0
                    avatar: result.modelData.avatar || ({})
                    iconName: result.modelData.kind === "saved" ? "saved" : ""
                }
                Text {
                    id: resultTitle

                    anchors { left: resultAvatar.right; leftMargin: 12; right: resultDate.left; rightMargin: 8; top: resultAvatar.top; topMargin: 2 }
                    visible: !result.isHeading
                    elide: Text.ElideRight
                    color: page.theme.fg
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                    text: result.modelData.kind === "saved" ? qsTr("Saved Messages") : (result.modelData.title || "")
                }
                Text {
                    id: resultDate

                    anchors { right: parent.right; rightMargin: 6; baseline: resultTitle.baseline }
                    visible: result.isMessage
                    color: page.theme.muted
                    font.pixelSize: 12
                    text: result.isMessage ? page.formatDate(result.modelData.date) : ""
                }
                Text {
                    anchors { left: resultTitle.left; right: parent.right; rightMargin: 6; bottom: resultAvatar.bottom; bottomMargin: 2 }
                    visible: !result.isHeading
                    elide: Text.ElideRight
                    maximumLineCount: 1
                    color: page.theme.muted
                    font.pixelSize: 13
                    textFormat: result.isMessage ? Text.StyledText : Text.PlainText
                    text: result.isMessage ? page.highlight(page.theme.messageText(result.modelData.kind, result.modelData.text), page.results ? page.results.query : "")
                        : result.isHeading ? "" : page.chatSubtitle(result.modelData)
                }
            }
        }

        BusyIndicator {
            anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 24 }
            visible: page.searching && (page.results === null || page.results.query !== searchField.text.trim())
            running: visible
        }
        Text {
            anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 32 }
            visible: page.results !== null && page.results.query === searchField.text.trim() && resultList.count === 0
            color: page.theme.muted
            text: qsTr("Nothing found")
        }
    }

    // Chat folders: all chats, the user's folders, the archive. Hidden while
    // searching.
    ListView {
        id: folderTabs

        readonly property var folders: page.client.folders !== "" ? JSON.parse(page.client.folders) : []

        anchors { left: parent.left; right: parent.right; top: searchField.bottom; topMargin: 8; leftMargin: 8; rightMargin: 8 }
        height: page.searching ? 0 : 34
        visible: !page.searching
        orientation: ListView.Horizontal
        spacing: 4
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        model: [{ id: 0, name: qsTr("All chats"), unread: 0 }].concat(folders)
            .concat([{ id: -1, name: qsTr("Archive"), unread: 0 }])

        delegate: AbstractButton {
            id: tab

            required property var modelData
            readonly property bool current: page.client.chatList === modelData.id

            height: 34
            width: tabRow.implicitWidth + 24
            hoverEnabled: true
            onClicked: {
                page.client.selectChatList(modelData.id);
                list.positionViewAtBeginning();
            }

            contentItem: Item {
                Row {
                    id: tabRow

                    anchors.centerIn: parent
                    spacing: 6

                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        color: tab.current ? page.theme.accent : page.theme.muted
                        font.pixelSize: 14
                        font.weight: tab.current ? Font.DemiBold : Font.Normal
                        text: tab.modelData.name
                    }
                    Rectangle {
                        anchors.verticalCenter: parent.verticalCenter
                        visible: tab.modelData.unread > 0
                        height: 18
                        width: Math.max(18, unreadText.implicitWidth + 10)
                        radius: 9
                        color: tab.current ? page.theme.accent : page.theme.surfaceHover

                        Text {
                            id: unreadText

                            anchors.centerIn: parent
                            color: tab.current ? page.theme.accentText : page.theme.fg
                            font.pixelSize: 11
                            font.weight: Font.Bold
                            text: tab.modelData.unread
                        }
                    }
                }
            }
            background: Rectangle {
                radius: 17
                color: tab.current ? page.theme.surface : tab.hovered ? page.theme.surfaceHover : "transparent"
            }
        }
    }

    ListView {
        id: list

        anchors { left: parent.left; right: parent.right; top: folderTabs.bottom; topMargin: 4; bottom: parent.bottom }
        visible: !page.searching
        clip: true
        model: page.client
        reuseItems: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}

        onAtYEndChanged: if (atYEnd && count > 0) page.client.loadMore()

        delegate: ItemDelegate {
            id: row

            required property real chatId
            required property string title
            required property string lastMessage
            required property string lastKind
            required property real date
            required property int unreadCount
            required property bool isPinned
            required property string avatarPath
            required property string avatarMini
            required property int avatarId
            // 0 the last message is not ours, 1 sent, 2 read, 3 sending, 4 failed.
            required property int lastStatus
            required property bool isMuted
            required property string draft
            required property bool isSecret

            // Pictures normally arrive on their own; a row that comes into view
            // without one asks again (a failed or never-started download).
            Component.onCompleted: if (avatarPath === "" && avatarId !== 0) page.client.downloadAvatar(avatarId)

            width: ListView.view.width
            height: 72
            onClicked: page.chatOpened(row.chatId, row.title, row.avatarPath, row.avatarMini, 0, 0)

            TapHandler {
                acceptedButtons: Qt.RightButton
                onTapped: chatMenu.openFor(row.chatId, row.isMuted)
            }

            background: Rectangle {
                color: row.chatId === page.selectedChatId ? page.theme.surface
                     : row.hovered ? page.theme.surfaceHover : "transparent"
            }

            contentItem: Item {
                Avatar {
                    id: avatar

                    anchors { left: parent.left; leftMargin: 6; verticalCenter: parent.verticalCenter }
                    width: 48
                    height: 48
                    title: row.title
                    colorKey: row.chatId
                    path: row.avatarPath
                    mini: row.avatarMini
                }

                // Secret chats: a lock before the name, as in Telegram.
                Icon {
                    id: secretIcon

                    anchors { left: avatar.right; leftMargin: 12; verticalCenter: titleText.verticalCenter }
                    visible: row.isSecret
                    width: visible ? 14 : 0
                    height: 14
                    name: "lock"
                    color: page.theme.accent
                }
                Text {
                    id: titleText

                    anchors { left: secretIcon.right; leftMargin: row.isSecret ? 4 : 0; right: statusIcon.visible ? statusIcon.left : dateText.left; rightMargin: row.isMuted ? 26 : 8; top: avatar.top; topMargin: 3 }
                    color: page.theme.fg
                    elide: Text.ElideRight
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                    text: row.title
                }
                Icon {
                    anchors { left: titleText.left; leftMargin: Math.min(titleText.implicitWidth, titleText.width) + 4; verticalCenter: titleText.verticalCenter }
                    visible: row.isMuted
                    width: 15
                    height: 15
                    name: "muted"
                    color: page.theme.muted
                }
                // Our last message: checkmarks like in the chat, a clock, or a warning.
                Icon {
                    id: statusIcon

                    anchors { right: dateText.left; rightMargin: 4; verticalCenter: dateText.verticalCenter }
                    visible: row.lastStatus !== 0
                    width: 16
                    height: 16
                    strokeWidth: row.lastStatus >= 3 ? 2 : 1.8
                    name: ["", "check", "checks", "clock", "warning"][row.lastStatus] || ""
                    color: row.lastStatus === 2 ? page.theme.accent
                         : row.lastStatus === 4 ? page.theme.danger : page.theme.muted
                }
                Text {
                    id: dateText

                    anchors { right: parent.right; rightMargin: 6; baseline: titleText.baseline }
                    color: page.theme.muted
                    font.pixelSize: 12
                    text: page.formatDate(row.date)
                }
                Text {
                    anchors { left: titleText.left; right: badge.visible ? badge.left : pinIcon.visible ? pinIcon.left : parent.right; rightMargin: 8; bottom: avatar.bottom; bottomMargin: 3 }
                    color: page.theme.muted
                    elide: Text.ElideRight
                    font.pixelSize: 14
                    maximumLineCount: 1
                    // A draft shows instead of the last message, in red, as in Telegram.
                    textFormat: row.draft !== "" ? Text.StyledText : Text.PlainText
                    text: row.draft !== ""
                          ? "<font color=\"" + page.theme.danger + "\">" + qsTr("Draft:") + "</font> " + page.escapeHtml(row.draft)
                          : page.theme.messageText(row.lastKind, row.lastMessage)
                }
                // Pinned chats without unread messages show a pin where the badge goes.
                Icon {
                    id: pinIcon

                    anchors { right: parent.right; rightMargin: 6; bottom: avatar.bottom }
                    visible: row.isPinned && !badge.visible
                    width: 18
                    height: 18
                    name: "pin"
                    color: page.theme.muted
                }
                Rectangle {
                    id: badge

                    anchors { right: parent.right; rightMargin: 6; bottom: avatar.bottom }
                    visible: row.unreadCount > 0
                    height: 20
                    width: Math.max(20, badgeText.implicitWidth + 12)
                    radius: 10
                    color: row.isMuted ? page.theme.surfaceHover : page.theme.accent

                    Text {
                        id: badgeText

                        anchors.centerIn: parent
                        color: row.isMuted ? page.theme.fg : page.theme.accentText
                        font.pixelSize: 11
                        font.weight: Font.Bold
                        text: row.unreadCount > 999 ? "999+" : row.unreadCount
                    }
                }
            }
        }

        // While TDLib sends the first page.
        Text {
            anchors.centerIn: parent
            visible: list.count === 0
            color: page.theme.muted
            // The first page of all chats takes a moment; a folder is quick.
            text: page.client.chatList === 0 ? qsTr("Loading chats…") : qsTr("No chats here")
        }
    }

    // Right click on a chat.
    Menu {
        id: chatMenu

        property real chatId: 0
        property bool muted: false

        function openFor(id, isMuted) {
            chatId = id;
            muted = isMuted;
            popup();
        }

        palette.window: page.theme.surface
        palette.windowText: page.theme.fg
        palette.text: page.theme.fg
        palette.buttonText: page.theme.fg
        palette.highlight: page.theme.surfaceHover
        palette.highlightedText: page.theme.fg
        palette.light: page.theme.surfaceHover
        palette.mid: page.theme.surfaceHover
        background: Rectangle {
            implicitWidth: 200
            radius: 12
            color: page.theme.surface
            border.width: 1
            border.color: page.theme.surfaceHover
        }

        MenuItem {
            text: chatMenu.muted ? qsTr("Unmute") : qsTr("Mute")
            onTriggered: page.client.setChatMuted(chatMenu.chatId, !chatMenu.muted)
        }
    }
}
