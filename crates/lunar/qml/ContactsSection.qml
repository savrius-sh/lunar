import QtQuick
import QtQuick.Controls

// "Contacts": the account's contacts by name, with when they were last seen and a
// search box. Clicking one opens the private chat with them; right click removes
// one. "+" adds a contact by phone number.
Item {
    id: sectionView

    property var client
    property var theme

    readonly property var contacts: client.contacts !== "" ? JSON.parse(client.contacts) : null
    readonly property var shown: {
        if (!contacts)
            return [];
        const query = search.text.trim().toLowerCase();
        if (query === "")
            return contacts;
        return contacts.filter(c => c.name.toLowerCase().includes(query) || c.username.toLowerCase().includes(query));
    }

    // "online", "last seen today at 14:05", "last seen recently"...
    function presenceText(contact) {
        switch (contact.presence) {
        case "online":
            return qsTr("online");
        case "offline": {
            const seen = new Date(contact.lastSeen * 1000);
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

    Component.onCompleted: client.loadContacts()

    TextField {
        id: search

        anchors { left: parent.left; right: addButton.left; top: parent.top; margins: 12 }
        placeholderText: qsTr("Search")
        placeholderTextColor: sectionView.theme.muted
        color: sectionView.theme.fg
        selectionColor: sectionView.theme.accent
        selectedTextColor: sectionView.theme.accentText
        font.pixelSize: 14
        leftPadding: 14
        background: Rectangle {
            radius: 18
            implicitHeight: 36
            color: sectionView.theme.surface
            border.width: 1
            border.color: search.activeFocus ? sectionView.theme.accent : "transparent"
        }
    }

    ToolButton {
        id: addButton

        anchors { right: parent.right; rightMargin: 8; verticalCenter: search.verticalCenter }
        width: 36
        height: 36
        Accessible.name: qsTr("Add contact")
        ToolTip.visible: hovered
        ToolTip.text: qsTr("Add contact")
        onClicked: addForm.openForm()

        contentItem: Item {
            Icon {
                anchors.centerIn: parent
                name: "plus"
                color: sectionView.theme.accent
            }
        }
        background: Rectangle {
            radius: 18
            color: addButton.hovered ? sectionView.theme.surfaceHover : "transparent"
        }
    }

    ListView {
        id: list

        anchors { left: parent.left; right: parent.right; top: search.bottom; topMargin: 8; bottom: parent.bottom }
        clip: true
        model: sectionView.shown
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}

        delegate: ItemDelegate {
            id: row

            required property var modelData

            width: ListView.view.width
            height: 64
            onClicked: sectionView.client.openUserChat(row.modelData.userId)

            TapHandler {
                acceptedButtons: Qt.RightButton
                onTapped: {
                    contactMenu.userId = row.modelData.userId;
                    contactMenu.popup();
                }
            }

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
                    title: row.modelData.name
                    colorKey: row.modelData.userId
                    avatar: row.modelData.avatar
                }
                Column {
                    anchors { left: avatar.right; leftMargin: 12; right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
                    spacing: 2

                    Text {
                        width: parent.width
                        elide: Text.ElideRight
                        color: sectionView.theme.fg
                        font.pixelSize: 15
                        font.weight: Font.DemiBold
                        text: row.modelData.name
                    }
                    Text {
                        width: parent.width
                        elide: Text.ElideRight
                        color: row.modelData.presence === "online" ? sectionView.theme.accent : sectionView.theme.muted
                        font.pixelSize: 13
                        text: sectionView.presenceText(row.modelData)
                    }
                }
            }
        }

        Text {
            anchors.centerIn: parent
            visible: sectionView.contacts !== null && list.count === 0
            color: sectionView.theme.muted
            text: search.text !== "" ? qsTr("Nobody found") : qsTr("No contacts yet")
        }
        BusyIndicator {
            anchors.centerIn: parent
            running: sectionView.contacts === null
            visible: running
        }
    }

    Menu {
        id: contactMenu

        property real userId: 0

        palette.window: sectionView.theme.surface
        palette.windowText: sectionView.theme.fg
        palette.text: sectionView.theme.fg
        palette.buttonText: sectionView.theme.danger
        palette.highlight: sectionView.theme.surfaceHover
        palette.highlightedText: sectionView.theme.danger
        palette.light: sectionView.theme.surfaceHover
        palette.mid: sectionView.theme.surfaceHover
        background: Rectangle {
            implicitWidth: 200
            radius: 12
            color: sectionView.theme.surface
            border.width: 1
            border.color: sectionView.theme.surfaceHover
        }

        MenuItem {
            text: qsTr("Remove contact")
            onTriggered: sectionView.client.removeContact(contactMenu.userId)
        }
    }

    // Phone number and name of a new contact.
    Popup {
        id: addForm

        property bool waiting: false
        property string error: ""

        function openForm() {
            phoneField.text = "";
            firstField.text = "";
            lastField.text = "";
            error = "";
            waiting = false;
            open();
            phoneField.forceActiveFocus();
        }

        anchors.centerIn: parent
        width: Math.min(340, sectionView.width - 40)
        modal: true
        padding: 20
        background: Rectangle {
            radius: 14
            color: sectionView.theme.surface
        }

        Connections {
            target: sectionView.client
            function onContactsChanged() {
                if (addForm.waiting)
                    addForm.close();
            }
            function onContactFailed(code) {
                addForm.waiting = false;
                addForm.error = sectionView.theme.errorMessage(code);
            }
        }

        component FormField: TextField {
            width: parent.width
            color: sectionView.theme.fg
            placeholderTextColor: sectionView.theme.muted
            selectionColor: sectionView.theme.accent
            selectedTextColor: sectionView.theme.accentText
            font.pixelSize: 15
            leftPadding: 12
            background: Rectangle {
                radius: 10
                implicitHeight: 40
                color: sectionView.theme.bg
            }
        }

        contentItem: Column {
            spacing: 10

            Text {
                color: sectionView.theme.fg
                font.pixelSize: 17
                font.weight: Font.DemiBold
                text: qsTr("New contact")
            }
            FormField {
                id: phoneField

                placeholderText: qsTr("Phone number")
                inputMethodHints: Qt.ImhDialableCharactersOnly
            }
            FormField {
                id: firstField

                placeholderText: qsTr("First name")
            }
            FormField {
                id: lastField

                placeholderText: qsTr("Last name (optional)")
            }
            Text {
                width: parent.width
                visible: addForm.error !== ""
                wrapMode: Text.Wrap
                color: sectionView.theme.danger
                font.pixelSize: 13
                text: addForm.error
            }
            Row {
                anchors.right: parent.right
                spacing: 8

                Button {
                    flat: true
                    text: qsTr("Cancel")
                    onClicked: addForm.close()
                    palette.buttonText: sectionView.theme.muted
                }
                Button {
                    flat: true
                    enabled: !addForm.waiting && phoneField.text.trim() !== "" && firstField.text.trim() !== ""
                    text: addForm.waiting ? qsTr("Adding…") : qsTr("Add")
                    palette.buttonText: sectionView.theme.accent
                    onClicked: {
                        addForm.error = "";
                        addForm.waiting = true;
                        sectionView.client.addContact(phoneField.text, firstField.text, lastField.text);
                    }
                }
            }
        }
    }
}
