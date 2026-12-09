import QtQuick
import QtQuick.Controls
import Qt.labs.platform as Platform

import lunar

// The window, the Telegram client and the tray icon: the part that stays while
// App.qml (the whole UI) is loaded, or reloaded when QML is edited live
// (LUNAR_QML_DIR).
//
// Closing the window only hides it while "run in background" is on (App.qml's
// settings): Lunar stays in the tray and keeps notifying. Launched with --hidden
// (at login) it starts there too.
ApplicationWindow {
    id: window

    // Logged in and allowed to: closing hides instead of quitting.
    readonly property bool keepRunning: tg.authState === "ready" && (!app.item || app.item.runInBackground)
    // "Quit" from the tray. Qt quits by closing every window first and gives up
    // if one refuses, so the window must not hide itself then.
    property bool quitting: false

    function showWindow() {
        window.show();
        window.raise();
        window.requestActivate();
    }

    width: 1000
    height: 720
    minimumWidth: 320
    minimumHeight: 480
    visible: !desktop.startHidden
    title: "Lunar"
    onClosing: close => {
        if (window.keepRunning && !window.quitting) {
            close.accepted = false;
            window.hide();
        }
    }
    color: app.item ? app.item.bg : "#05050f"

    TgClient {
        id: tg
        Component.onCompleted: start()
    }

    Desktop {
        id: desktop

        // Lunar was launched again: bring this window back instead.
        onShowRequested: window.showWindow()
    }

    Platform.SystemTrayIcon {
        id: tray

        visible: true
        icon.source: tg.unreadCount > 0 ? "qrc:/lunar/icons/lunar-unread.svg" : "qrc:/lunar/icons/lunar.svg"
        tooltip: tg.unreadCount > 0 ? qsTr("Lunar: %n unread message(s)", "", tg.unreadCount) : "Lunar"

        // A click shows the window, or hides it if it is already in front.
        onActivated: reason => {
            if (reason === Platform.SystemTrayIcon.Context)
                return;
            if (window.visible && window.active)
                window.hide();
            else
                window.showWindow();
        }

        menu: Platform.Menu {
            Platform.MenuItem {
                text: window.visible ? qsTr("Hide Lunar") : qsTr("Open Lunar")
                onTriggered: window.visible ? window.hide() : window.showWindow()
            }
            Platform.MenuSeparator {}
            Platform.MenuItem {
                text: qsTr("Quit")
                onTriggered: {
                    window.quitting = true;
                    Qt.quit();
                }
            }
        }
    }

    QmlReloader {
        id: reloader
        Component.onCompleted: start()
    }

    Loader {
        id: app

        function load() {
            if (reloader.appUrl === "")
                app.source = "";
            else
                app.setSource(reloader.appUrl, { client: tg });
        }

        anchors.fill: parent
        focus: true
        Component.onCompleted: load()

        Connections {
            target: reloader
            function onAppUrlChanged() { app.load(); }
        }
    }
}
