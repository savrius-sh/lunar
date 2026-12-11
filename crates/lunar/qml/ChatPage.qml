import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtMultimedia

import lunar

// One open chat: history (newest at the bottom) and a field to send text.
// The MessageModel lives as long as the page; popping the page closes the chat.
Item {
    id: page

    property var theme
    // TgClient: for the next unread channel at the end of a channel.
    property var client
    property real chatId: 0
    // A message to scroll to and flash (picked in search); 0 for none.
    property real focusMessageId: 0
    // The message flashing now.
    property real highlightId: 0
    // chatId and focusMessageId change together: open once both are set.
    // A forum topic to open with `focusMessageId` (from search); 0: the chat.
    property int focusTopicId: 0
    function reopen() {
        if (page.focusTopicId !== 0 && page.focusMessageId !== 0)
            messages.openTopicAt(page.chatId, page.focusTopicId, page.focusMessageId);
        else
            messages.openAt(page.chatId, page.focusMessageId);
    }
    onFocusMessageIdChanged: if (focusMessageId !== 0) Qt.callLater(page.reopen)
    property string title: ""
    property string avatarPath: ""
    property string avatarMini: ""
    property string avatarIcon: ""
    // Hidden when the chat list stays visible next to the chat.
    property bool showBack: true

    signal back()

    // A lone emoji like "❤" draws as a black glyph; the variation selector asks
    // for the colored one. Only for display: reactions go out as TDLib named them.
    function emojiText(emoji) {
        return emoji.length === 1 ? emoji + "\uFE0F" : emoji;
    }
    // A profile to show: the chat's, or a user's when userId is not 0.
    signal infoRequested(real chatId, real userId)
    // Another chat to open (the next channel).
    signal chatRequested(real chatId, string title, string avatarPath, string avatarMini)

    // What the user may do here (see MessageModel.access); empty until known.
    readonly property var access: messages.access !== "" ? JSON.parse(messages.access) : null
    readonly property bool isChannel: access !== null && access.kind === "channel"
    readonly property bool canWrite: access === null || access.canSend || access.canSendMedia
    // A group split into topics opens at its list of topics; picking one shows
    // only its messages (messages.topicId).
    readonly property bool isForum: access !== null && access.isForum === true
    readonly property bool showTopics: isForum && messages.topicId === 0
    readonly property var topics: messages.topics !== "" ? JSON.parse(messages.topics) : []
    property string topicName: ""
    onShowTopicsChanged: if (showTopics) messages.loadTopics()

    function openTopic(topic) {
        flushDraft();
        setInput("");
        topicName = topic.name;
        replyTo = null;
        editing = null;
        messages.openTopic(topic.id);
    }
    // Back: from a topic to the topics, from there out of the chat.
    function goBack() {
        if (messages.topicId !== 0) {
            flushDraft();
            setInput("");
            editing = null;
            messages.openTopic(0);
        } else {
            page.back();
        }
    }
    // At the end of a read channel: the next one with unread posts, or null.
    property var nextChannel: null
    // Wheel turned further down at the very end; opens the next channel when full.
    property real pull: 0
    readonly property real pullNeeded: 360

    function refreshNext() {
        const json = isChannel && client ? client.nextChannel(chatId) : "";
        nextChannel = json !== "" ? JSON.parse(json) : null;
    }
    function openNext() {
        refreshNext();
        pull = 0;
        if (nextChannel)
            chatRequested(nextChannel.chatId, nextChannel.title, nextChannel.avatar.path || "", nextChannel.avatar.mini || "");
    }
    onIsChannelChanged: refreshNext()

    // The chat list changed (unread counts, order): the next channel may differ.
    Connections {
        target: page.client
        enabled: page.isChannel
        function onDataChanged() { Qt.callLater(page.refreshNext); }
        function onRowsInserted() { Qt.callLater(page.refreshNext); }
        function onRowsRemoved() { Qt.callLater(page.refreshNext); }
    }
    Timer {
        // The pull lets go when the wheel stops.
        id: pullReset
        interval: 900
        onTriggered: page.pull = 0
    }
    // A link clicked in a message, already confirmed if its text hid the address.
    signal linkActivated(string link)

    // Rich text messages: links in the accent color, code in a monospace font.
    readonly property string richStyle: "<style>a { color: " + theme.accent + "; text-decoration: none; }"
        + " code, pre { font-family: monospace; }</style>"

    // The address a link really opens, for the tooltip and the dialog.
    function linkAddress(link) {
        if (link.startsWith("lunar:open?"))
            return link.slice("lunar:open?".length);
        if (link.startsWith("lunar:mention/"))
            return "@" + link.slice("lunar:mention/".length);
        if (link.startsWith("lunar:user/"))
            return "";
        return link;
    }
    function openLink(link) {
        if (link.startsWith("lunar:open?")) {
            linkConfirm.address = linkAddress(link);
            linkConfirm.open();
        } else {
            page.linkActivated(link);
        }
    }

    // "Today", "Yesterday", "9 December", or with the year when it is not this one.
    function formatDay(unix) {
        const d = new Date(unix * 1000);
        const now = new Date();
        if (d.toDateString() === now.toDateString())
            return qsTr("Today");
        const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
        if (d.toDateString() === yesterday.toDateString())
            return qsTr("Yesterday");
        return d.toLocaleDateString(Qt.locale(), d.getFullYear() === now.getFullYear() ? "d MMMM" : "d MMMM yyyy");
    }
    function formatTime(unix) {
        return new Date(unix * 1000).toLocaleTimeString(Qt.locale(), "HH:mm");
    }

    // The message being answered: {id, sender, kind, text}, or null.
    property var replyTo: null
    // Selected messages, by the id of their row: {ids: "1,2", sender, text}.
    property var selected: ({})
    readonly property int selectedCount: Object.keys(selected).length
    readonly property bool selecting: selectedCount > 0

    function toggleSelected(key, entry) {
        const next = Object.assign({}, selected);
        if (next[key] !== undefined)
            delete next[key];
        else
            next[key] = entry;
        selected = next;
    }
    function clearSelection() { selected = {}; }
    // Oldest first, as they are read.
    function selectedEntries() {
        return Object.keys(selected).sort((a, b) => Number(a) - Number(b)).map(k => selected[k]);
    }
    function selectedIds() { return selectedEntries().map(e => e.ids).join(","); }
    // Members for the "@word" before the cursor (groups only), and the chosen row.
    readonly property var memberHints: messages.members !== "" ? JSON.parse(messages.members) : []
    property int memberAt: 0
    property string mentionWord: ""
    onMemberHintsChanged: memberAt = 0

    // Looks for "@word" right before the cursor and asks for matching members.
    function updateMention() {
        const before = input.text.slice(0, input.cursorPosition);
        // Letters of any script (the JS engine has no \p{L}): all but ASCII
        // punctuation and spaces.
        const found = /(?:^|\s)(@[0-9A-Za-z_\u00C0-\uFFFF]*)$/.exec(before);
        const isGroup = page.access !== null && page.access.kind === "group";
        mentionWord = found !== null && isGroup && page.editing === null ? found[1] : "";
        messages.searchMembers(mentionWord);
    }

    // Puts the member in place of "@word": by username, or a link to them.
    function insertMember(member) {
        const end = input.cursorPosition;
        const start = end - mentionWord.length;
        const name = member.name.replace(/[\[\]]/g, "");
        const text = member.username !== "" ? "@" + member.username + " " : "[" + name + "](tg://user?id=" + member.id + ") ";
        input.remove(start, end);
        input.insert(start, text);
        input.cursorPosition = start + text.length;
        mentionWord = "";
        messages.searchMembers("");
    }
    // Our message being edited: {id, preview}, or null. Its text (as markdown)
    // goes into the field once `editTextReady` brings it.
    property var editing: null
    // What the field held before editing began: it comes back afterwards.
    property string textBeforeEdit: ""

    // Drafts: what is typed is kept as the chat's draft (TDLib syncs it to other
    // devices) a moment after typing stops, and right away when leaving the chat.
    // `quiet` marks changes made by Lunar itself, which are not typing.
    property bool quiet: false

    function setInput(text) {
        quiet = true;
        input.text = text;
        input.cursorPosition = input.length;
        quiet = false;
    }
    function flushDraft() {
        if (!draftTimer.running)
            return;
        draftTimer.stop();
        messages.saveDraft(input.text, replyTo !== null ? replyTo.id : 0);
    }
    Timer {
        id: draftTimer

        interval: 1200
        onTriggered: messages.saveDraft(input.text, page.replyTo !== null ? page.replyTo.id : 0)
    }
    Connections {
        target: messages
        // A bot's reply to a button: a link to open, or a note.
        function onBotAnswer(text, alert, url) {
            if (url !== "") {
                linkConfirm.address = url;
                linkConfirm.open();
            } else if (text !== "") {
                page.notice = text;
            }
        }
        function onDraftReady(text) {
            if (input.text === "" && page.editing === null)
                page.setInput(text);
        }
    }

    function startEdit(id) {
        if (id === 0)
            return;
        replyTo = null;
        editing = { id: id, preview: "" };
        messages.loadEditText(id);
    }
    function cancelEdit() {
        if (editing === null)
            return;
        editing = null;
        setInput(textBeforeEdit);
    }
    Connections {
        target: messages
        function onEditTextReady(messageId, text) {
            if (page.editing === null || page.editing.id !== messageId)
                return;
            page.flushDraft();
            page.textBeforeEdit = input.text;
            page.editing = { id: messageId, preview: text };
            page.setInput(text);
            input.forceActiveFocus();
        }
    }

    function submit() {
        if (editing !== null) {
            if (input.text.trim().length === 0)
                return;
            messages.editMessage(editing.id, input.text);
            editing = null;
            setInput(textBeforeEdit);
            return;
        }
        if (input.text.trim().length === 0 || (access !== null && !access.canSend))
            return;
        messages.send(input.text, replyTo !== null ? replyTo.id : 0);
        // Sending clears the draft in TDLib.
        draftTimer.stop();
        setInput("");
        replyTo = null;
        list.positionViewAtBeginning();
    }

    // Voice messages: recorded to an OGG / Opus file, sent when stopped.
    readonly property bool recording: recorder.recorderState === MediaRecorder.RecordingState
    readonly property bool canSendMedia: canWrite && (access === null || access.canSendMedia)
    // Without a microphone (only output monitors, say) there is nothing to record.
    readonly property bool hasMicrophone: mediaDevices.audioInputs.length > 0
    // Stopping either sends the recording or throws it away.
    property bool discardRecording: false

    // A short message above the field that goes away by itself.
    property string notice: ""

    function showNotice(text) {
        notice = text;
        noticeTimer.restart();
    }

    Timer {
        id: noticeTimer

        interval: 5000
        onTriggered: page.notice = ""
    }

    function startRecording() {
        if (!hasMicrophone) {
            showNotice(qsTr("No microphone found. Connect one to record voice messages."));
            return;
        }
        discardRecording = false;
        recorder.outputLocation = messages.voiceFileUrl();
        recorder.record();
    }
    function stopRecording(send) {
        discardRecording = !send;
        recorder.stop();
    }

    MediaDevices {
        id: mediaDevices
    }
    CaptureSession {
        // The current default: a microphone plugged in later is used too.
        audioInput: AudioInput {
            device: mediaDevices.defaultAudioInput
        }
        recorder: MediaRecorder {
            id: recorder

            mediaFormat.fileFormat: MediaFormat.Ogg
            mediaFormat.audioCodec: MediaFormat.AudioCodec.Opus
            quality: MediaRecorder.HighQuality
            onRecorderStateChanged: {
                if (recorderState !== MediaRecorder.StoppedState)
                    return;
                messages.sendVoice(actualLocation, page.discardRecording ? 0 : duration,
                                   page.replyTo !== null ? page.replyTo.id : 0);
                if (!page.discardRecording)
                    page.replyTo = null;
            }
            onErrorOccurred: (error, message) => {
                console.warn("Voice recording:", message);
                page.showNotice(qsTr("Could not record a voice message: %1").arg(message));
            }
        }
    }

    // Files from the clipboard or dropped on the chat wait here for a yes.
    function askToSend(paths) {
        if (paths !== "" && canSendMedia)
            attachConfirm.ask(paths);
    }

    // Puts markdown around the selection (or the cursor): Ctrl+B, Ctrl+I and so on.
    // TDLib turns it into formatting when the message is sent.
    function wrapSelection(mark) {
        const start = input.selectionStart;
        const end = input.selectionEnd;
        const selected = input.selectedText;
        input.remove(start, end);
        input.insert(start, mark + selected + mark);
        if (selected === "")
            input.cursorPosition = start + mark.length;
        else
            input.select(start + mark.length, start + mark.length + selected.length);
    }

    MessageModel {
        id: messages
        Component.onCompleted: Qt.callLater(page.reopen)
        // Opened at the first unread message: put it at the top of the view.
        onPositionAt: row => Qt.callLater(() => {
            list.positionViewAtIndex(row, ListView.End);
            readTimer.restart();
        })
        // Opened at a message from search: put it in the middle and flash it.
        onFocusAt: (row, messageId) => Qt.callLater(() => {
            list.positionViewAtIndex(row, ListView.Center);
            page.highlightId = messageId;
            highlightTimer.restart();
            readTimer.restart();
        })
    }
    Timer {
        id: highlightTimer

        interval: 1800
        onTriggered: page.highlightId = 0
    }

    // Marks read what the view has shown: the newest message at its bottom edge.
    // Only while Lunar is the active window, so nothing is read unseen.
    Timer {
        id: readTimer

        interval: 400
        onTriggered: {
            // Behind a forum's topics the messages are not seen.
            if (Qt.application.state !== Qt.ApplicationActive || !page.visible || page.showTopics || list.count === 0)
                return;
            const row = list.indexAt(list.width / 2, list.contentY + list.height - 12);
            const item = row >= 0 ? list.itemAtIndex(row) : null;
            if (item)
                messages.markRead(item.messageId);
            page.reportSeen();
        }
    }
    // What is on screen, so TDLib refreshes its reactions and counters (changes
    // from other devices); repeated while the chat stays open and in front.
    function reportSeen() {
        if (Qt.application.state !== Qt.ApplicationActive || !page.visible || page.showTopics || list.count === 0)
            return;
        const bottom = list.indexAt(list.width / 2, list.contentY + list.height - 12);
        const top = list.indexAt(list.width / 2, list.contentY + 12);
        messages.markSeen(bottom < 0 ? 0 : bottom, top < 0 ? list.count - 1 : top);
    }
    Timer {
        interval: 15000
        repeat: true
        running: page.visible && Qt.application.state === Qt.ApplicationActive
        onTriggered: page.reportSeen()
    }
    Connections {
        target: Qt.application
        function onStateChanged() { readTimer.restart(); }
    }

    // Another chat picked in the sidebar: same page, new history, empty draft.
    onChatIdChanged: {
        // The model still holds the chat being left: its draft goes there.
        flushDraft();
        pinnedAt = 0;
        clearSelection();
        searching = false;
        Qt.callLater(page.reopen);
        setInput("");
        replyTo = null;
        editing = null;
        input.forceActiveFocus();
    }

    // Time, then a clock while sending, a warning if it failed, or checkmarks.
    component MetaRow: Row {
        id: metaRow

        property real date
        property int sendState
        property bool outgoing
        property real messageId
        property bool edited
        // Deleted for good, shown from Lunar's copy.
        property bool deleted
        property color tint
        property color readTint: page.theme.accent

        spacing: 4

        Icon {
            anchors.verticalCenter: parent.verticalCenter
            visible: metaRow.deleted
            width: 12
            height: 12
            strokeWidth: 2
            name: "trash"
            color: page.theme.danger
        }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            visible: metaRow.deleted
            color: page.theme.danger
            font.pixelSize: 11
            text: qsTr("deleted")
        }

        Text {
            anchors.verticalCenter: parent.verticalCenter
            visible: metaRow.edited
            color: metaRow.tint
            font.pixelSize: 11
            text: qsTr("edited")
        }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            color: metaRow.tint
            font.pixelSize: 11
            text: page.formatTime(metaRow.date)
        }
        Icon {
            anchors.verticalCenter: parent.verticalCenter
            visible: metaRow.sendState !== 0
            width: 12
            height: 12
            strokeWidth: 2
            name: metaRow.sendState === 1 ? "clock" : "warning"
            color: metaRow.tint
        }
        // Our sent messages: one check, two once the other side read it.
        Icon {
            readonly property bool read: metaRow.messageId <= messages.readOutboxId

            anchors.verticalCenter: parent.verticalCenter
            visible: metaRow.outgoing && metaRow.sendState === 0
            width: 16
            height: 16
            strokeWidth: 1.8
            name: read ? "checks" : "check"
            color: read ? metaRow.readTint : metaRow.tint
            Accessible.name: read ? qsTr("Read") : qsTr("Sent")
        }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            visible: metaRow.sendState === 2
            color: metaRow.tint
            font.pixelSize: 11
            text: qsTr("not sent")
        }
    }

    Shortcut {
        enabled: !viewer.visible
        sequences: [StandardKey.Back, "Esc"]
        // Esc first drops a reply being written.
        onActivated: {
            if (page.editing !== null)
                page.cancelEdit();
            else if (page.replyTo !== null)
                page.replyTo = null;
            else
                page.goBack();
        }
    }

    Rectangle {
        id: header

        anchors { left: parent.left; right: parent.right; top: parent.top }
        height: 56
        color: page.theme.bg
        z: 1

        ToolButton {
            id: backButton

            anchors { left: parent.left; leftMargin: 6; verticalCenter: parent.verticalCenter }
            readonly property bool shown: page.showBack || messages.topicId !== 0
            visible: shown
            width: shown ? 44 : 0
            height: 44
            onClicked: page.goBack()

            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    name: "back"
                    color: page.theme.accent
                    strokeWidth: 2
                }
            }
            background: Rectangle {
                radius: 22
                color: backButton.hovered ? page.theme.surfaceHover : "transparent"
            }
        }

        Avatar {
            id: headerAvatar

            anchors { left: backButton.right; leftMargin: backButton.shown ? 4 : 14; verticalCenter: parent.verticalCenter }
            width: 38
            height: 38
            title: page.title
            colorKey: page.chatId
            path: page.avatarPath
            mini: page.avatarMini
            iconName: page.avatarIcon
        }

        // Search in the chat (and go to a date).
        ToolButton {
            id: searchButton

            anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
            visible: !page.showTopics
            width: 40
            height: 40
            z: 1
            Accessible.name: qsTr("Search in chat")
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Search in chat")
            onClicked: page.startSearch()

            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    name: "search"
                    color: page.theme.muted
                }
            }
            background: Rectangle {
                radius: 20
                color: searchButton.hovered ? page.theme.surfaceHover : "transparent"
            }
        }

        // The picture and name open the chat's profile.
        MouseArea {
            anchors { left: headerAvatar.left; right: searchButton.left; top: parent.top; bottom: parent.bottom }
            cursorShape: Qt.PointingHandCursor
            onClicked: page.infoRequested(page.chatId, 0)
        }
        Column {
            anchors { left: headerAvatar.right; leftMargin: 12; right: searchButton.left; rightMargin: 8; verticalCenter: parent.verticalCenter }

            Row {
                width: parent.width
                spacing: 5

                // Secret chats: a lock before the name.
                Icon {
                    id: headerLock

                    anchors.verticalCenter: parent.verticalCenter
                    visible: page.access !== null && page.access.isSecret === true
                    width: 15
                    height: 15
                    name: "lock"
                    color: page.theme.accent
                }
                Text {
                    width: parent.width - (headerLock.visible ? headerLock.width + parent.spacing : 0)
                    color: page.theme.fg
                    elide: Text.ElideRight
                    font.pixelSize: 16
                    font.weight: Font.DemiBold
                    text: messages.topicId !== 0 ? page.topicName : page.title
                }
            }
            Text {
                width: parent.width
                visible: text !== ""
                color: messages.errorText !== "" ? page.theme.danger
                     : !messages.loading && (page.typingText !== "" || (page.peer !== null && page.peer.presence === "online"))
                       && messages.topicId === 0 && !page.showTopics ? page.theme.accent : page.theme.muted
                elide: Text.ElideRight
                font.pixelSize: 12
                text: messages.errorText !== "" ? page.theme.errorMessage(messages.errorText)
                    : messages.loading ? qsTr("Loading…")
                    : page.typingText !== "" ? page.typingText
                    : messages.topicId !== 0 ? page.title
                    : page.showTopics ? qsTr("%n topic(s)", "", page.topics.length)
                    : page.peerText
            }
        }
    }

    // Search in the chat: the field over the header, arrows to step through what
    // was found (up: older), and a calendar to go to a day.
    property bool searching: false
    readonly property var foundIds: messages.found !== "" ? JSON.parse(messages.found) : []
    property int foundAt: -1
    onFoundIdsChanged: {
        foundAt = -1;
        if (foundIds.length > 0)
            showFound(0);
    }

    function startSearch() {
        searching = true;
        chatSearchField.text = "";
        chatSearchField.forceActiveFocus();
    }
    function stopSearch() {
        searching = false;
        messages.searchChat("");
        input.forceActiveFocus();
    }
    function showFound(at) {
        if (at < 0 || at >= foundIds.length)
            return;
        foundAt = at;
        messages.openAt(page.chatId, foundIds[at]);
    }

    Rectangle {
        id: searchBar

        anchors.fill: header
        visible: page.searching && !page.selecting
        z: 2
        color: page.theme.bg

        Timer {
            id: chatSearchTimer

            interval: 350
            onTriggered: messages.searchChat(chatSearchField.text)
        }

        TextField {
            id: chatSearchField

            anchors { left: parent.left; leftMargin: 12; right: searchCount.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
            height: 38
            placeholderText: qsTr("Search in chat")
            placeholderTextColor: page.theme.muted
            color: page.theme.fg
            selectionColor: page.theme.accent
            selectedTextColor: page.theme.accentText
            font.pixelSize: 15
            leftPadding: 14
            onTextChanged: chatSearchTimer.restart()
            Keys.onPressed: event => {
                if (event.key === Qt.Key_Escape) {
                    page.stopSearch();
                    event.accepted = true;
                } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                    // Enter: the next older match; Shift+Enter: the newer one.
                    page.showFound(page.foundAt + ((event.modifiers & Qt.ShiftModifier) ? -1 : 1));
                    event.accepted = true;
                }
            }

            background: Rectangle {
                radius: 19
                color: page.theme.surface
                border.width: 1
                border.color: chatSearchField.activeFocus ? page.theme.accent : "transparent"
            }
        }
        Text {
            id: searchCount

            anchors { right: searchButtons.left; rightMargin: 6; verticalCenter: parent.verticalCenter }
            color: page.theme.muted
            font.pixelSize: 13
            text: chatSearchField.text.trim() === "" ? ""
                  : page.foundIds.length === 0 ? qsTr("Nothing found")
                  : qsTr("%1 of %2").arg(page.foundAt + 1).arg(messages.foundTotal)
        }
        Row {
            id: searchButtons

            anchors { right: parent.right; rightMargin: 6; verticalCenter: parent.verticalCenter }

            Repeater {
                model: [
                    { key: "older", icon: "back", tip: qsTr("Older") },
                    { key: "newer", icon: "back", tip: qsTr("Newer") },
                    { key: "date", icon: "clock", tip: qsTr("Go to date") },
                    { key: "close", icon: "close", tip: qsTr("Close") }
                ]

                ToolButton {
                    id: searchAction

                    required property var modelData

                    width: 38
                    height: 38
                    enabled: modelData.key === "older" ? page.foundAt < page.foundIds.length - 1
                             : modelData.key === "newer" ? page.foundAt > 0 : true
                    Accessible.name: modelData.tip
                    ToolTip.visible: hovered
                    ToolTip.text: modelData.tip
                    onClicked: {
                        switch (modelData.key) {
                        case "older": page.showFound(page.foundAt + 1); break;
                        case "newer": page.showFound(page.foundAt - 1); break;
                        case "date": datePicker.open(); break;
                        default: page.stopSearch();
                        }
                    }

                    contentItem: Item {
                        Icon {
                            anchors.centerIn: parent
                            // "back" turned to point up or down.
                            rotation: searchAction.modelData.key === "older" ? 90 : searchAction.modelData.key === "newer" ? -90 : 0
                            name: searchAction.modelData.icon
                            color: searchAction.enabled ? page.theme.fg : page.theme.surfaceHover
                        }
                    }
                    background: Rectangle {
                        radius: 19
                        color: searchAction.hovered ? page.theme.surfaceHover : "transparent"
                    }
                }
            }
        }
    }

    // A month to pick a day from; the chat opens at that day's first message.
    Popup {
        id: datePicker

        property date month: new Date()

        parent: Overlay.overlay
        anchors.centerIn: parent
        width: 320
        modal: true
        padding: 14
        onAboutToShow: month = new Date()

        background: Rectangle {
            radius: 14
            color: page.theme.surface
        }

        Column {
            width: parent.width
            spacing: 8

            Item {
                width: parent.width
                height: 32

                ToolButton {
                    id: prevMonth

                    anchors { left: parent.left; verticalCenter: parent.verticalCenter }
                    width: 32
                    height: 32
                    onClicked: datePicker.month = new Date(datePicker.month.getFullYear(), datePicker.month.getMonth() - 1, 1)
                    contentItem: Item { Icon { anchors.centerIn: parent; name: "back"; color: page.theme.fg } }
                    background: Rectangle { radius: 16; color: prevMonth.hovered ? page.theme.surfaceHover : "transparent" }
                }
                Text {
                    anchors.centerIn: parent
                    color: page.theme.fg
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                    // The month's own name ("грудень", not "грудня").
                    text: {
                        const name = Qt.locale(Qt.uiLanguage).standaloneMonthName(datePicker.month.getMonth(), Locale.LongFormat);
                        return name.charAt(0).toUpperCase() + name.slice(1) + " " + datePicker.month.getFullYear();
                    }
                }
                ToolButton {
                    id: nextMonth

                    anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                    width: 32
                    height: 32
                    // Nothing to see after this month.
                    enabled: datePicker.month.getFullYear() * 12 + datePicker.month.getMonth()
                             < new Date().getFullYear() * 12 + new Date().getMonth()
                    onClicked: datePicker.month = new Date(datePicker.month.getFullYear(), datePicker.month.getMonth() + 1, 1)
                    contentItem: Item { Icon { anchors.centerIn: parent; name: "back"; rotation: 180; color: nextMonth.enabled ? page.theme.fg : page.theme.surfaceHover } }
                    background: Rectangle { radius: 16; color: nextMonth.hovered ? page.theme.surfaceHover : "transparent" }
                }
            }
            DayOfWeekRow {
                width: parent.width
                locale: Qt.locale(Qt.uiLanguage)
                delegate: Text {
                    required property string shortName

                    horizontalAlignment: Text.AlignHCenter
                    color: page.theme.muted
                    font.pixelSize: 12
                    text: shortName
                }
            }
            MonthGrid {
                id: monthGrid

                width: parent.width
                month: datePicker.month.getMonth()
                year: datePicker.month.getFullYear()
                locale: Qt.locale(Qt.uiLanguage)
                onClicked: date => {
                    if (date > new Date())
                        return;
                    // The start of that day, local time.
                    const day = new Date(date.getFullYear(), date.getMonth(), date.getDate());
                    messages.jumpToDate(Math.floor(day.getTime() / 1000));
                    datePicker.close();
                }

                delegate: Text {
                    id: dayCell

                    required property var model

                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    height: 34
                    opacity: model.month === monthGrid.month ? 1 : 0.3
                    color: model.date > new Date() ? page.theme.surfaceHover : model.today ? page.theme.accent : page.theme.fg
                    font.pixelSize: 14
                    font.weight: model.today ? Font.Bold : Font.Normal
                    text: model.day
                }
            }
        }
    }

    // With messages selected: their count and what to do with them, over the header.
    Rectangle {
        id: selectionBar

        anchors.fill: header
        visible: page.selecting
        z: 3
        color: page.theme.bg

        Shortcut {
            sequence: "Escape"
            enabled: page.selecting
            onActivated: page.clearSelection()
        }

        ToolButton {
            id: cancelSelection

            anchors { left: parent.left; leftMargin: 6; verticalCenter: parent.verticalCenter }
            width: 44
            height: 44
            Accessible.name: qsTr("Cancel")
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Cancel")
            onClicked: page.clearSelection()

            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    name: "close"
                    color: page.theme.fg
                }
            }
            background: Rectangle {
                radius: 22
                color: cancelSelection.hovered ? page.theme.surfaceHover : "transparent"
            }
        }
        Text {
            anchors { left: cancelSelection.right; leftMargin: 8; verticalCenter: parent.verticalCenter }
            color: page.theme.fg
            font.pixelSize: 16
            font.weight: Font.DemiBold
            text: qsTr("%n selected", "", page.selectedCount)
        }
        Row {
            anchors { right: parent.right; rightMargin: 10; verticalCenter: parent.verticalCenter }
            spacing: 6

            Repeater {
                model: [
                    { key: "copy", label: qsTr("Copy") },
                    { key: "forward", label: qsTr("Forward") },
                    { key: "delete", label: qsTr("Delete") }
                ]

                Button {
                    id: selectionAction

                    required property var modelData

                    flat: true
                    text: modelData.label
                    contentItem: Text {
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        color: selectionAction.modelData.key === "delete" ? page.theme.danger : page.theme.accent
                        font.pixelSize: 14
                        font.weight: Font.DemiBold
                        text: selectionAction.text
                    }
                    onClicked: {
                        if (modelData.key === "copy") {
                            const entries = page.selectedEntries();
                            clipboard.copyText(entries.length === 1 ? entries[0].text
                                               : entries.map(e => e.sender + ":\n" + e.text).join("\n\n"));
                            page.clearSelection();
                        } else if (modelData.key === "forward") {
                            forwardPicker.openFor(page.selectedIds());
                        } else {
                            deleteConfirm.manyIds = page.selectedIds();
                            deleteConfirm.manyCount = page.selectedCount;
                            deleteConfirm.forAll = true;
                            deleteConfirm.open();
                        }
                    }
                    background: Rectangle {
                        radius: 10
                        color: selectionAction.hovered ? page.theme.surfaceHover : "transparent"
                    }
                }
            }
        }
    }

    // Pinned messages, newest first; the bar shows one, and a click goes to it
    // and moves on to the next older one, as in Telegram.
    readonly property var pinnedList: messages.pinned !== "" ? JSON.parse(messages.pinned) : []
    property int pinnedAt: 0
    readonly property var pinnedShown: pinnedList.length > 0 ? pinnedList[Math.min(pinnedAt, pinnedList.length - 1)] : null
    onPinnedListChanged: if (pinnedAt >= pinnedList.length) pinnedAt = 0

    Rectangle {
        id: pinBar

        anchors { left: parent.left; right: parent.right; top: header.bottom }
        height: page.pinnedShown !== null && !page.showTopics ? 48 : 0
        visible: height > 0
        color: page.theme.bg
        z: 1

        Rectangle {
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
            height: 1
            color: page.theme.surface
        }
        // One segment per pinned message (up to 4), the shown one lit.
        Column {
            id: pinMarks

            anchors { left: parent.left; leftMargin: 16; verticalCenter: parent.verticalCenter }
            spacing: 2

            Repeater {
                model: Math.min(page.pinnedList.length, 4)

                Rectangle {
                    required property int index

                    width: 3
                    height: (32 - 2 * (Math.min(page.pinnedList.length, 4) - 1)) / Math.min(page.pinnedList.length, 4)
                    radius: 1.5
                    color: page.theme.accent
                    opacity: index === Math.min(page.pinnedAt, 3) ? 1 : 0.35
                }
            }
        }
        Column {
            anchors { left: pinMarks.right; leftMargin: 10; right: pinIconBar.left; rightMargin: 8; verticalCenter: parent.verticalCenter }

            Text {
                width: parent.width
                color: page.theme.accent
                elide: Text.ElideRight
                font.pixelSize: 13
                font.weight: Font.DemiBold
                text: page.pinnedList.length > 1
                      ? qsTr("Pinned message #%1").arg(page.pinnedList.length - Math.min(page.pinnedAt, page.pinnedList.length - 1))
                      : qsTr("Pinned message")
            }
            Text {
                width: parent.width
                color: page.theme.fg
                elide: Text.ElideRight
                maximumLineCount: 1
                textFormat: Text.PlainText
                font.pixelSize: 13
                text: page.pinnedShown !== null ? page.theme.messageText(page.pinnedShown.kind, page.pinnedShown.text).replace(/\n/g, " ") : ""
            }
        }
        Icon {
            id: pinIconBar

            anchors { right: parent.right; rightMargin: 18; verticalCenter: parent.verticalCenter }
            width: 18
            height: 18
            name: "pin"
            color: page.theme.muted
        }
        MouseArea {
            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor
            onClicked: {
                const shown = page.pinnedShown;
                messages.openAt(page.chatId, shown.id);
                page.pinnedAt = (page.pinnedAt + 1) % page.pinnedList.length;
            }
        }
    }

    // "online", "last seen today at 14:05"… for a person; members for groups.
    readonly property var peer: messages.peer !== "" ? JSON.parse(messages.peer) : null
    readonly property string peerText: {
        if (peer === null)
            return "";
        switch (peer.kind) {
        case "bot":
            return qsTr("bot");
        case "group":
            return qsTr("%n member(s)", "", peer.members);
        case "channel":
            return qsTr("%n subscriber(s)", "", peer.subscribers);
        case "user":
            break;
        default:
            return "";
        }
        switch (peer.presence) {
        case "online":
            return qsTr("online");
        case "offline": {
            const seen = new Date(peer.lastSeen * 1000);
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
    // "typing…", "Olena is typing…", "Olena and Taras are typing…".
    readonly property var typingList: messages.typing !== "" ? JSON.parse(messages.typing) : []
    readonly property string typingText: {
        const list = typingList;
        if (list.length === 0)
            return "";
        if (list.length > 1) {
            if (list.length === 2)
                return qsTr("%1 and %2 are typing…").arg(list[0].name).arg(list[1].name);
            return qsTr("%n people are typing…", "", list.length);
        }
        const one = list[0];
        const words = {
            typing: qsTr("typing…"),
            voice: qsTr("recording a voice message…"),
            video: qsTr("recording a video…"),
            videonote: qsTr("recording a video message…"),
            photo: qsTr("sending a photo…"),
            file: qsTr("sending a file…"),
            sticker: qsTr("choosing a sticker…"),
        };
        const word = words[one.action] || words.typing;
        // In a private chat it can only be them.
        return peer !== null && peer.kind === "user" || one.name === "" ? word : one.name + " " + word;
    }
    Timer {
        interval: 2000
        repeat: true
        running: page.typingList.length > 0
        onTriggered: messages.pruneTyping()
    }

    // A forum's topics, over the messages and the field.
    Rectangle {
        anchors { left: parent.left; right: parent.right; top: header.bottom; bottom: parent.bottom }
        visible: page.showTopics
        color: page.theme.bg
        z: 3

        Text {
            anchors.centerIn: parent
            visible: topicList.count === 0
            color: page.theme.muted
            font.pixelSize: 14
            text: messages.topics === "" ? qsTr("Loading…") : qsTr("No topics")
        }

        ListView {
            id: topicList

            anchors.fill: parent
            clip: true
            model: page.topics
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}

            delegate: ItemDelegate {
                id: topicRow

                required property var modelData

                width: ListView.view.width
                height: 64
                padding: 0
                leftPadding: 8
                rightPadding: 8
                onClicked: page.openTopic(modelData)

                background: Rectangle {
                    color: topicRow.hovered ? page.theme.surface : "transparent"
                }
                contentItem: Item {
                    // The topic's icon: its color, "#" for General.
                    Rectangle {
                        id: topicIcon

                        anchors { left: parent.left; leftMargin: 6; verticalCenter: parent.verticalCenter }
                        width: 40
                        height: 40
                        radius: 20
                        color: topicRow.modelData.isGeneral ? page.theme.surface : topicRow.modelData.color

                        Text {
                            anchors.centerIn: parent
                            color: topicRow.modelData.isGeneral ? page.theme.muted : "white"
                            font.pixelSize: 17
                            font.weight: Font.DemiBold
                            text: topicRow.modelData.isGeneral ? "#" : topicRow.modelData.name.charAt(0).toUpperCase()
                        }
                    }
                    Text {
                        id: topicDate

                        anchors { right: parent.right; rightMargin: 6; top: parent.top; topMargin: 8 }
                        color: page.theme.muted
                        font.pixelSize: 12
                        // Today: the time; earlier: the date.
                        text: {
                            const unix = topicRow.modelData.date;
                            if (unix <= 0)
                                return "";
                            const d = new Date(unix * 1000);
                            return d.toDateString() === new Date().toDateString() ? page.formatTime(unix)
                                : d.toLocaleDateString(Qt.locale(), "dd.MM");
                        }
                    }
                    Row {
                        anchors { left: topicIcon.right; leftMargin: 12; right: topicDate.left; rightMargin: 8; top: parent.top; topMargin: 8 }
                        spacing: 6

                        Text {
                            width: Math.min(implicitWidth, parent.width - (closedIcon.visible ? 22 : 0) - (pinIcon.visible ? 22 : 0))
                            color: page.theme.fg
                            elide: Text.ElideRight
                            font.pixelSize: 15
                            font.weight: Font.DemiBold
                            text: topicRow.modelData.name
                        }
                        Icon {
                            id: closedIcon

                            visible: topicRow.modelData.isClosed
                            name: "lock"
                            width: 16
                            height: 16
                            anchors.verticalCenter: parent.verticalCenter
                            color: page.theme.muted
                        }
                        Icon {
                            id: pinIcon

                            visible: topicRow.modelData.isPinned
                            name: "pin"
                            width: 16
                            height: 16
                            anchors.verticalCenter: parent.verticalCenter
                            color: page.theme.muted
                        }
                    }
                    Text {
                        anchors { left: topicIcon.right; leftMargin: 12; right: topicBadge.left; rightMargin: 8; bottom: parent.bottom; bottomMargin: 8 }
                        color: page.theme.muted
                        elide: Text.ElideRight
                        maximumLineCount: 1
                        font.pixelSize: 14
                        textFormat: Text.PlainText
                        text: (topicRow.modelData.lastSender !== "" ? topicRow.modelData.lastSender + ": " : "")
                              + topicRow.modelData.lastMessage
                    }
                    Rectangle {
                        id: topicBadge

                        anchors { right: parent.right; rightMargin: 6; bottom: parent.bottom; bottomMargin: 8 }
                        visible: topicRow.modelData.unread > 0
                        width: visible ? Math.max(22, badgeText.implicitWidth + 12) : 0
                        height: 22
                        radius: 11
                        color: page.theme.accent

                        Text {
                            id: badgeText

                            anchors.centerIn: parent
                            color: page.theme.accentText
                            font.pixelSize: 12
                            font.weight: Font.DemiBold
                            text: (topicRow.modelData.mentions > 0 ? "@ " : "") + topicRow.modelData.unread
                        }
                    }
                }
            }
        }
    }

    ListView {
        id: list

        anchors { left: parent.left; right: parent.right; top: pinBar.bottom; bottom: replyBar.top }
        clip: true
        model: messages
        // Row 0 is the newest message and sits at the bottom; new messages push up.
        verticalLayoutDirection: ListView.BottomToTop
        spacing: 4
        // No reuse: media delegates hold players and download state.
        reuseItems: false
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}

        onContentYChanged: readTimer.restart()
        onAtYEndChanged: if (atYEnd) page.refreshNext()

        // At the end of a channel with a next one, the wheel takes over: down
        // fills the pull towards the next channel, up scrolls as usual.
        WheelHandler {
            enabled: page.nextChannel !== null && messages.newerComplete && list.atYEnd
            target: null
            onWheel: event => {
                const dy = event.angleDelta.y;
                if (dy > 0) {
                    page.pull = 0;
                    list.contentY = Math.max(list.originY, list.contentY - dy / 2);
                    return;
                }
                page.pull += -dy;
                pullReset.restart();
                if (page.pull >= page.pullNeeded)
                    page.openNext();
            }
        }
        onCountChanged: readTimer.restart()

        // BottomToTop: the header sits under the newest message. At the end of a
        // channel it says so and offers the next channel with unread posts.
        header: Item {
            width: ListView.view.width
            height: endCard.visible ? endCard.height + 24 : 8

            Rectangle {
                id: endCard

                anchors { horizontalCenter: parent.horizontalCenter; bottom: parent.bottom; bottomMargin: 8 }
                visible: page.isChannel && messages.newerComplete && list.count > 0
                width: Math.min(parent.width - 32, 360)
                height: endColumn.implicitHeight + 24
                radius: 16
                color: page.theme.surface

                // Fills from the left while the wheel pulls towards the next channel.
                Rectangle {
                    anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
                    width: parent.width * Math.min(1, page.pull / page.pullNeeded)
                    radius: parent.radius
                    color: page.theme.surfaceHover
                    visible: page.pull > 0
                }
                Column {
                    id: endColumn

                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 16 }
                    spacing: 10

                    Text {
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        color: page.theme.muted
                        font.pixelSize: 13
                        text: qsTr("You have read all posts in this channel")
                    }
                    ItemDelegate {
                        id: nextButton

                        visible: page.nextChannel !== null
                        width: parent.width
                        height: 52
                        onClicked: page.openNext()

                        contentItem: Row {
                            spacing: 12

                            Avatar {
                                anchors.verticalCenter: parent.verticalCenter
                                width: 36
                                height: 36
                                title: page.nextChannel ? page.nextChannel.title : ""
                                colorKey: page.nextChannel ? page.nextChannel.chatId : 0
                                path: page.nextChannel ? page.nextChannel.avatar.path || "" : ""
                                mini: page.nextChannel ? page.nextChannel.avatar.mini || "" : ""
                            }
                            Column {
                                anchors.verticalCenter: parent.verticalCenter
                                width: nextButton.width - 36 - 12 - 32 - 24

                                Text {
                                    width: parent.width
                                    elide: Text.ElideRight
                                    color: page.theme.accent
                                    font.pixelSize: 12
                                    text: page.pull > 0 ? qsTr("Keep scrolling to open") : qsTr("Next channel")
                                }
                                Text {
                                    width: parent.width
                                    elide: Text.ElideRight
                                    color: page.theme.fg
                                    font.pixelSize: 15
                                    font.weight: Font.DemiBold
                                    text: page.nextChannel ? page.nextChannel.title : ""
                                }
                                Text {
                                    width: parent.width
                                    color: page.theme.muted
                                    font.pixelSize: 12
                                    text: page.nextChannel ? qsTr("%n unread post(s)", "", page.nextChannel.unread) : ""
                                }
                            }
                            Icon {
                                anchors.verticalCenter: parent.verticalCenter
                                width: 20
                                height: 20
                                rotation: -90
                                name: "down"
                                color: page.theme.accent
                                strokeWidth: 2
                            }
                        }
                        background: Rectangle {
                            radius: 12
                            color: nextButton.hovered ? page.theme.surfaceHover : "transparent"
                        }
                    }
                }
            }
        }
        footer: Item { height: 8 }

        delegate: Item {
            id: bubbleRow

            required property int index
            required property real messageId
            required property string kind
            required property string text
            required property real date
            required property bool isOutgoing
            required property real senderId
            required property string senderName
            required property int sendState
            required property int fileId
            required property string filePath
            required property real fileSize
            required property real fileDownloaded
            required property bool fileDownloading
            required property int thumbId
            required property string thumbPath
            required property string mini
            required property int mediaWidth
            required property int mediaHeight
            required property int duration
            required property string fileName
            required property bool animated
            required property int senderAvatarId
            required property string senderAvatarPath
            required property string senderAvatarMini
            required property real firstMessageId
            required property string album
            required property string html
            required property string reactions
            required property real captionId
            required property real prevDate
            required property string reply
            required property string forwardFrom
            required property string waveform
            required property bool lottie
            required property bool edited
            required property bool deleted
            required property string link
            required property string poll
            required property string buttons
            readonly property var pollInfo: poll !== "" ? JSON.parse(poll) : null
            readonly property var buttonRows: buttons !== "" ? JSON.parse(buttons) : []
            readonly property var linkInfo: link !== "" ? JSON.parse(link) : null
            readonly property var replyInfo: reply !== "" ? JSON.parse(reply) : null
            readonly property var reactionList: reactions !== "" ? JSON.parse(reactions) : []
            // Sent messages can take reactions; pending and failed ones cannot.
            readonly property bool canReact: sendState === 0 && messageId > 0

            readonly property bool hasMedia: fileId !== 0
            // Several messages sent as one album: a grid instead of one picture.
            readonly property var albumItems: album !== "" ? JSON.parse(album) : []
            readonly property bool isAlbum: albumItems.length > 1
            // Stickers float without a bubble, like in Telegram.
            readonly property bool bare: kind === "sticker" || kind === "videonote"

            // Groups show who wrote; private chats and channels don't need it.
            readonly property bool showSender: !isOutgoing && senderId !== page.chatId && senderName !== ""

            // The first unread message gets a bar above it.
            // The first message of a day gets the date above it.
            readonly property bool dayStart: prevDate === 0
                || new Date(prevDate * 1000).toDateString() !== new Date(date * 1000).toDateString()
            readonly property real dayHeight: dayStart ? 40 : 0
            readonly property bool unreadMark: messages.firstUnreadId !== 0
                && messages.firstUnreadId >= firstMessageId && messages.firstUnreadId <= messageId

            // Reaching the oldest rows asks for the page before them, the newest
            // rows (when opened at an unread message) the page after them.
            function nearTop() {
                if (index >= ListView.view.count - 5)
                    messages.loadOlder();
                if (index < 5)
                    messages.loadNewer();
            }
            Component.onCompleted: {
                nearTop();
                // Sender pictures load as their messages come into view.
                if (showSender && senderAvatarId !== 0 && senderAvatarPath === "")
                    messages.download(senderAvatarId);
            }

            width: ListView.view.width
            height: bubble.y + bubble.height

            // Selected: tinted, and clicks select or unselect instead.
            Rectangle {
                anchors { left: parent.left; right: parent.right; top: bubble.top; topMargin: -2; bottom: parent.bottom; bottomMargin: -2 }
                visible: page.selected[String(bubbleRow.captionId)] !== undefined
                color: page.theme.accent
                opacity: 0.14
            }
            MouseArea {
                anchors { left: parent.left; right: parent.right; top: bubble.top; bottom: parent.bottom }
                z: 10
                enabled: page.selecting
                cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                onClicked: page.toggleSelected(String(bubbleRow.captionId), bubbleRow.selectionEntry())
            }
            function selectionEntry() {
                return {
                    ids: isAlbum ? albumItems.map(item => item.id).join(",") : String(messageId),
                    sender: isOutgoing ? qsTr("You") : senderName !== "" ? senderName : page.title,
                    text: hasMedia ? text : page.theme.messageText(kind, text),
                    outgoing: isOutgoing
                };
            }

            // The message picked in search flashes once it is in view.
            Rectangle {
                anchors { fill: parent; topMargin: -2; bottomMargin: -2 }
                color: page.theme.accent
                opacity: page.highlightId !== 0 && page.highlightId >= bubbleRow.firstMessageId
                         && page.highlightId <= bubbleRow.messageId ? 0.18 : 0
                Behavior on opacity { NumberAnimation { duration: 400 } }
            }

            Rectangle {
                anchors { horizontalCenter: parent.horizontalCenter; top: parent.top; topMargin: 8 }
                visible: bubbleRow.dayStart
                width: dayText.implicitWidth + 20
                height: 24
                radius: 12
                color: page.theme.surface

                Text {
                    id: dayText

                    anchors.centerIn: parent
                    color: page.theme.muted
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                    text: bubbleRow.dayStart ? page.formatDay(bubbleRow.date) : ""
                }
            }

            Rectangle {
                y: bubbleRow.dayHeight
                visible: bubbleRow.unreadMark
                width: parent.width
                height: 28
                color: page.theme.surface

                Text {
                    anchors.centerIn: parent
                    color: page.theme.muted
                    font.pixelSize: 13
                    text: qsTr("Unread messages")
                }
            }

            // In groups: who wrote it, next to the bubble's bottom.
            Avatar {
                anchors { left: parent.left; leftMargin: 12; bottom: bubble.bottom }
                visible: bubbleRow.showSender
                width: 36
                height: 36
                title: bubbleRow.senderName
                colorKey: bubbleRow.senderId
                path: bubbleRow.senderAvatarPath
                mini: bubbleRow.senderAvatarMini

                // Who wrote it: a user's profile, or a chat's (posting as a channel).
                TapHandler {
                    onTapped: page.infoRequested(bubbleRow.senderId < 0 ? bubbleRow.senderId : 0,
                                                 bubbleRow.senderId > 0 ? bubbleRow.senderId : 0)
                }
                HoverHandler {
                    cursorShape: Qt.PointingHandCursor
                }
            }

            HoverHandler {
                id: rowHover
            }
            // Next to the bubble on hover: pick a reaction.
            ToolButton {
                id: reactButton

                anchors { verticalCenter: bubble.verticalCenter }
                x: bubbleRow.isOutgoing ? bubble.x - width - 4 : bubble.x + bubble.width + 4
                width: 32
                height: 32
                visible: bubbleRow.canReact && !bubbleRow.deleted && (rowHover.hovered || reactionPicker.messageId === bubbleRow.captionId && reactionPicker.opened)
                Accessible.name: qsTr("Add reaction")
                ToolTip.visible: hovered
                ToolTip.text: qsTr("Add reaction")
                onClicked: reactionPicker.openFor(bubbleRow.captionId, reactButton)

                contentItem: Item {
                    Icon {
                        anchors.centerIn: parent
                        width: 18
                        height: 18
                        name: "smile"
                        color: page.theme.muted
                    }
                }
                background: Rectangle {
                    radius: 16
                    color: reactButton.hovered ? page.theme.surfaceHover : page.theme.surface
                }
            }

            Rectangle {
                id: bubble

                // Right click: the message menu (copy, link, delete). Reactions
                // come from the button beside the bubble and the chips under it.
                TapHandler {
                    acceptedModifiers: Qt.ControlModifier
                    enabled: bubbleRow.canReact && !page.selecting
                    onTapped: page.toggleSelected(String(bubbleRow.captionId), bubbleRow.selectionEntry())
                }
                TapHandler {
                    acceptedButtons: Qt.RightButton
                    enabled: bubbleRow.canReact && !page.selecting
                    onTapped: messageMenu.openFor(bubbleRow.captionId, bubbleRow.hasMedia ? bubbleRow.text
                                                  : page.theme.messageText(bubbleRow.kind, bubbleRow.text),
                                                  {
                                                      id: bubbleRow.captionId,
                                                      sender: bubbleRow.isOutgoing ? qsTr("You") : bubbleRow.senderName !== "" ? bubbleRow.senderName : page.title,
                                                      kind: bubbleRow.kind,
                                                      text: bubbleRow.text
                                                  },
                                                  bubbleRow.isAlbum ? bubbleRow.albumItems.map(item => item.id).join(",")
                                                                    : String(bubbleRow.messageId),
                                                  bubbleRow.deleted)
                }

                readonly property real maxWidth: bubbleRow.width * 0.78 - (bubbleRow.showSender ? 44 : 0)
                // Photos, videos and albums fill the bubble up to its edges, as in
                // Telegram Desktop: the bubble is as wide as the picture, and the
                // picture takes its rounded corners where nothing is above or below.
                readonly property bool edge: !bubbleRow.bare
                    && (bubbleRow.isAlbum ? albumView.visual : bubbleRow.hasMedia && mediaView.visual)
                readonly property bool topEdge: edge && !sender.visible && !forwardLabel.visible && !replyQuote.visible
                readonly property bool bottomEdge: edge && !body.visible && !reactionFlow.visible
                readonly property real mediaMax: Math.min(430, maxWidth - (edge ? 0 : 24))

                x: bubbleRow.isOutgoing ? bubbleRow.width - width - 12 : bubbleRow.showSender ? 56 : 12
                y: bubbleRow.dayHeight + (bubbleRow.unreadMark ? 36 : 0)
                width: edge ? Math.min(maxWidth, bubbleRow.isAlbum ? albumView.implicitWidth : mediaView.implicitWidth)
                     : Math.min(maxWidth, Math.max(body.visible ? body.implicitWidth : 0, sender.implicitWidth,
                                                   forwardLabel.visible ? forwardLabel.implicitWidth : 0,
                                                   replyQuote.visible ? replyQuote.quoteWidth : 0,
                                                   reactionFlow.visible ? reactionMeasure.implicitWidth : 0,
                                                   meta.implicitWidth, mediaView.visible ? mediaView.implicitWidth : 0,
                                                   linkCard.visible ? 300 : 0,
                                                   pollCard.visible ? 320 : 0,
                                                   botButtons.visible ? botButtons.wanted : 0,
                                                   albumView.visible ? albumView.implicitWidth : 0) + 24)
                height: content.y + content.height + (bottomEdge ? 0 : 8)
                radius: 14
                color: bubbleRow.bare ? "transparent"
                     : bubbleRow.isOutgoing ? page.theme.outgoing : page.theme.surface

                // Time over the picture's corner when nothing is under it.
                Rectangle {
                    anchors { right: parent.right; bottom: parent.bottom; margins: 8 }
                    visible: bubble.bottomEdge
                    z: 2
                    width: metaOver.implicitWidth + 14
                    height: 20
                    radius: 10
                    color: "#80000000"

                    MetaRow {
                        id: metaOver

                        anchors.centerIn: parent
                        date: bubbleRow.date
                        sendState: bubbleRow.sendState
                        outgoing: bubbleRow.isOutgoing
                        messageId: bubbleRow.messageId
                        edited: bubbleRow.edited
                        deleted: bubbleRow.deleted
                        tint: bubbleRow.sendState === 2 ? page.theme.danger : "#ffffff"
                        readTint: "#ffffff"
                    }
                }
                Column {
                    id: content

                    x: 12
                    y: bubble.topEdge ? 0 : 8
                    width: bubble.width - 24
                    spacing: 2

                    Text {
                        id: sender

                        visible: bubbleRow.showSender
                        width: parent.width
                        color: page.theme.accent
                        elide: Text.ElideRight
                        font.pixelSize: 13
                        font.weight: Font.DemiBold
                        text: bubbleRow.senderName

                        TapHandler {
                            onTapped: page.infoRequested(bubbleRow.senderId < 0 ? bubbleRow.senderId : 0,
                                                         bubbleRow.senderId > 0 ? bubbleRow.senderId : 0)
                        }
                        HoverHandler {
                            cursorShape: Qt.PointingHandCursor
                        }
                    }
                    Text {
                        id: forwardLabel

                        visible: bubbleRow.forwardFrom !== ""
                        width: parent.width
                        color: page.theme.accent
                        elide: Text.ElideRight
                        font.pixelSize: 13
                        text: qsTr("Forwarded from %1").arg(bubbleRow.forwardFrom === "?" ? qsTr("unknown") : bubbleRow.forwardFrom)
                    }
                    // What this message answers; a click goes there.
                    Rectangle {
                        id: replyQuote

                        readonly property real quoteWidth: Math.max(replySender.implicitWidth, replyText.implicitWidth) + 18

                        visible: bubbleRow.replyInfo !== null
                        width: parent.width
                        height: replySender.text !== "" ? 40 : 24
                        radius: 6
                        color: Qt.rgba(page.theme.accent.r, page.theme.accent.g, page.theme.accent.b, 0.12)

                        Rectangle {
                            width: 3
                            height: parent.height
                            radius: 1.5
                            color: page.theme.accent
                        }
                        Text {
                            id: replySender

                            anchors { left: parent.left; leftMargin: 10; right: parent.right; rightMargin: 8; top: parent.top; topMargin: 3 }
                            color: page.theme.accent
                            elide: Text.ElideRight
                            font.pixelSize: 13
                            font.weight: Font.DemiBold
                            text: bubbleRow.replyInfo !== null ? bubbleRow.replyInfo.sender : ""
                        }
                        Text {
                            id: replyText

                            anchors { left: replySender.left; right: replySender.right; bottom: parent.bottom; bottomMargin: 4 }
                            color: page.theme.fg
                            elide: Text.ElideRight
                            maximumLineCount: 1
                            textFormat: Text.PlainText
                            font.pixelSize: 13
                            text: bubbleRow.replyInfo === null ? ""
                                : bubbleRow.replyInfo.kind === "deleted" ? qsTr("Deleted message")
                                : page.theme.messageText(bubbleRow.replyInfo.kind, bubbleRow.replyInfo.text).replace(/\n/g, " ")
                        }
                        TapHandler {
                            enabled: bubbleRow.replyInfo !== null && bubbleRow.replyInfo.id !== 0
                            onTapped: messages.openAt(page.chatId, bubbleRow.replyInfo.id)
                        }
                        HoverHandler {
                            enabled: bubbleRow.replyInfo !== null && bubbleRow.replyInfo.id !== 0
                            cursorShape: Qt.PointingHandCursor
                        }
                    }
                    MessageMedia {
                        id: mediaView

                        visible: bubbleRow.hasMedia && !bubbleRow.isAlbum
                        x: bubble.edge ? -12 : 0
                        width: bubble.edge ? bubble.width : Math.min(implicitWidth, parent.width)
                        height: implicitHeight
                        maxWidth: bubble.mediaMax
                        roundTop: bubble.topEdge
                        roundBottom: bubble.bottomEdge
                        theme: page.theme
                        model: messages
                        kind: bubbleRow.kind
                        fileId: bubbleRow.fileId
                        filePath: bubbleRow.filePath
                        fileSize: bubbleRow.fileSize
                        fileDownloaded: bubbleRow.fileDownloaded
                        fileDownloading: bubbleRow.fileDownloading
                        thumbId: bubbleRow.thumbId
                        thumbPath: bubbleRow.thumbPath
                        mini: bubbleRow.mini
                        mediaWidth: bubbleRow.mediaWidth
                        mediaHeight: bubbleRow.mediaHeight
                        duration: bubbleRow.duration
                        fileName: bubbleRow.fileName
                        animated: bubbleRow.animated
                        waveform: bubbleRow.waveform
                        lottie: bubbleRow.lottie
                        onViewRequested: (kind, path) => viewer.show(kind, path)
                    }
                    AlbumView {
                        id: albumView

                        visible: bubbleRow.isAlbum
                        x: bubble.edge ? -12 : 0
                        width: bubble.edge ? bubble.width : Math.min(implicitWidth, parent.width)
                        height: implicitHeight
                        maxWidth: bubble.mediaMax
                        roundTop: bubble.topEdge
                        roundBottom: bubble.bottomEdge
                        theme: page.theme
                        model: messages
                        items: bubbleRow.albumItems
                        onViewRequested: (kind, path) => viewer.show(kind, path)
                        onGalleryRequested: (list, index) => viewer.showGallery(list, index)
                    }
                    TextEdit {
                        id: body

                        // With media the text is a caption (stickers: just the emoji).
                        visible: bubbleRow.hasMedia ? bubbleRow.text !== "" && !bubbleRow.bare : bubbleRow.pollInfo === null
                        width: parent.width
                        readOnly: true
                        selectByMouse: true
                        wrapMode: Text.Wrap
                        // Links and formatting come as rich text; the rest stays plain
                        // (a message saying "<b>" shows just that).
                        textFormat: bubbleRow.html !== "" ? TextEdit.RichText : TextEdit.PlainText
                        color: page.theme.fg
                        selectionColor: page.theme.accent
                        selectedTextColor: page.theme.accentText
                        font.pixelSize: 15
                        text: bubbleRow.html !== "" ? page.richStyle + bubbleRow.html
                            : bubbleRow.hasMedia ? bubbleRow.text : page.theme.messageText(bubbleRow.kind, bubbleRow.text)
                        onLinkActivated: link => page.openLink(link)

                        HoverHandler {
                            cursorShape: body.hoveredLink !== "" ? Qt.PointingHandCursor : Qt.IBeamCursor
                        }
                        ToolTip.visible: body.hoveredLink !== "" && page.linkAddress(body.hoveredLink) !== ""
                        ToolTip.delay: 500
                        ToolTip.text: page.linkAddress(body.hoveredLink)
                    }
                    // A link's preview: site, title, a few lines of text, a picture.
                    Rectangle {
                        id: linkCard

                        readonly property var info: bubbleRow.linkInfo
                        readonly property bool hasPhoto: info !== null && (info.photoPath !== "" || info.mini !== "")

                        visible: info !== null && (info.title !== "" || info.description !== "" || info.site !== "")
                        width: parent.width
                        height: visible ? Math.max(linkText.implicitHeight, hasPhoto ? 64 : 0) + 12 : 0
                        radius: 6
                        color: Qt.rgba(page.theme.accent.r, page.theme.accent.g, page.theme.accent.b, 0.10)

                        Component.onCompleted: if (info !== null && info.photoId !== 0 && info.photoPath === "") messages.download(info.photoId)

                        Rectangle {
                            width: 3
                            height: parent.height
                            radius: 1.5
                            color: page.theme.accent
                        }
                        Column {
                            id: linkText

                            anchors { left: parent.left; leftMargin: 10; right: linkPhoto.visible ? linkPhoto.left : parent.right; rightMargin: 8; top: parent.top; topMargin: 6 }
                            spacing: 1

                            Text {
                                width: parent.width
                                visible: text !== ""
                                color: page.theme.accent
                                elide: Text.ElideRight
                                font.pixelSize: 13
                                font.weight: Font.DemiBold
                                text: linkCard.info !== null ? linkCard.info.site : ""
                            }
                            Text {
                                width: parent.width
                                visible: text !== ""
                                color: page.theme.fg
                                wrapMode: Text.Wrap
                                maximumLineCount: 2
                                elide: Text.ElideRight
                                font.pixelSize: 13
                                font.weight: Font.DemiBold
                                textFormat: Text.PlainText
                                text: linkCard.info !== null ? linkCard.info.title : ""
                            }
                            Text {
                                width: parent.width
                                visible: text !== ""
                                color: page.theme.fg
                                opacity: 0.85
                                wrapMode: Text.Wrap
                                maximumLineCount: 3
                                elide: Text.ElideRight
                                font.pixelSize: 13
                                textFormat: Text.PlainText
                                text: linkCard.info !== null ? linkCard.info.description : ""
                            }
                        }
                        Image {
                            id: linkPhoto

                            anchors { right: parent.right; rightMargin: 6; top: parent.top; topMargin: 6 }
                            visible: linkCard.hasPhoto
                            width: 64
                            height: 64
                            fillMode: Image.PreserveAspectCrop
                            asynchronous: true
                            smooth: true
                            sourceSize.width: 128
                            source: linkCard.info === null ? ""
                                  : linkCard.info.photoPath !== "" ? "file://" + linkCard.info.photoPath
                                  : linkCard.info.mini !== "" ? "data:image/jpeg;base64," + linkCard.info.mini : ""
                        }
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: page.linkActivated(linkCard.info.url)
                        }
                    }
                    // A poll: answers to pick, then how the votes went.
                    Column {
                        id: pollCard

                        readonly property var info: bubbleRow.pollInfo
                        readonly property bool voted: info !== null && info.options.some(o => o.chosen)
                        // Results once voted or closed; until then the answers are buttons.
                        readonly property bool results: info !== null && (voted || info.closed)
                        // Multiple answers are ticked first, then sent with "Vote".
                        property var ticked: []

                        visible: info !== null
                        width: parent.width
                        spacing: 6

                        Text {
                            width: parent.width
                            color: page.theme.fg
                            wrapMode: Text.Wrap
                            textFormat: Text.PlainText
                            font.pixelSize: 15
                            font.weight: Font.DemiBold
                            text: bubbleRow.text
                        }
                        Text {
                            color: page.theme.muted
                            font.pixelSize: 12
                            text: pollCard.info === null ? ""
                                  : pollCard.info.closed ? qsTr("Final results")
                                  : (pollCard.info.anonymous ? (pollCard.info.quiz ? qsTr("Anonymous quiz") : qsTr("Anonymous poll"))
                                                             : (pollCard.info.quiz ? qsTr("Quiz") : qsTr("Poll")))
                        }
                        Repeater {
                            model: pollCard.info !== null ? pollCard.info.options : []

                            Item {
                                id: option

                                required property var modelData
                                required property int index
                                readonly property bool isRight: pollCard.info.quiz && pollCard.info.correct === index
                                readonly property bool isTicked: pollCard.ticked.includes(index)

                                width: pollCard.width
                                height: Math.max(optionText.implicitHeight, 20) + (pollCard.results ? 10 : 4)

                                // Left: a circle to pick, or the share in per cent.
                                Text {
                                    anchors { left: parent.left; top: parent.top }
                                    width: 38
                                    visible: pollCard.results
                                    color: page.theme.fg
                                    font.pixelSize: 13
                                    font.weight: Font.DemiBold
                                    text: option.modelData.percent + "%"
                                }
                                Rectangle {
                                    anchors { left: parent.left; leftMargin: 2; top: parent.top; topMargin: 1 }
                                    visible: !pollCard.results
                                    width: 18
                                    height: 18
                                    radius: pollCard.info.multiple ? 4 : 9
                                    color: option.isTicked ? page.theme.accent : "transparent"
                                    border.width: 1.5
                                    border.color: option.isTicked ? page.theme.accent : page.theme.muted
                                }
                                Text {
                                    id: optionText

                                    anchors { left: parent.left; leftMargin: pollCard.results ? 42 : 28; right: parent.right; top: parent.top }
                                    color: page.theme.fg
                                    wrapMode: Text.Wrap
                                    textFormat: Text.PlainText
                                    font.pixelSize: 14
                                    text: option.modelData.text + (option.modelData.chosen ? "  ✓" : "")
                                         + (pollCard.results && option.isRight ? "  ✅" : "")
                                }
                                // The share as a bar under the answer.
                                Rectangle {
                                    anchors { left: optionText.left; bottom: parent.bottom; bottomMargin: 2 }
                                    visible: pollCard.results
                                    width: Math.max(4, (option.width - 42) * option.modelData.percent / 100)
                                    height: 4
                                    radius: 2
                                    color: pollCard.info.quiz && option.modelData.chosen && !option.isRight ? page.theme.danger : page.theme.accent
                                }
                                MouseArea {
                                    anchors.fill: parent
                                    enabled: !pollCard.results && !page.selecting
                                    cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                                    onClicked: {
                                        if (pollCard.info.multiple) {
                                            const next = pollCard.ticked.filter(i => i !== option.index);
                                            if (!option.isTicked)
                                                next.push(option.index);
                                            pollCard.ticked = next;
                                        } else {
                                            messages.vote(bubbleRow.captionId, String(option.index));
                                        }
                                    }
                                }
                            }
                        }
                        Item {
                            width: parent.width
                            height: 22

                            Text {
                                anchors.verticalCenter: parent.verticalCenter
                                color: page.theme.muted
                                font.pixelSize: 12
                                text: pollCard.info === null ? "" : pollCard.info.total === 0 ? qsTr("No votes yet")
                                      : qsTr("%n vote(s)", "", pollCard.info.total)
                            }
                            Text {
                                anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                                readonly property string action: pollCard.info === null || pollCard.info.closed ? ""
                                    : pollCard.voted && !pollCard.info.quiz ? "retract"
                                    : !pollCard.results && pollCard.info.multiple && pollCard.ticked.length > 0 ? "vote" : ""
                                visible: action !== ""
                                color: page.theme.accent
                                font.pixelSize: 13
                                font.weight: Font.DemiBold
                                text: action === "retract" ? qsTr("Retract vote") : qsTr("Vote")

                                MouseArea {
                                    anchors.fill: parent
                                    anchors.margins: -6
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: {
                                        if (parent.action === "retract") {
                                            messages.vote(bubbleRow.captionId, "");
                                        } else {
                                            messages.vote(bubbleRow.captionId, pollCard.ticked.join(","));
                                        }
                                        pollCard.ticked = [];
                                    }
                                }
                            }
                        }
                    }
                    // A bot's buttons: rows sharing the bubble's width.
                    Column {
                        id: botButtons

                        visible: bubbleRow.buttonRows.length > 0
                        width: parent.width
                        spacing: 4
                        readonly property real wanted: Math.min(bubble.maxWidth - 24, Math.max(...bubbleRow.buttonRows.map(row => row.length * 120), 0))

                        Repeater {
                            model: bubbleRow.buttonRows

                            Row {
                                id: buttonRow

                                required property var modelData

                                spacing: 4

                                Repeater {
                                    model: buttonRow.modelData

                                    Button {
                                        id: botButton

                                        required property var modelData

                                        width: (botButtons.width - (buttonRow.modelData.length - 1) * 4) / buttonRow.modelData.length
                                        height: 34
                                        enabled: modelData.kind !== "other"
                                        ToolTip.visible: hovered && modelData.kind === "url"
                                        ToolTip.text: modelData.value
                                        onClicked: {
                                            if (modelData.kind === "callback") {
                                                messages.pressButton(bubbleRow.captionId, modelData.value);
                                            } else if (modelData.kind === "url") {
                                                linkConfirm.address = modelData.value;
                                                linkConfirm.open();
                                            } else if (modelData.kind === "copy") {
                                                clipboard.copyText(modelData.value);
                                            }
                                        }

                                        contentItem: Text {
                                            horizontalAlignment: Text.AlignHCenter
                                            verticalAlignment: Text.AlignVCenter
                                            elide: Text.ElideRight
                                            color: botButton.enabled ? page.theme.accent : page.theme.muted
                                            font.pixelSize: 13
                                            font.weight: Font.DemiBold
                                            text: botButton.modelData.text + (botButton.modelData.kind === "url" ? " ↗" : "")
                                        }
                                        background: Rectangle {
                                            radius: 8
                                            color: botButton.hovered ? page.theme.surfaceHover
                                                                     : Qt.rgba(page.theme.accent.r, page.theme.accent.g, page.theme.accent.b, 0.10)
                                        }
                                    }
                                }
                            }
                        }
                    }
                    // Reactions: the user's own ones filled; a click puts or takes one back.
                    Flow {
                        id: reactionFlow

                        visible: bubbleRow.reactionList.length > 0
                        width: parent.width
                        spacing: 6
                        topPadding: 4

                        Repeater {
                            model: bubbleRow.reactionList

                            ReactionChip {
                                required property var modelData
                                reaction: modelData
                                onClicked: {
                                    if (!modelData.paid && bubbleRow.canReact)
                                        messages.react(bubbleRow.captionId, modelData.emoji, modelData.customId);
                                }
                            }
                        }
                    }
                    // The same chips on one line, unseen: how wide the bubble wants to be.
                    Row {
                        id: reactionMeasure

                        visible: false
                        spacing: 6

                        Repeater {
                            model: bubbleRow.reactionList

                            ReactionChip {
                                required property var modelData
                                reaction: modelData
                            }
                        }
                    }
                    MetaRow {
                        id: meta

                        anchors.right: parent.right
                        // Over the picture instead when nothing is under it.
                        visible: !bubble.bottomEdge
                        date: bubbleRow.date
                        sendState: bubbleRow.sendState
                        outgoing: bubbleRow.isOutgoing
                        messageId: bubbleRow.messageId
                        edited: bubbleRow.edited
                        deleted: bubbleRow.deleted
                        tint: bubbleRow.sendState === 2 ? page.theme.danger : page.theme.muted
                    }
                }
            }
        }

        Text {
            anchors.centerIn: parent
            visible: list.count === 0
            color: page.theme.muted
            text: messages.loading ? qsTr("Loading…") : messages.complete ? qsTr("No messages yet") : ""
        }
    }

    // Back to the newest messages (reloads them if the chat opened further up).
    RoundButton {
        id: downButton

        anchors { right: parent.right; rightMargin: 16; bottom: composer.top; bottomMargin: 12 }
        width: 44
        height: 44
        z: 2
        visible: list.count > 0 && (!messages.newerComplete || !list.atYEnd)
        Accessible.name: qsTr("Go to the newest messages")
        ToolTip.visible: hovered
        ToolTip.text: qsTr("Go to the newest messages")
        onClicked: {
            if (messages.newerComplete)
                list.positionViewAtBeginning();
            else
                messages.jumpToLatest();
        }

        contentItem: Item {
            Icon {
                anchors.centerIn: parent
                name: "down"
                color: page.theme.fg
                strokeWidth: 2
            }
        }
        background: Rectangle {
            radius: 22
            color: downButton.hovered ? page.theme.surfaceHover : page.theme.surface
            border.width: 1
            border.color: page.theme.surfaceHover
        }
    }

    // Unread mentions: each click goes to the oldest one.
    RoundButton {
        id: mentionButton

        anchors { right: parent.right; rightMargin: 16; bottom: downButton.visible ? downButton.top : composer.top; bottomMargin: 12 }
        width: 44
        height: 44
        z: 2
        visible: messages.mentions > 0
        Accessible.name: qsTr("Go to the next mention")
        ToolTip.visible: hovered
        ToolTip.text: qsTr("Go to the next mention")
        onClicked: messages.nextMention()

        contentItem: Item {
            Text {
                anchors.centerIn: parent
                color: page.theme.fg
                font.pixelSize: 20
                font.weight: Font.DemiBold
                text: "@"
            }
        }
        background: Rectangle {
            radius: 22
            color: mentionButton.hovered ? page.theme.surfaceHover : page.theme.surface
            border.width: 1
            border.color: page.theme.surfaceHover
        }
        Rectangle {
            anchors { horizontalCenter: parent.horizontalCenter; verticalCenter: parent.top }
            width: Math.max(20, mentionCount.implicitWidth + 10)
            height: 20
            radius: 10
            color: page.theme.accent

            Text {
                id: mentionCount

                anchors.centerIn: parent
                color: page.theme.accentText
                font.pixelSize: 11
                font.weight: Font.Bold
                text: messages.mentions
            }
        }
    }

    // Members for the "@" being typed, above the field.
    Rectangle {
        anchors { left: parent.left; right: parent.right; bottom: replyBar.top; leftMargin: 56; rightMargin: 56 }
        visible: page.mentionWord !== "" && page.memberHints.length > 0
        height: Math.min(page.memberHints.length, 5) * 44 + 8
        radius: 12
        z: 3
        color: page.theme.surface
        border.width: 1
        border.color: page.theme.surfaceHover

        ListView {
            anchors.fill: parent
            anchors.margins: 4
            clip: true
            model: page.memberHints
            currentIndex: page.memberAt

            delegate: ItemDelegate {
                id: memberRow

                required property var modelData
                required property int index

                width: ListView.view.width
                height: 44
                onClicked: page.insertMember(modelData)

                background: Rectangle {
                    radius: 8
                    color: memberRow.index === page.memberAt || memberRow.hovered ? page.theme.surfaceHover : "transparent"
                }
                contentItem: Row {
                    spacing: 8

                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        color: page.theme.fg
                        font.pixelSize: 14
                        textFormat: Text.PlainText
                        text: memberRow.modelData.name
                    }
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        visible: text !== ""
                        color: page.theme.muted
                        font.pixelSize: 13
                        text: memberRow.modelData.username !== "" ? "@" + memberRow.modelData.username : ""
                    }
                }
            }
        }
    }

    // `notice`: floats over the bottom of the history, above the field.
    Rectangle {
        anchors { horizontalCenter: parent.horizontalCenter; bottom: replyBar.top; bottomMargin: 10 }
        visible: page.notice !== ""
        width: Math.min(noticeText.implicitWidth + 32, page.width - 40)
        height: noticeText.implicitHeight + 20
        radius: 14
        z: 2
        color: page.theme.surface
        border.width: 1
        border.color: page.theme.danger

        Text {
            id: noticeText

            anchors.centerIn: parent
            width: parent.width - 32
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            color: page.theme.fg
            font.pixelSize: 14
            text: page.notice
        }
        TapHandler { onTapped: page.notice = "" }
    }

    // A bot's keyboard: each button sends its text. The button in the field
    // hides and shows it.
    readonly property var keyboardRows: messages.keyboard !== "" ? JSON.parse(messages.keyboard) : []
    property bool keyboardShown: true
    Rectangle {
        id: botKeyboard

        anchors { left: parent.left; right: parent.right; bottom: composer.top }
        visible: page.keyboardRows.length > 0 && page.keyboardShown && page.canWrite && page.editing === null
        height: visible ? Math.min(keyboardColumn.implicitHeight + 12, 200) : 0
        color: page.theme.bg

        Flickable {
            anchors.fill: parent
            anchors.margins: 6
            clip: true
            contentHeight: keyboardColumn.implicitHeight

            Column {
                id: keyboardColumn

                width: parent.width
                spacing: 4

                Repeater {
                    model: page.keyboardRows

                    Row {
                        id: keyRow

                        required property var modelData

                        spacing: 4

                        Repeater {
                            model: keyRow.modelData

                            Button {
                                id: keyButton

                                required property string modelData

                                width: (keyboardColumn.width - (keyRow.modelData.length - 1) * 4) / keyRow.modelData.length
                                height: 38
                                onClicked: messages.send(modelData, 0)

                                contentItem: Text {
                                    horizontalAlignment: Text.AlignHCenter
                                    verticalAlignment: Text.AlignVCenter
                                    elide: Text.ElideRight
                                    color: page.theme.fg
                                    font.pixelSize: 14
                                    text: keyButton.modelData
                                }
                                background: Rectangle {
                                    radius: 8
                                    color: keyButton.hovered ? page.theme.surfaceHover : page.theme.surface
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Above the field while answering a message.
    Rectangle {
        id: replyBar

        anchors { left: parent.left; right: parent.right; bottom: botKeyboard.top }
        height: (page.replyTo !== null || page.editing !== null) && page.canWrite ? 48 : 0
        visible: height > 0
        color: page.theme.bg

        Icon {
            id: replyIcon

            anchors { left: parent.left; leftMargin: 18; verticalCenter: parent.verticalCenter }
            width: 20
            height: 20
            name: page.editing !== null ? "edit" : "reply"
            color: page.theme.accent
        }
        Rectangle {
            anchors { left: replyIcon.right; leftMargin: 14; top: parent.top; topMargin: 6; bottom: parent.bottom; bottomMargin: 6 }
            width: 3
            radius: 1.5
            color: page.theme.accent
        }
        Column {
            anchors { left: replyIcon.right; leftMargin: 26; right: replyClose.left; rightMargin: 8; verticalCenter: parent.verticalCenter }

            Text {
                width: parent.width
                color: page.theme.accent
                elide: Text.ElideRight
                font.pixelSize: 13
                font.weight: Font.DemiBold
                text: page.editing !== null ? qsTr("Edit message")
                    : page.replyTo !== null ? qsTr("Reply to %1").arg(page.replyTo.sender) : ""
            }
            Text {
                width: parent.width
                color: page.theme.muted
                elide: Text.ElideRight
                maximumLineCount: 1
                textFormat: Text.PlainText
                font.pixelSize: 13
                text: page.editing !== null ? page.editing.preview.replace(/\n/g, " ")
                    : page.replyTo !== null ? page.theme.messageText(page.replyTo.kind, page.replyTo.text).replace(/\n/g, " ") : ""
            }
        }
        ToolButton {
            id: replyClose

            anchors { right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
            width: 32
            height: 32
            Accessible.name: page.editing !== null ? qsTr("Cancel editing") : qsTr("Cancel reply")
            onClicked: page.editing !== null ? page.cancelEdit() : page.replyTo = null

            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    width: 18
                    height: 18
                    name: "close"
                    color: page.theme.muted
                }
            }
            background: Rectangle {
                radius: 16
                color: replyClose.hovered ? page.theme.surfaceHover : "transparent"
            }
        }
    }

    Rectangle {
        id: composer

        anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
        height: page.canWrite ? Math.min(inputScroll.implicitHeight, 160) + 20 : 56
        color: page.theme.bg

        // No writing here: join, or say why not.
        Item {
            anchors.fill: parent
            visible: !page.canWrite

            Button {
                id: joinButton

                anchors.centerIn: parent
                visible: page.access !== null && page.access.canJoin
                flat: true
                text: page.isChannel ? qsTr("Join channel") : qsTr("Join group")
                onClicked: messages.join()
                contentItem: Text {
                    color: page.theme.accent
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                    text: joinButton.text
                }
                background: Rectangle {
                    radius: 18
                    implicitWidth: 200
                    implicitHeight: 40
                    color: joinButton.hovered ? page.theme.surfaceHover : "transparent"
                }
            }
            Text {
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 20 }
                visible: !joinButton.visible
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                color: page.theme.muted
                font.pixelSize: 14
                text: {
                    if (page.access === null)
                        return "";
                    switch (page.access.restriction) {
                    case "readonly": return qsTr("Only admins can post in this channel");
                    case "secret-pending": return qsTr("Waiting for %1 to come online…").arg(page.title);
                    case "secret-closed": return qsTr("This secret chat was closed");
                    case "banned": return page.isChannel ? qsTr("You were removed from this channel")
                                                         : qsTr("You were removed from this group");
                    default: return qsTr("Sending messages is not allowed in this group");
                    }
                }
            }
        }

        ScrollView {
            id: inputScroll

            anchors { left: attachButton.right; leftMargin: 6; right: sendButton.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
            visible: page.canWrite
            height: Math.min(implicitHeight, 160)

            TextArea {
                id: input

                // Typing (not editing a sent message) updates the draft.
                onTextChanged: {
                    page.updateMention();
                    if (page.quiet || page.editing !== null)
                        return;
                    draftTimer.restart();
                    if (text !== "")
                        messages.sendTyping();
                }

                focus: true
                wrapMode: TextEdit.Wrap
                color: page.theme.fg
                placeholderText: page.access !== null && !page.access.canSend ? qsTr("Caption") : qsTr("Message")
                placeholderTextColor: page.theme.muted
                selectionColor: page.theme.accent
                selectedTextColor: page.theme.accentText
                font.pixelSize: 15
                leftPadding: 14
                // Room for the emoji / sticker button (and the bot keyboard's).
                rightPadding: keyboardButton.visible ? 80 : 44
                topPadding: 10
                bottomPadding: 10

                background: Rectangle {
                    radius: 20
                    color: page.theme.surface
                    border.width: 1
                    border.color: input.activeFocus ? page.theme.accent : "transparent"
                }

                // Enter sends, Shift+Enter starts a new line.
                onCursorPositionChanged: page.updateMention()
                Keys.onPressed: event => {
                    // The member list takes the arrows, Tab, Enter and Escape.
                    if (page.memberHints.length > 0 && page.mentionWord !== "") {
                        if (event.key === Qt.Key_Down || event.key === Qt.Key_Up) {
                            const n = page.memberHints.length;
                            page.memberAt = (page.memberAt + (event.key === Qt.Key_Down ? 1 : n - 1)) % n;
                            event.accepted = true;
                            return;
                        }
                        if (event.key === Qt.Key_Tab || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                            page.insertMember(page.memberHints[page.memberAt]);
                            event.accepted = true;
                            return;
                        }
                        if (event.key === Qt.Key_Escape) {
                            page.mentionWord = "";
                            messages.searchMembers("");
                            event.accepted = true;
                            return;
                        }
                    }
                    // Up in an empty field edits our last message, as in Telegram.
                    if (event.key === Qt.Key_Up && input.text === "" && page.editing === null
                            && event.modifiers === Qt.NoModifier) {
                        const own = messages.lastOwnMessage();
                        if (own !== 0) {
                            event.accepted = true;
                            page.startEdit(own);
                            return;
                        }
                    }
                    if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                            && !(event.modifiers & Qt.ShiftModifier)) {
                        event.accepted = true;
                        page.submit();
                    } else if (event.matches(StandardKey.Paste)) {
                        // A copied picture or files: send them; text pastes as usual.
                        const files = messages.clipboardFiles();
                        if (files !== "") {
                            event.accepted = true;
                            page.askToSend(files);
                        }
                    } else if (event.modifiers & Qt.ControlModifier) {
                        const marks = { [Qt.Key_B]: "**", [Qt.Key_I]: "__" };
                        // Any layout: the letter of the physical key.
                        const key = page.theme.latinKey(event);
                        if (event.modifiers & Qt.ShiftModifier) {
                            if (key === Qt.Key_M) { page.wrapSelection("`"); event.accepted = true; }
                            else if (key === Qt.Key_X) { page.wrapSelection("~~"); event.accepted = true; }
                            else if (key === Qt.Key_P) { page.wrapSelection("||"); event.accepted = true; }
                        } else if (marks[key] !== undefined) {
                            page.wrapSelection(marks[key]);
                            event.accepted = true;
                        }
                    }
                }
            }
        }

        // While recording: covers the field with the time and a way out.
        Rectangle {
            anchors.fill: inputScroll
            visible: page.recording
            radius: 20
            color: page.theme.surface

            Rectangle {
                id: recordDot

                anchors { left: parent.left; leftMargin: 16; verticalCenter: parent.verticalCenter }
                width: 10
                height: 10
                radius: 5
                color: page.theme.danger

                SequentialAnimation on opacity {
                    running: page.recording
                    loops: Animation.Infinite
                    NumberAnimation { to: 0.2; duration: 600 }
                    NumberAnimation { to: 1; duration: 600 }
                }
            }
            Text {
                anchors { left: recordDot.right; leftMargin: 10; verticalCenter: parent.verticalCenter }
                color: page.theme.fg
                font.pixelSize: 15
                font.features: { "tnum": 1 }
                text: {
                    const s = Math.floor(recorder.duration / 1000);
                    return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
                }
            }
            Text {
                anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
                color: page.theme.accent
                font.pixelSize: 14
                text: qsTr("Cancel")

                TapHandler { onTapped: page.stopRecording(false) }
                HoverHandler { cursorShape: Qt.PointingHandCursor }
            }
        }

        // Picked files go out together (photos and videos as albums); the typed text
        // becomes the caption.
        ToolButton {
            id: attachButton

            anchors { left: parent.left; leftMargin: 8; bottom: inputScroll.bottom }
            // Hidden where media are not allowed; the field takes its place.
            visible: page.canWrite && (page.access === null || page.access.canSendMedia)
            width: visible ? 40 : 0
            height: 40
            Accessible.name: qsTr("Attach file")
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Attach file")
            onClicked: fileDialog.open()

            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    name: "attach"
                    color: page.theme.muted
                }
            }
            background: Rectangle {
                radius: 20
                color: attachButton.hovered ? page.theme.surfaceHover : "transparent"
            }
        }

        ToolButton {
            id: keyboardButton

            anchors { right: pickerButton.left; bottom: inputScroll.bottom; bottomMargin: 2 }
            visible: page.keyboardRows.length > 0 && page.canWrite && page.editing === null
            width: 36
            height: 36
            Accessible.name: page.keyboardShown ? qsTr("Hide the bot's keyboard") : qsTr("Show the bot's keyboard")
            ToolTip.visible: hovered
            ToolTip.text: Accessible.name
            onClicked: page.keyboardShown = !page.keyboardShown

            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    name: "keyboard"
                    color: page.keyboardShown ? page.theme.accent : page.theme.muted
                }
            }
            background: Rectangle {
                radius: 18
                color: keyboardButton.hovered ? page.theme.surfaceHover : "transparent"
            }
        }

        // Emoji, stickers and GIFs.
        ToolButton {
            id: pickerButton

            anchors { right: inputScroll.right; rightMargin: 4; bottom: inputScroll.bottom; bottomMargin: 2 }
            visible: page.canWrite && page.editing === null
            width: 36
            height: 36
            Accessible.name: qsTr("Emoji, stickers and GIFs")
            ToolTip.visible: hovered
            ToolTip.text: qsTr("Emoji, stickers and GIFs")
            onClicked: picker.visible ? picker.close() : picker.open()

            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    name: "smile"
                    color: picker.visible ? page.theme.accent : page.theme.muted
                }
            }
            background: Rectangle {
                radius: 18
                color: pickerButton.hovered ? page.theme.surfaceHover : "transparent"
            }
        }

        FileDialog {
            id: fileDialog

            title: qsTr("Send files")
            fileMode: FileDialog.OpenFiles
            onAccepted: {
                messages.sendFiles(selectedFiles, input.text, page.replyTo !== null ? page.replyTo.id : 0);
                input.clear();
                page.replyTo = null;
                list.positionViewAtBeginning();
            }
        }

        Button {
            id: sendButton

            anchors { right: parent.right; rightMargin: 12; bottom: inputScroll.bottom }
            width: 40
            height: 40
            // With nothing typed it records a voice message instead.
            readonly property bool voice: page.recording || (input.text.trim().length === 0 && page.canSendMedia)

            visible: page.canWrite
            // Media only (rare): the typed text can still go as a caption.
            enabled: voice || (input.text.trim().length > 0 && (page.access === null || page.access.canSend))
            Accessible.name: page.recording ? qsTr("Send voice message") : voice ? qsTr("Record voice message") : qsTr("Send")
            ToolTip.visible: hovered && voice && !page.recording
            ToolTip.text: page.hasMicrophone ? qsTr("Record voice message") : qsTr("No microphone found")
            onClicked: {
                if (page.recording)
                    page.stopRecording(true);
                else if (voice)
                    page.startRecording();
                else
                    page.submit();
            }

            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    width: 20
                    height: 20
                    name: sendButton.voice && !page.recording ? "mic" : "send"
                    color: page.theme.accentText
                    strokeWidth: 2
                }
            }
            background: Rectangle {
                radius: 20
                color: page.theme.accent
                opacity: sendButton.enabled ? (sendButton.down ? 0.8 : 1) : 0.4
            }
        }
    }

    // An emoji, or a custom emoji's picture (animated if it is) once it has
    // arrived; until then the emoji it stands for, or a dot.
    component EmojiView: Item {
        id: emojiView

        property string emoji
        property string customId
        property real size: 18
        readonly property string image: customId !== "" ? (messages.emojiRevision, messages.emojiImage(customId)) : ""
        readonly property string fallback: customId !== "" ? (messages.emojiRevision, messages.emojiFallback(customId)) : emoji

        implicitWidth: size
        implicitHeight: size

        AnimatedImage {
            anchors.fill: parent
            visible: emojiView.image !== ""
            source: emojiView.image !== "" ? "file://" + emojiView.image : ""
            fillMode: Image.PreserveAspectFit
            smooth: true
            playing: visible && page.visible && Qt.application.state === Qt.ApplicationActive && page.theme.autoplayMedia
        }
        Text {
            anchors.centerIn: parent
            visible: emojiView.image === ""
            font.pixelSize: emojiView.size * 0.8
            color: page.theme.muted
            text: emojiView.fallback !== "" ? page.emojiText(emojiView.fallback) : "·"
        }
    }

    // One reaction under a message: emoji and count, filled if it is the user's.
    component ReactionChip: AbstractButton {
        id: chip

        property var reaction: ({})

        implicitWidth: chipRow.implicitWidth + 16
        implicitHeight: 26
        hoverEnabled: true
        // Star reactions cost Telegram Stars: shown, never sent from Lunar.
        readonly property bool paid: reaction.paid === true
        ToolTip.visible: paid && hovered
        ToolTip.text: qsTr("Paid reaction: sent with Telegram Stars")

        contentItem: Item {
            Row {
                id: chipRow

                anchors.centerIn: parent
                spacing: 4

                EmojiView {
                    anchors.verticalCenter: parent.verticalCenter
                    size: 18
                    emoji: chip.reaction.emoji || ""
                    customId: chip.reaction.customId || ""
                }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    color: chip.paid ? "#f5b400" : chip.reaction.chosen ? page.theme.accentText : page.theme.fg
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                    text: chip.reaction.count || ""
                }
            }
        }
        background: Rectangle {
            radius: 13
            color: chip.paid ? Qt.rgba(0.96, 0.71, 0, chip.reaction.chosen ? 0.35 : 0.16)
                 : chip.reaction.chosen ? page.theme.accent
                 : chip.hovered ? page.theme.surfaceHover : Qt.rgba(page.theme.accent.r, page.theme.accent.g, page.theme.accent.b, 0.14)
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

    // A message's menu: copy its text, copy its link, delete it. What TDLib
    // allows arrives a moment after it opens (`menuReady`).
    Menu {
        id: messageMenu

        property real messageId: 0
        property string text: ""
        property var props: null
        // Only Lunar's copy of it is left.
        property bool deleted: false

        // For "Reply": what the quote shows. For "Forward": every message of an album.
        property var quote: null
        property string forwardIds: ""
        // What "Select" adds.
        readonly property var entry: ({ ids: forwardIds, sender: quote !== null ? quote.sender : "", text: text })

        function openFor(id, text, quote, forwardIds, deleted) {
            messageMenu.deleted = deleted === true;
            messageId = id;
            messageMenu.text = text;
            messageMenu.quote = quote;
            messageMenu.forwardIds = forwardIds;
            props = null;
            messages.loadMenu(id);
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
            implicitWidth: 220
            radius: 12
            color: page.theme.surface
            border.width: 1
            border.color: page.theme.surfaceHover
        }

        Connections {
            target: messages
            function onMenuReady(messageId, menu) {
                if (messageId === messageMenu.messageId)
                    messageMenu.props = JSON.parse(menu);
            }
        }

        MenuItem {
            text: qsTr("Reply")
            visible: !messageMenu.deleted && page.canWrite && (page.access === null || page.access.canSend)
            height: visible ? implicitHeight : 0
            onTriggered: {
                page.cancelEdit();
                page.replyTo = messageMenu.quote;
                input.forceActiveFocus();
            }
        }
        MenuItem {
            text: qsTr("Edit")
            visible: messageMenu.props !== null && messageMenu.props.canEdit === true
            height: visible ? implicitHeight : 0
            onTriggered: page.startEdit(messageMenu.messageId)
        }
        MenuItem {
            text: qsTr("Select")
            visible: !messageMenu.deleted
            onTriggered: page.toggleSelected(String(messageMenu.messageId), messageMenu.entry)
        }
        MenuItem {
            text: messageMenu.props !== null && messageMenu.props.isPinned ? qsTr("Unpin") : qsTr("Pin")
            visible: messageMenu.props !== null && messageMenu.props.canPin === true
            height: visible ? implicitHeight : 0
            onTriggered: messages.pinMessage(messageMenu.messageId, !messageMenu.props.isPinned)
        }
        MenuItem {
            text: qsTr("Forward")
            visible: !messageMenu.deleted
            onTriggered: forwardPicker.openFor(messageMenu.forwardIds)
        }
        MenuItem {
            text: qsTr("Copy Text")
            visible: messageMenu.text !== ""
            height: visible ? implicitHeight : 0
            onTriggered: clipboard.copyText(messageMenu.text)
        }
        MenuItem {
            text: qsTr("Copy Message Link")
            visible: messageMenu.props !== null && messageMenu.props.link !== ""
            height: visible ? implicitHeight : 0
            onTriggered: clipboard.copyText(messageMenu.props.link)
        }
        MenuItem {
            text: qsTr("Delete")
            visible: messageMenu.props !== null && messageMenu.props.canDelete
            height: visible ? implicitHeight : 0
            palette.windowText: page.theme.danger
            palette.text: page.theme.danger
            palette.buttonText: page.theme.danger
            onTriggered: {
                deleteConfirm.manyIds = "";
                deleteConfirm.messageId = messageMenu.messageId;
                deleteConfirm.forAll = messageMenu.props.canDeleteForAll;
                deleteConfirm.open();
            }
        }
    }

    // "Forward": pick the chat to send the message to, with an optional comment
    // that goes just before it.
    Popup {
        id: forwardPicker

        property string ids: ""

        function openFor(messageIds) {
            ids = messageIds;
            forwardSearch.text = "";
            forwardComment.text = "";
            open();
            forwardSearch.forceActiveFocus();
        }

        // The middle of the window, not of the chat pane.
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(380, page.width - 40)
        height: Math.min(520, page.height - 80)
        modal: true
        padding: 0
        background: Rectangle {
            radius: 14
            color: page.theme.surface
        }

        contentItem: Item {
            Text {
                id: forwardTitle

                anchors { left: parent.left; leftMargin: 20; top: parent.top; topMargin: 16 }
                color: page.theme.fg
                font.pixelSize: 17
                font.weight: Font.DemiBold
                text: qsTr("Forward to…")
            }
            TextField {
                id: forwardComment

                anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 16 }
                placeholderText: qsTr("Add a comment")
                placeholderTextColor: page.theme.muted
                color: page.theme.fg
                selectionColor: page.theme.accent
                selectedTextColor: page.theme.accentText
                leftPadding: 14
                background: Rectangle {
                    radius: 18
                    implicitHeight: 38
                    color: page.theme.bg
                    border.width: 1
                    border.color: forwardComment.activeFocus ? page.theme.accent : "transparent"
                }
            }
            TextField {
                id: forwardSearch

                anchors { left: parent.left; right: parent.right; top: forwardTitle.bottom; margins: 16 }
                placeholderText: qsTr("Search")
                placeholderTextColor: page.theme.muted
                color: page.theme.fg
                background: Rectangle {
                    radius: 18
                    color: page.theme.bg
                }
            }
            ListView {
                anchors { left: parent.left; right: parent.right; top: forwardSearch.bottom; topMargin: 8; bottom: forwardComment.top; bottomMargin: 8 }
                clip: true
                model: page.client
                ScrollBar.vertical: ScrollBar {}

                delegate: ItemDelegate {
                    id: target

                    required property real chatId
                    required property string title
                    required property string avatarPath
                    required property string avatarMini

                    readonly property bool matches: forwardSearch.text === ""
                        || title.toLowerCase().indexOf(forwardSearch.text.toLowerCase()) !== -1

                    width: ListView.view.width
                    height: matches ? 52 : 0
                    visible: matches
                    onClicked: {
                        messages.forward(forwardPicker.ids, target.chatId, forwardComment.text);
                        forwardPicker.close();
                        page.clearSelection();
                    }
                    background: Rectangle {
                        color: target.hovered ? page.theme.surfaceHover : "transparent"
                    }
                    contentItem: Item {
                        Avatar {
                            id: targetAvatar

                            anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
                            width: 38
                            height: 38
                            title: target.title
                            colorKey: target.chatId
                            path: target.avatarPath
                            mini: target.avatarMini
                        }
                        Text {
                            anchors { left: targetAvatar.right; leftMargin: 12; right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
                            color: page.theme.fg
                            elide: Text.ElideRight
                            font.pixelSize: 15
                            text: target.title
                        }
                    }
                }
            }
        }
    }

    // Files dragged from a file manager.
    DropArea {
        id: dropArea

        anchors.fill: parent
        enabled: page.canSendMedia
        onEntered: drag => drag.accepted = drag.hasUrls
        onDropped: drop => {
            const paths = drop.urls.map(url => String(url)).filter(url => url.startsWith("file://"))
                .map(url => decodeURIComponent(url.slice(7)));
            page.askToSend(paths.join("\n"));
        }

        Rectangle {
            anchors { fill: parent; margins: 12 }
            visible: dropArea.containsDrag
            radius: 16
            color: Qt.rgba(page.theme.bg.r, page.theme.bg.g, page.theme.bg.b, 0.85)
            border.width: 2
            border.color: page.theme.accent

            Text {
                anchors.centerIn: parent
                color: page.theme.accent
                font.pixelSize: 17
                font.weight: Font.DemiBold
                text: qsTr("Drop files here to send them")
            }
        }
    }

    // Pasted or dropped files: what goes out, with the typed text as the caption.
    Dialog {
        id: attachConfirm

        property string paths: ""
        readonly property var names: paths === "" ? [] : paths.split("\n").map(p => p.slice(p.lastIndexOf("/") + 1))

        function ask(list) {
            paths = list;
            open();
        }

        // The middle of the window, not of the chat pane.
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(380, page.width - 40)
        modal: true
        title: qsTr("Send %n file(s)?", "", names.length)
        standardButtons: Dialog.Cancel | Dialog.Ok
        // Qt's own button names come untranslated: ours instead.
        onAboutToShow: {
            standardButton(Dialog.Ok).text = qsTr("Send");
            standardButton(Dialog.Cancel).text = qsTr("Cancel");
        }
        palette.window: page.theme.surface
        palette.windowText: page.theme.fg
        palette.text: page.theme.fg
        palette.button: page.theme.surfaceHover
        palette.buttonText: page.theme.fg
        palette.highlight: page.theme.accent
        background: Rectangle {
            radius: 14
            color: page.theme.surface
        }
        contentWidth: width - leftPadding - rightPadding
        contentHeight: attachText.implicitHeight
        onAccepted: {
            messages.sendPaths(paths, input.text, page.replyTo !== null ? page.replyTo.id : 0);
            input.clear();
            page.replyTo = null;
            list.positionViewAtBeginning();
        }

        Label {
            id: attachText

            width: attachConfirm.contentWidth
            wrapMode: Text.Wrap
            color: page.theme.muted
            text: attachConfirm.names.join("\n") + (input.text.trim() !== "" ? "\n\n" + qsTr("The typed text goes with them as the caption.") : "")
        }
    }

    Dialog {
        id: deleteConfirm

        property real messageId: 0
        // Whether "for everyone" is possible here.
        property bool forAll: false
        // Deleting the selection: these ids instead of `messageId`.
        property string manyIds: ""
        property int manyCount: 0

        // The middle of the window, not of the chat pane.
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(360, page.width - 40)
        modal: true
        title: manyIds !== "" ? qsTr("Delete %n message(s)?", "", manyCount) : qsTr("Delete message?")
        standardButtons: Dialog.Cancel | Dialog.Ok
        // Qt's own button names come untranslated: ours instead.
        onAboutToShow: {
            standardButton(Dialog.Ok).text = qsTr("Delete");
            standardButton(Dialog.Cancel).text = qsTr("Cancel");
            revokeBox.checked = true;
        }
        palette.window: page.theme.surface
        palette.windowText: page.theme.fg
        palette.text: page.theme.fg
        palette.button: page.theme.surfaceHover
        palette.buttonText: page.theme.fg
        palette.highlight: page.theme.accent
        background: Rectangle {
            radius: 14
            color: page.theme.surface
        }
        onAccepted: {
            if (manyIds !== "") {
                messages.deleteMessages(manyIds, forAll && revokeBox.checked);
                page.clearSelection();
            } else {
                messages.deleteMessage(messageId, forAll && revokeBox.checked);
            }
        }

        CheckBox {
            id: revokeBox

            visible: deleteConfirm.forAll
            text: qsTr("Also delete for everyone")
            palette.windowText: page.theme.fg
        }
    }

    // Emoji to react with, as the chat allows for this message.
    Popup {
        id: reactionPicker

        property real messageId: 0
        property var emojis: null

        function openFor(id, anchorItem) {
            messageId = id;
            emojis = null;
            messages.loadReactions(id);
            const p = anchorItem.mapToItem(page, 0, 0);
            x = Math.max(8, Math.min(page.width - width - 8, p.x - width / 2 + anchorItem.width / 2));
            y = p.y - height - 6 < header.height ? p.y + anchorItem.height + 6 : p.y - height - 6;
            open();
        }

        width: 8 * 40 + 16
        height: Math.max(56, grid.implicitHeight + 16)
        padding: 8
        modal: false
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        background: Rectangle {
            radius: 16
            color: page.theme.surface
            border.width: 1
            border.color: page.theme.surfaceHover
        }

        Connections {
            target: messages
            function onReactionsAvailable(messageId, emojis) {
                if (messageId === reactionPicker.messageId)
                    reactionPicker.emojis = JSON.parse(emojis);
            }
        }

        BusyIndicator {
            anchors.centerIn: parent
            width: 28
            height: 28
            visible: reactionPicker.emojis === null
            running: visible
        }
        Text {
            anchors.centerIn: parent
            visible: reactionPicker.emojis !== null && reactionPicker.emojis.length === 0
            color: page.theme.muted
            font.pixelSize: 13
            text: qsTr("No reactions available here")
        }
        Grid {
            id: grid

            columns: 8

            Repeater {
                model: reactionPicker.emojis || []

                AbstractButton {
                    id: emojiButton

                    required property var modelData

                    width: 40
                    height: 40
                    hoverEnabled: true
                    onClicked: {
                        messages.react(reactionPicker.messageId, modelData.emoji, modelData.customId);
                        reactionPicker.close();
                    }
                    contentItem: Item {
                        EmojiView {
                            anchors.centerIn: parent
                            size: emojiButton.hovered ? 30 : 26
                            emoji: emojiButton.modelData.emoji
                            customId: emojiButton.modelData.customId
                        }
                    }
                    background: Rectangle {
                        radius: 20
                        color: emojiButton.hovered ? page.theme.surfaceHover : "transparent"
                    }
                }
            }
        }
    }

    // A link whose text does not show where it goes: say where before opening.
    Dialog {
        id: linkConfirm

        property string address: ""

        // The middle of the window, not of the chat pane.
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(400, page.width - 40)
        modal: true
        title: qsTr("Open this link?")
        standardButtons: Dialog.Cancel | Dialog.Open
        // Qt's own button names come untranslated: ours instead.
        onAboutToShow: {
            standardButton(Dialog.Open).text = qsTr("Open");
            standardButton(Dialog.Cancel).text = qsTr("Cancel");
        }
        palette.window: page.theme.surface
        palette.windowText: page.theme.fg
        palette.text: page.theme.fg
        palette.button: page.theme.surfaceHover
        palette.buttonText: page.theme.fg
        palette.highlight: page.theme.accent
        background: Rectangle {
            radius: 14
            color: page.theme.surface
        }
        onAccepted: page.linkActivated(address)

        Label {
            width: parent.width
            wrapMode: Text.WrapAnywhere
            color: page.theme.muted
            text: linkConfirm.address
        }
    }

    // The picker: emoji go into the field, a sticker or GIF is sent at once.
    Popup {
        id: picker

        // "emoji", or a picker tab id as a string (0 recent, -1 GIFs, a set).
        property string tab: "emoji"
        readonly property var tabs: messages.pickerTabs !== "" ? JSON.parse(messages.pickerTabs) : []
        readonly property var items: messages.pickerItems !== "" ? JSON.parse(messages.pickerItems) : []
        readonly property bool gifs: tab === "-1"
        // The items as a ListModel: a downloaded file changes one cell's fields
        // instead of rebuilding every cell (which would restart the animations).
        onItemsChanged: {
            const list = items;
            const same = pickerModel.count === list.length
                && list.every((it, i) => pickerModel.get(i).fileId === it.fileId);
            if (!same) {
                pickerModel.clear();
                for (const it of list)
                    pickerModel.append(it);
                return;
            }
            list.forEach((it, i) => {
                const row = pickerModel.get(i);
                for (const key of ["filePath", "imagePath", "outline", "preview"])
                    if (row[key] !== it[key])
                        pickerModel.setProperty(i, key, it[key]);
            });
        }

        ListModel { id: pickerModel }
        // Common emoji, as Telegram's first page has them.
        readonly property var emoji: ("😀 😃 😄 😁 😆 😅 😂 🤣 😊 😇 🙂 🙃 😉 😌 😍 🥰 😘 😗 😙 😚 😋 😛 😝 😜 🤪 🤨 🧐 🤓 😎 🥳 😏 😒 😞 😔 😟 😕 🙁 😣 😖 😫 😩 🥺 😢 😭 😤 😠 😡 🤬 🤯 😳 🥵 🥶 😱 😨 😰 😥 😓 🤗 🤔 🤭 🤫 🤥 😶 😐 😑 😬 🙄 😯 😦 😧 😮 😲 🥱 😴 🤤 😪 😵 🤐 🥴 🤢 🤮 🤧 😷 🤒 🤕 🤑 🤠 😈 👿 👻 💀 ☠️ 👽 🤖 💩 😺 😸 😹 😻 😼 😽 🙀 😿 😾 "
                                   + "👍 👎 👌 🤌 ✌️ 🤞 🤟 🤘 🤙 👈 👉 👆 👇 ☝️ ✋ 🤚 🖐 🖖 👋 🤝 🙏 👏 🙌 👐 🤲 💪 🫶 ✍️ 💅 👀 🧠 "
                                   + "❤️ 🧡 💛 💚 💙 💜 🖤 🤍 🤎 💔 ❣️ 💕 💞 💓 💗 💖 💘 💝 💯 💢 💥 💫 💦 💨 🔥 ✨ 🌟 ⭐ ⚡ 🎉 🎊 🎁 🏆 🥇 ⚽ 🏀 🎮 🎧 🎵 🎶 "
                                   + "☀️ 🌙 🌈 ☁️ ❄️ ☃️ 🌊 🌸 🌹 🌻 🌲 🍀 🍁 🍎 🍌 🍉 🍓 🍒 🍑 🍕 🍔 🍟 🌭 🍿 🍩 🍪 🎂 🍰 ☕ 🍵 🍺 🍻 🥂 🍷 🍸 "
                                   + "🐶 🐱 🐭 🐹 🐰 🦊 🐻 🐼 🐨 🐯 🦁 🐮 🐷 🐸 🐵 🙈 🙉 🙊 🐔 🐧 🐦 🦆 🦉 🐴 🦄 🐝 🦋 🐌 🐞 🐢 🐍 🐙 🐬 🐳 🦈 "
                                   + "🚗 🚕 🚌 🚓 🚑 🚒 🚲 🛴 ✈️ 🚀 🛸 🚢 ⏰ ⌛ 📱 💻 ⌨️ 🖥 📷 📺 💡 🔑 🔒 💰 💳 📌 📎 ✏️ 📝 📅 📈 📉 ✅ ❌ ❓ ❗ ⚠️ 🇺🇦").split(" ").filter(e => e !== "")

        function choose(tabId) {
            tab = tabId;
            if (tabId !== "emoji")
                messages.showPickerTab(tabId);
        }

        parent: Overlay.overlay
        x: Math.min(parent.width - width - 12, page.mapToItem(parent, page.width, 0).x - width - 12)
        y: page.mapToItem(parent, 0, composer.y).y - height - 6
        width: 360
        height: 400
        padding: 0
        onOpened: if (tabs.length === 0) messages.showPickerTab("0")

        background: Rectangle {
            radius: 14
            color: page.theme.surface
            border.width: 1
            border.color: page.theme.surfaceHover
        }

        GridView {
            id: pickerGrid

            anchors { left: parent.left; right: parent.right; top: parent.top; bottom: pickerTabs.top; margins: 8 }
            clip: true
            cellWidth: picker.tab === "emoji" ? width / 8 : picker.gifs ? width / 3 : width / 5
            cellHeight: picker.tab === "emoji" ? cellWidth : picker.gifs ? cellWidth * 0.75 : cellWidth
            model: picker.tab === "emoji" ? picker.emoji : pickerModel
            ScrollBar.vertical: ScrollBar {}

            delegate: ItemDelegate {
                id: cell

                // An emoji string (from the array), or a sticker or GIF (ListModel row).
                required property var model
                readonly property bool isEmoji: picker.tab === "emoji"
                readonly property var modelData: isEmoji ? model.modelData : model

                width: pickerGrid.cellWidth
                height: pickerGrid.cellHeight
                padding: 3
                onClicked: {
                    if (isEmoji) {
                        input.insert(input.cursorPosition, modelData);
                        return;
                    }
                    const replyId = page.replyTo !== null ? page.replyTo.id : 0;
                    if (picker.gifs)
                        messages.sendGif(modelData.fileId, modelData.width, modelData.height, modelData.duration, replyId);
                    else
                        messages.sendSticker(modelData.fileId, modelData.width, modelData.height, modelData.emoji, replyId);
                    page.replyTo = null;
                    picker.close();
                    list.positionViewAtBeginning();
                }

                background: Rectangle {
                    radius: 8
                    color: cell.hovered ? page.theme.surfaceHover : "transparent"
                }
                contentItem: Item {
                    Text {
                        anchors.centerIn: parent
                        visible: cell.isEmoji
                        font.pixelSize: 24
                        text: cell.isEmoji ? cell.modelData : ""
                    }
                    Loader {
                        anchors.fill: parent
                        active: !cell.isEmoji

                        sourceComponent: PickerSticker {
                            item: cell.modelData
                            theme: page.theme
                            chat: messages
                            crop: picker.gifs
                            active: picker.opened
                        }
                    }
                }
            }
        }
        Text {
            anchors.centerIn: pickerGrid
            visible: picker.tab !== "emoji" && pickerGrid.count === 0
            color: page.theme.muted
            font.pixelSize: 13
            text: picker.gifs ? qsTr("No saved GIFs") : picker.tab === "0" ? qsTr("No recent stickers") : qsTr("Loading…")
        }

        // Tabs: emoji, recent, GIFs, then each sticker set.
        ListView {
            id: pickerTabs

            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 6 }
            height: 40
            orientation: ListView.Horizontal
            clip: true
            spacing: 2
            model: [{ id: "emoji" }].concat(picker.tabs.map(t => ({ id: String(t.id), title: t.title, imageId: t.imageId, imagePath: t.imagePath })))

            delegate: ToolButton {
                id: tabButton

                required property var modelData

                width: 40
                height: 40
                Accessible.name: modelData.id === "emoji" ? qsTr("Emoji") : modelData.id === "0" ? qsTr("Recent stickers")
                                 : modelData.id === "-1" ? qsTr("GIFs") : modelData.title
                ToolTip.visible: hovered
                ToolTip.text: Accessible.name
                onClicked: picker.choose(modelData.id)
                Component.onCompleted: if (modelData.imagePath === "" && (modelData.imageId || 0) !== 0) messages.download(modelData.imageId)

                background: Rectangle {
                    radius: 10
                    color: picker.tab === tabButton.modelData.id ? page.theme.surfaceHover : "transparent"
                }
                contentItem: Item {
                    Icon {
                        anchors.centerIn: parent
                        visible: tabButton.modelData.id === "emoji" || tabButton.modelData.id === "0"
                        name: tabButton.modelData.id === "emoji" ? "smile" : "clock"
                        color: picker.tab === tabButton.modelData.id ? page.theme.accent : page.theme.muted
                    }
                    Text {
                        anchors.centerIn: parent
                        visible: tabButton.modelData.id === "-1"
                        color: picker.tab === "-1" ? page.theme.accent : page.theme.muted
                        font.pixelSize: 12
                        font.weight: Font.Bold
                        text: "GIF"
                    }
                    Image {
                        anchors.fill: parent
                        anchors.margins: 6
                        visible: !["emoji", "0", "-1"].includes(tabButton.modelData.id)
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true
                        sourceSize.width: 64
                        source: (tabButton.modelData.imagePath || "") !== "" ? "file://" + tabButton.modelData.imagePath : ""
                    }
                }
            }
        }
    }

    MediaViewer {
        id: viewer

        anchors.fill: parent
        z: 10
        theme: page.theme
    }
}
