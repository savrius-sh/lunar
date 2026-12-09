import QtQuick
import QtQuick.Controls

// A side menu section as a modal window over the chats: header with its name and
// a close button, then the section itself (ProfileSection, ContactsSection,
// CallsSection, SettingsSection). Esc or a click outside closes it.
//
//     SectionPage { section: "settings"; onClosed: ... }   // opens while section is set
Popup {
    id: page

    property var client
    property var theme
    // "settings", "contacts", "profile" or "calls"; "" closes the window.
    property string section: ""
    // For "info": whose profile (a user when infoUserId is set), and the open chat.
    property real infoChatId: 0
    property real infoUserId: 0
    property real openChatId: 0

    // The window was closed (Esc, outside click, close button): clear `section`.
    signal dismissed()
    // Contacts and calls open chats.
    signal chatRequested(real chatId, string title, string avatarPath, string avatarMini)

    readonly property string title: {
        switch (section) {
        case "settings": return qsTr("Settings");
        case "contacts": return qsTr("Contacts");
        case "profile": return qsTr("My Profile");
        case "calls": return qsTr("Calls");
        case "info": return qsTr("Info");
        default: return "";
        }
    }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(440, parent ? parent.width - 32 : 440)
    height: Math.min(700, parent ? parent.height - 48 : 700)
    padding: 0
    modal: true
    focus: true
    // Not a binding on `visible`: closing the popup itself would break it.
    onSectionChanged: section !== "" ? open() : close()
    // Esc goes back a page first (see the Shortcut below).
    closePolicy: Popup.CloseOnPressOutside
    onClosed: dismissed()

    Overlay.modal: Rectangle { color: "#99000000" }
    // A section with sub-pages (Settings) has `depth`, `pageTitle` and `back()`.
    readonly property var current: loader.item
    readonly property bool canGoBack: current !== null && current.depth !== undefined && current.depth > 1

    function goBack() {
        if (canGoBack)
            current.back();
        else
            close();
    }

    Shortcut {
        enabled: page.opened
        sequences: [StandardKey.Back, "Esc"]
        onActivated: page.goBack()
    }

    background: Rectangle {
        radius: 16
        color: page.theme.panel
        border.width: 1
        border.color: page.theme.surface
    }
    enter: Transition {
        NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 120 }
        NumberAnimation { property: "scale"; from: 0.96; to: 1; duration: 120 }
    }
    exit: Transition {
        NumberAnimation { property: "opacity"; from: 1; to: 0; duration: 100 }
    }

    contentItem: Item {
        clip: true

        Item {
            id: header

            anchors { left: parent.left; right: parent.right; top: parent.top }
            height: 56

            ToolButton {
                id: backButton

                anchors { left: parent.left; leftMargin: 8; verticalCenter: parent.verticalCenter }
                visible: page.canGoBack
                width: visible ? 40 : 0
                height: 40
                onClicked: page.goBack()
                Accessible.name: qsTr("Back")

                contentItem: Item {
                    Icon {
                        anchors.centerIn: parent
                        name: "back"
                        color: page.theme.muted
                        strokeWidth: 2
                    }
                }
                background: Rectangle {
                    radius: 20
                    color: backButton.hovered ? page.theme.surfaceHover : "transparent"
                }
            }
            Text {
                anchors { left: backButton.right; leftMargin: page.canGoBack ? 6 : 12; right: closeButton.left; verticalCenter: parent.verticalCenter }
                elide: Text.ElideRight
                color: page.theme.fg
                font.pixelSize: 17
                font.weight: Font.DemiBold
                text: page.canGoBack && page.current.pageTitle ? page.current.pageTitle : page.title
            }
            ToolButton {
                id: closeButton

                anchors { right: parent.right; rightMargin: 8; verticalCenter: parent.verticalCenter }
                width: 40
                height: 40
                onClicked: page.close()
                Accessible.name: qsTr("Close")

                contentItem: Item {
                    Icon {
                        anchors.centerIn: parent
                        width: 20
                        height: 20
                        name: "close"
                        color: page.theme.muted
                        strokeWidth: 2
                    }
                }
                background: Rectangle {
                    radius: 20
                    color: closeButton.hovered ? page.theme.surfaceHover : "transparent"
                }
            }
        }

        // A new section each time: it loads fresh data when it opens.
        Loader {
            id: loader

            anchors { left: parent.left; right: parent.right; top: header.bottom; bottom: parent.bottom }
            active: page.opened && page.section !== ""
            sourceComponent: {
                switch (page.section) {
                case "profile": return profile;
                case "contacts": return contacts;
                case "calls": return calls;
                case "settings": return settings;
                case "info": return info;
                default: return null;
                }
            }
        }
    }

    Component {
        id: profile
        ProfileSection { client: page.client; theme: page.theme }
    }
    Component {
        id: contacts
        ContactsSection { client: page.client; theme: page.theme }
    }
    Component {
        id: calls
        CallsSection {
            client: page.client
            theme: page.theme
            onChatRequested: (chatId, title, avatarPath, avatarMini) => page.chatRequested(chatId, title, avatarPath, avatarMini)
        }
    }
    Component {
        id: info
        ChatInfoSection {
            client: page.client
            theme: page.theme
            chatId: page.infoChatId
            userId: page.infoUserId
            openChatId: page.openChatId
            onChatRequested: (chatId, title, avatarPath, avatarMini) => page.chatRequested(chatId, title, avatarPath, avatarMini)
            onCloseRequested: page.close()
        }
    }
    Component {
        id: settings
        SettingsSection { client: page.client; theme: page.theme }
    }
}
