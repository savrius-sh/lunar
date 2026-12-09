import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// Burger menu sliding in from the left: sections, night mode, language, and the
// client's name and version at the bottom.
Drawer {
    id: sideMenu

    property var theme
    // Language codes to offer, e.g. ["en", "uk"].
    property var languages: ["en"]

    signal saved()
    signal sectionChosen(string name)

    edge: Qt.LeftEdge
    width: Math.min(300, parent ? parent.width * 0.85 : 300)

    background: Rectangle {
        color: sideMenu.theme.bg
        Rectangle {
            anchors { right: parent.right; top: parent.top; bottom: parent.bottom }
            width: 1
            color: sideMenu.theme.surface
        }
    }
    Overlay.modal: Rectangle { color: "#80000000" }

    component MenuRow: ItemDelegate {
        id: row

        property string iconName

        Layout.fillWidth: true
        height: 48
        leftPadding: 20

        contentItem: Row {
            spacing: 16
            Icon {
                anchors.verticalCenter: parent.verticalCenter
                name: row.iconName
                color: sideMenu.theme.muted
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                color: sideMenu.theme.fg
                font.pixelSize: 15
                text: row.text
            }
        }
        background: Rectangle {
            color: row.hovered ? sideMenu.theme.surfaceHover : "transparent"
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Icon {
            Layout.leftMargin: 18
            Layout.topMargin: 20
            Layout.bottomMargin: 16
            Layout.preferredWidth: 40
            Layout.preferredHeight: 40
            name: "moon"
            color: sideMenu.theme.accent
            strokeWidth: 1.5
        }

        MenuRow {
            iconName: "profile"
            text: qsTr("My Profile")
            onClicked: { sideMenu.close(); sideMenu.sectionChosen("profile"); }
        }
        MenuRow {
            iconName: "saved"
            text: qsTr("Saved Messages")
            onClicked: { sideMenu.close(); sideMenu.saved(); }
        }
        MenuRow {
            iconName: "contacts"
            text: qsTr("Contacts")
            onClicked: { sideMenu.close(); sideMenu.sectionChosen("contacts"); }
        }
        MenuRow {
            iconName: "calls"
            text: qsTr("Calls")
            onClicked: { sideMenu.close(); sideMenu.sectionChosen("calls"); }
        }
        MenuRow {
            iconName: "settings"
            text: qsTr("Settings")
            onClicked: { sideMenu.close(); sideMenu.sectionChosen("settings"); }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.topMargin: 8
            Layout.bottomMargin: 8
            height: 1
            color: sideMenu.theme.surface
        }

        // Night mode: the whole row toggles, the switch shows the state.
        ToggleRow {
            Layout.fillWidth: true
            theme: sideMenu.theme
            iconName: "moon"
            text: qsTr("Night Mode")
            on: sideMenu.theme.dark
            onFlipped: sideMenu.theme.dark = !sideMenu.theme.dark
        }

        // Every language the build has a translation for (i18n/*.ts), each named
        // in its own language so anyone can find theirs.
        ItemDelegate {
            id: languageRow

            function languageName(code) {
                // Qt calls "en" "American English"; the source language is just English.
                if (code === "en")
                    return "English";
                const name = Qt.locale(code).nativeLanguageName;
                return name.charAt(0).toUpperCase() + name.slice(1);
            }

            Layout.fillWidth: true
            height: 48
            leftPadding: 20
            rightPadding: 20
            onClicked: languageMenu.open()

            contentItem: RowLayout {
                spacing: 16
                Icon {
                    name: "language"
                    color: sideMenu.theme.muted
                }
                Text {
                    Layout.fillWidth: true
                    color: sideMenu.theme.fg
                    font.pixelSize: 15
                    text: qsTr("Language")
                }
                Text {
                    color: sideMenu.theme.muted
                    font.pixelSize: 14
                    text: languageRow.languageName(Qt.uiLanguage)
                }
            }
            background: Rectangle {
                color: languageRow.hovered ? sideMenu.theme.surfaceHover : "transparent"
            }

            Menu {
                id: languageMenu

                x: languageRow.width - width - 12
                y: languageRow.height

                background: Rectangle {
                    implicitWidth: 200
                    radius: 10
                    color: sideMenu.theme.surface
                }

                Repeater {
                    model: sideMenu.languages

                    MenuItem {
                        id: languageItem

                        required property string modelData

                        text: languageRow.languageName(modelData)
                        onTriggered: sideMenu.theme.setLanguage(modelData)

                        contentItem: Text {
                            leftPadding: 8
                            text: languageItem.text
                            color: Qt.uiLanguage === languageItem.modelData ? sideMenu.theme.accent : sideMenu.theme.fg
                            font.pixelSize: 14
                            font.weight: Qt.uiLanguage === languageItem.modelData ? Font.DemiBold : Font.Normal
                            verticalAlignment: Text.AlignVCenter
                        }
                        background: Rectangle {
                            implicitHeight: 36
                            radius: 8
                            color: languageItem.highlighted ? sideMenu.theme.surfaceHover : "transparent"
                        }
                    }
                }
            }
        }

        Item { Layout.fillHeight: true }

        Text {
            Layout.leftMargin: 20
            Layout.bottomMargin: 18
            color: sideMenu.theme.muted
            font.pixelSize: 12
            text: Qt.application.name + " " + Qt.application.version
        }
    }
}
