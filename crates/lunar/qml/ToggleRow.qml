import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// A row that is a switch: icon (optional), label, optional note below it, and
// the switch on the right. The whole row toggles; the owner flips the value.
//
//     ToggleRow { theme: app; iconName: "moon"; text: qsTr("Night Mode"); on: app.dark; onFlipped: app.dark = !app.dark }
ItemDelegate {
    id: toggle

    property var theme
    property string iconName
    // Smaller text under the label, e.g. what the setting does.
    property string note
    property bool on

    signal flipped()

    implicitHeight: Math.max(48, label.implicitHeight + 24)
    leftPadding: 20
    rightPadding: 20
    onClicked: flipped()
    Accessible.role: Accessible.CheckBox
    Accessible.checked: on

    contentItem: RowLayout {
        spacing: 16

        Icon {
            visible: toggle.iconName !== ""
            name: toggle.iconName
            color: toggle.theme.muted
        }
        Column {
            id: label

            Layout.fillWidth: true
            spacing: 2

            Text {
                width: parent.width
                color: toggle.theme.fg
                font.pixelSize: 15
                wrapMode: Text.Wrap
                text: toggle.text
            }
            Text {
                width: parent.width
                visible: toggle.note !== ""
                color: toggle.theme.muted
                font.pixelSize: 12
                wrapMode: Text.Wrap
                text: toggle.note
            }
        }
        Rectangle {
            Layout.preferredWidth: 40
            Layout.preferredHeight: 22
            radius: 11
            color: toggle.on ? toggle.theme.accent : "transparent"
            border.width: toggle.on ? 0 : 1.5
            border.color: toggle.theme.muted

            Rectangle {
                width: 16
                height: 16
                radius: 8
                y: 3
                x: toggle.on ? parent.width - width - 3 : 3
                color: toggle.on ? toggle.theme.accentText : toggle.theme.muted
                Behavior on x { NumberAnimation { duration: 120 } }
            }
        }
    }
    background: Rectangle {
        color: toggle.hovered ? toggle.theme.surfaceHover : "transparent"
    }
}
