import QtQuick
import QtQuick.Controls

// "Calls": the call log (incoming, outgoing, missed; voice or video, how long),
// newest first. Clicking one opens the chat with that person. Lunar cannot make
// calls itself yet; a note at the bottom says so.
Item {
    id: sectionView

    property var client
    property var theme

    readonly property var calls: client.calls !== "" ? JSON.parse(client.calls) : null

    signal chatRequested(real chatId, string title, string avatarPath, string avatarMini)

    function formatDate(unix) {
        const date = new Date(unix * 1000);
        const today = new Date();
        if (date.toDateString() === today.toDateString())
            return date.toLocaleTimeString(Qt.locale(), "HH:mm");
        return date.toLocaleDateString(Qt.locale(), "dd.MM.yy");
    }
    function formatDuration(seconds) {
        const m = Math.floor(seconds / 60);
        const s = seconds % 60;
        return m >= 60 ? Math.floor(m / 60) + ":" + String(m % 60).padStart(2, "0") + ":" + String(s).padStart(2, "0")
                       : m + ":" + String(s).padStart(2, "0");
    }
    function describe(call) {
        let what;
        if (call.missed)
            what = call.outgoing ? qsTr("Cancelled call") : qsTr("Missed call");
        else if (call.video)
            what = call.outgoing ? qsTr("Outgoing video call") : qsTr("Incoming video call");
        else
            what = call.outgoing ? qsTr("Outgoing call") : qsTr("Incoming call");
        return call.duration > 0 ? what + " · " + formatDuration(call.duration) : what;
    }

    Component.onCompleted: client.loadCalls()

    ListView {
        id: list

        anchors { left: parent.left; right: parent.right; top: parent.top; bottom: note.top }
        clip: true
        model: sectionView.calls || []
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}

        delegate: ItemDelegate {
            id: row

            required property var modelData

            width: ListView.view.width
            height: 64
            onClicked: sectionView.chatRequested(row.modelData.chatId, row.modelData.title,
                                             row.modelData.avatar.path, row.modelData.avatar.mini)

            background: Rectangle {
                color: row.hovered ? sectionView.theme.surfaceHover : "transparent"
            }
            contentItem: Item {
                LiveAvatar {
                    id: avatar

                    anchors { left: parent.left; leftMargin: 6; verticalCenter: parent.verticalCenter }
                    width: 44
                    height: 44
                    client: sectionView.client
                    title: row.modelData.title
                    colorKey: row.modelData.chatId
                    avatar: row.modelData.avatar
                }
                Text {
                    id: date

                    anchors { right: parent.right; rightMargin: 8; top: avatar.top; topMargin: 3 }
                    color: sectionView.theme.muted
                    font.pixelSize: 12
                    text: sectionView.formatDate(row.modelData.date)
                }
                Column {
                    anchors { left: avatar.right; leftMargin: 12; right: date.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                    spacing: 2

                    Text {
                        width: parent.width
                        elide: Text.ElideRight
                        color: row.modelData.missed && !row.modelData.outgoing ? sectionView.theme.danger : sectionView.theme.fg
                        font.pixelSize: 15
                        font.weight: Font.DemiBold
                        text: row.modelData.title
                    }
                    Row {
                        spacing: 6

                        // Arrow out for our calls, in for theirs.
                        Icon {
                            anchors.verticalCenter: parent.verticalCenter
                            width: 14
                            height: 14
                            strokeWidth: 2
                            name: row.modelData.outgoing ? "callout" : "callin"
                            color: row.modelData.missed ? sectionView.theme.danger : sectionView.theme.accent
                        }
                        Text {
                            color: sectionView.theme.muted
                            font.pixelSize: 13
                            text: sectionView.describe(row.modelData)
                        }
                    }
                }
            }
        }

        Text {
            anchors.centerIn: parent
            visible: sectionView.calls !== null && list.count === 0
            color: sectionView.theme.muted
            text: qsTr("No calls yet")
        }
        BusyIndicator {
            anchors.centerIn: parent
            running: sectionView.calls === null
            visible: running
        }
    }

    Text {
        id: note

        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 16 }
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        color: sectionView.theme.muted
        font.pixelSize: 12
        text: qsTr("Lunar cannot make calls yet: call from the Telegram app on your phone.")
    }
}
