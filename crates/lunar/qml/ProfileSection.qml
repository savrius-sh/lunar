import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs

// "My Profile": photo, name, phone, username and bio of the logged-in account.
// Text can be selected and copied; "Edit" changes the name, bio, username and photo.
Item {
    id: sectionView

    property var client
    property var theme

    readonly property var profile: client.profile !== "" ? JSON.parse(client.profile) : null
    readonly property string name: profile ? (profile.firstName + " " + profile.lastName).trim() : ""

    property bool editing: false
    property bool saving: false
    property string error: ""

    Component.onCompleted: client.loadProfile()

    function startEditing() {
        firstField.text = profile.firstName;
        lastField.text = profile.lastName;
        bioField.text = profile.bio;
        usernameField.text = profile.username;
        error = "";
        editing = true;
    }

    Connections {
        target: sectionView.client
        function onProfileChanged() {
            if (sectionView.saving) {
                sectionView.saving = false;
                sectionView.editing = false;
            }
        }
        function onProfileFailed(code) {
            sectionView.saving = false;
            sectionView.error = sectionView.theme.errorMessage(code);
        }
    }

    FileDialog {
        id: photoDialog

        title: qsTr("Choose a profile photo")
        nameFilters: [qsTr("Images (*.jpg *.jpeg *.png *.webp)")]
        onAccepted: sectionView.client.setProfilePhoto(selectedFile)
    }

    // A text field in the edit form, with its name above it.
    component EditField: Column {
        property alias text: field.text
        property alias label: fieldLabel.text
        property alias maximumLength: field.maximumLength

        x: 20
        width: parent.width - 40
        spacing: 4

        Text {
            id: fieldLabel

            color: sectionView.theme.muted
            font.pixelSize: 12
        }
        TextField {
            id: field

            width: parent.width
            color: sectionView.theme.fg
            selectionColor: sectionView.theme.accent
            selectedTextColor: sectionView.theme.accentText
            font.pixelSize: 15
            leftPadding: 12
            background: Rectangle {
                radius: 10
                implicitHeight: 40
                color: sectionView.theme.surface
                border.width: 1
                border.color: field.activeFocus ? sectionView.theme.accent : "transparent"
            }
        }
    }

    // Small text button: "Edit", "Set photo"...
    component LinkButton: Text {
        id: link

        signal clicked()

        color: danger ? sectionView.theme.danger : sectionView.theme.accent
        font.pixelSize: 14
        property bool danger: false

        TapHandler { onTapped: link.clicked() }
        HoverHandler { cursorShape: Qt.PointingHandCursor }
    }

    BusyIndicator {
        anchors.centerIn: parent
        running: sectionView.profile === null
        visible: running
    }

    // One fact: the value (selectable) and what it is.
    component InfoRow: Item {
        id: info

        property string iconName
        property string value
        property string caption

        visible: value !== "" && !sectionView.editing
        width: parent ? parent.width : 0
        implicitHeight: visible ? column.implicitHeight + 20 : 0

        Icon {
            id: infoIcon

            x: 20
            y: 12
            name: info.iconName
            color: sectionView.theme.muted
        }
        Column {
            id: column

            anchors { left: infoIcon.right; leftMargin: 16; right: parent.right; rightMargin: 20; top: parent.top; topMargin: 10 }
            spacing: 2

            TextEdit {
                width: parent.width
                readOnly: true
                selectByMouse: true
                wrapMode: Text.Wrap
                color: sectionView.theme.fg
                selectionColor: sectionView.theme.accent
                selectedTextColor: sectionView.theme.accentText
                font.pixelSize: 15
                text: info.value
            }
            Text {
                color: sectionView.theme.muted
                font.pixelSize: 12
                text: info.caption
            }
        }
    }

    Flickable {
        anchors.fill: parent
        visible: sectionView.profile !== null
        contentHeight: content.implicitHeight + 24
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.vertical: ScrollBar {}

        Column {
            id: content

            width: parent.width
            spacing: 4

            Item { width: 1; height: 16 }

            LiveAvatar {
                anchors.horizontalCenter: parent.horizontalCenter
                width: 112
                height: 112
                client: sectionView.client
                title: sectionView.name
                colorKey: sectionView.profile ? sectionView.profile.userId : 0
                avatar: sectionView.profile ? sectionView.profile.avatar : ({})
            }
            Item { width: 1; height: 8 }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.min(implicitWidth, parent.width - 40)
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                color: sectionView.theme.fg
                font.pixelSize: 20
                font.weight: Font.DemiBold
                text: sectionView.name
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                visible: !sectionView.editing
                color: sectionView.theme.accent
                font.pixelSize: 13
                text: qsTr("online")
            }
            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: 20
                topPadding: 8

                LinkButton {
                    visible: !sectionView.editing
                    text: qsTr("Edit profile")
                    onClicked: sectionView.startEditing()
                }
                LinkButton {
                    visible: sectionView.editing
                    text: qsTr("Set photo")
                    onClicked: photoDialog.open()
                }
                LinkButton {
                    visible: sectionView.editing && sectionView.profile !== null && sectionView.profile.avatar.id !== 0
                    danger: true
                    text: qsTr("Remove photo")
                    onClicked: sectionView.client.deleteProfilePhoto()
                }
            }
            Item { width: 1; height: 16 }
            Rectangle {
                width: parent.width
                height: 1
                color: sectionView.theme.surface
            }

            // The edit form.
            Column {
                visible: sectionView.editing
                width: parent.width
                spacing: 12
                topPadding: 16

                EditField {
                    id: firstField

                    label: qsTr("First name")
                    maximumLength: 64
                }
                EditField {
                    id: lastField

                    label: qsTr("Last name")
                    maximumLength: 64
                }
                EditField {
                    id: bioField

                    label: qsTr("Bio")
                    maximumLength: 140
                }
                EditField {
                    id: usernameField

                    label: qsTr("Username")
                    maximumLength: 33
                }
                Text {
                    x: 20
                    width: parent.width - 40
                    wrapMode: Text.Wrap
                    color: sectionView.theme.muted
                    font.pixelSize: 12
                    text: qsTr("People can find you by the username and write to you without knowing your number. Leave it empty to have none.")
                }
                Text {
                    x: 20
                    width: parent.width - 40
                    visible: sectionView.error !== ""
                    wrapMode: Text.Wrap
                    color: sectionView.theme.danger
                    font.pixelSize: 13
                    text: sectionView.error
                }
                Row {
                    x: 20
                    spacing: 24

                    LinkButton {
                        text: sectionView.saving ? qsTr("Saving…") : qsTr("Save")
                        font.weight: Font.DemiBold
                        onClicked: {
                            if (sectionView.saving)
                                return;
                            if (firstField.text.trim() === "") {
                                sectionView.error = qsTr("Enter a first name");
                                return;
                            }
                            sectionView.error = "";
                            sectionView.saving = true;
                            sectionView.client.saveProfile(firstField.text, lastField.text, bioField.text, usernameField.text);
                        }
                    }
                    LinkButton {
                        color: sectionView.theme.muted
                        text: qsTr("Cancel")
                        onClicked: sectionView.editing = false
                    }
                }
            }

            InfoRow {
                iconName: "calls"
                value: sectionView.profile && sectionView.profile.phone !== "" ? "+" + sectionView.profile.phone : ""
                caption: qsTr("Phone")
            }
            InfoRow {
                iconName: "profile"
                value: sectionView.profile && sectionView.profile.username !== "" ? "@" + sectionView.profile.username : ""
                caption: qsTr("Username")
            }
            InfoRow {
                iconName: "file"
                value: sectionView.profile ? sectionView.profile.bio : ""
                caption: qsTr("Bio")
            }
        }
    }
}
