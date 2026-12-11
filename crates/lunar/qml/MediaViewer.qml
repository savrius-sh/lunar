import QtQuick
import QtQuick.Controls
import QtMultimedia

// Full-window view of a photo, or player for a video / GIF / video message.
// Click outside, the close button or Esc closes it. An album pages with the
// arrow keys or the buttons at the sides.
//
// Full screen (the button, F, or a double click on a video) moves the viewer
// over the whole window and makes the window full screen; Esc, F or the button
// again bring both back. There the controls and the pointer hide while the
// mouse rests.
Rectangle {
    id: viewer

    property var theme
    property string kind
    // A local file, or an http:// address to play a video while it downloads.
    property string path
    readonly property string url: path === "" ? "" : path.startsWith("http") ? path : "file://" + path

    readonly property bool isVideo: kind !== "photo"
    // An album: [{kind, path}] and which one is shown; empty for one picture.
    property var gallery: []
    property int galleryIndex: 0

    property bool fullScreen: false
    // Where the viewer lives when not full screen, and how the window was.
    property Item home: null
    property int windowWas: Window.Windowed
    // Controls are on screen: always, except in full screen while the mouse
    // rests away from them and a video plays.
    property bool controlsShown: true
    readonly property bool keepControls: !fullScreen || seekHover.hovered || toolsHover.hovered || seek.pressed
                                         || (isVideo && player.playbackState !== MediaPlayer.PlayingState)
    onKeepControlsChanged: poke()
    readonly property int margin: fullScreen ? 0 : 48

    function setFullScreen(on) {
        const window = Window.window;
        if (on === fullScreen || window === null)
            return;
        if (on) {
            home = parent;
            windowWas = window.visibility;
            parent = window.contentItem;
            window.visibility = Window.FullScreen;
        } else {
            parent = home;
            // Back to how it was; a window that was full screen already stays so.
            window.visibility = windowWas === Window.FullScreen ? Window.FullScreen
                              : windowWas === Window.Maximized ? Window.Maximized : Window.Windowed;
        }
        fullScreen = on;
        poke();
        forceActiveFocus();
    }
    // The mouse moved: show the controls, and hide them again after a while.
    function poke() {
        controlsShown = true;
        if (fullScreen)
            idle.restart();
    }

    function show(kind, path) {
        gallery = [];
        open(kind, path);
    }
    function showGallery(list, index) {
        gallery = list;
        galleryIndex = index;
        open(list[index].kind, list[index].path);
    }
    function step(by) {
        const next = galleryIndex + by;
        if (next < 0 || next >= gallery.length)
            return;
        player.stop();
        galleryIndex = next;
        open(gallery[next].kind, gallery[next].path);
    }
    function open(kind, path) {
        viewer.kind = kind;
        viewer.path = path;
        visible = true;
        forceActiveFocus();
        if (isVideo)
            player.play();
    }
    function formatTime(ms) {
        const s = Math.max(0, Math.floor(ms / 1000));
        return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
    }
    function close() {
        setFullScreen(false);
        player.stop();
        visible = false;
        path = "";
    }

    visible: false
    color: fullScreen ? "#000000" : "#e6000000"

    Keys.onEscapePressed: fullScreen ? setFullScreen(false) : close()
    Keys.onLeftPressed: step(-1)
    Keys.onRightPressed: step(1)
    Keys.onPressed: event => {
        if (theme.latinKey(event) === Qt.Key_F) {
            setFullScreen(!fullScreen);
            event.accepted = true;
        } else if (event.key === Qt.Key_Space && isVideo) {
            player.playbackState === MediaPlayer.PlayingState ? player.pause() : player.play();
            event.accepted = true;
        }
    }

    Timer {
        id: idle

        interval: 2500
        onTriggered: viewer.controlsShown = viewer.keepControls
    }

    MouseArea {
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: viewer.controlsShown ? Qt.ArrowCursor : Qt.BlankCursor
        onPositionChanged: viewer.poke()
        // In full screen the picture fills the screen: a click there does not close.
        onClicked: if (!viewer.fullScreen) viewer.close()
    }

    Image {
        anchors.fill: parent
        anchors.margins: viewer.margin
        visible: !viewer.isVideo
        fillMode: Image.PreserveAspectFit
        asynchronous: true
        smooth: true
        mipmap: true
        source: !viewer.isVideo ? viewer.url : ""
    }

    MediaPlayer {
        id: player

        source: viewer.isVideo ? viewer.url : ""
        videoOutput: video
        audioOutput: AudioOutput { muted: viewer.kind === "animation" }
        loops: viewer.kind === "animation" ? MediaPlayer.Infinite : 1
    }
    VideoOutput {
        id: video

        anchors.fill: parent
        anchors.margins: viewer.margin
        visible: viewer.isVideo

        // Click pauses / resumes instead of closing; a double click goes full
        // screen, so the pause waits to see whether a second click follows.
        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: viewer.controlsShown ? Qt.ArrowCursor : Qt.BlankCursor
            onPositionChanged: viewer.poke()
            onClicked: pauseLater.restart()
            onDoubleClicked: {
                pauseLater.stop();
                viewer.setFullScreen(!viewer.fullScreen);
            }
        }
        Timer {
            id: pauseLater

            interval: Application.styleHints.mouseDoubleClickInterval
            onTriggered: player.playbackState === MediaPlayer.PlayingState ? player.pause() : player.play()
        }
    }

    // Waiting for the next part to download.
    BusyIndicator {
        anchors.centerIn: parent
        visible: viewer.isVideo && (player.mediaStatus === MediaPlayer.LoadingMedia
                 || player.mediaStatus === MediaPlayer.BufferingMedia || player.mediaStatus === MediaPlayer.StalledMedia)
        running: visible
    }

    // Position and seeking; only what is watched gets downloaded.
    Item {
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: 48; rightMargin: 48; bottomMargin: 10 }
        visible: viewer.isVideo && viewer.kind !== "animation" && player.duration > 0 && viewer.controlsShown
        height: 28

        HoverHandler { id: seekHover }

        Text {
            id: timeText

            anchors { left: parent.left; verticalCenter: parent.verticalCenter }
            color: "#ffffff"
            font.pixelSize: 12
            text: viewer.formatTime(player.position) + " / " + viewer.formatTime(player.duration)
        }
        Slider {
            id: seek

            anchors { left: timeText.right; leftMargin: 12; right: parent.right; verticalCenter: parent.verticalCenter }
            from: 0
            to: player.duration
            onMoved: player.position = value

            // Follows playback, except while dragged.
            Binding on value {
                when: !seek.pressed
                value: player.position
            }
        }
    }

    // Album paging.
    Repeater {
        model: viewer.gallery.length > 1 ? [-1, 1] : []

        ToolButton {
            id: pager

            required property int modelData

            anchors.verticalCenter: parent.verticalCenter
            x: modelData < 0 ? 4 : viewer.width - width - 4
            width: 40
            height: 64
            visible: viewer.controlsShown && (modelData < 0 ? viewer.galleryIndex > 0 : viewer.galleryIndex < viewer.gallery.length - 1)
            Accessible.name: modelData < 0 ? qsTr("Previous") : qsTr("Next")
            onClicked: viewer.step(modelData)

            contentItem: Item {
                Icon {
                    anchors.centerIn: parent
                    name: "back"
                    rotation: pager.modelData < 0 ? 0 : 180
                    color: "#ffffff"
                }
            }
            background: Rectangle {
                radius: 12
                color: pager.hovered ? "#33ffffff" : "transparent"
            }
        }
    }
    Text {
        anchors { top: parent.top; horizontalCenter: parent.horizontalCenter; topMargin: 18 }
        visible: viewer.gallery.length > 1 && viewer.controlsShown
        color: "#ffffff"
        font.pixelSize: 13
        text: qsTr("%1 of %2").arg(viewer.galleryIndex + 1).arg(viewer.gallery.length)
    }

    // Full screen, "open in another app" and close, top right.
    Row {
        anchors { top: parent.top; right: parent.right; margins: 8 }
        visible: viewer.controlsShown
        spacing: 4

        HoverHandler { id: toolsHover }

        Repeater {
            model: [
                viewer.fullScreen ? { icon: "windowed", tip: qsTr("Exit full screen") } : { icon: "fullscreen", tip: qsTr("Full screen") },
                { icon: "external", tip: qsTr("Open in another app") },
                { icon: "close", tip: qsTr("Close") }
            ]

            ToolButton {
                id: tool

                required property var modelData

                width: 40
                height: 40
                Accessible.name: modelData.tip
                ToolTip.visible: hovered
                ToolTip.text: modelData.tip
                onClicked: {
                    if (modelData.icon === "fullscreen" || modelData.icon === "windowed") {
                        viewer.setFullScreen(modelData.icon === "fullscreen");
                    } else if (modelData.icon === "close") {
                        viewer.close();
                    } else {
                        Qt.openUrlExternally(viewer.url);
                        viewer.close();
                    }
                }

                contentItem: Item {
                    Icon {
                        anchors.centerIn: parent
                        name: tool.modelData.icon
                        color: "#ffffff"
                    }
                }
                background: Rectangle {
                    radius: 20
                    color: tool.hovered ? "#33ffffff" : "transparent"
                }
            }
        }
    }
}
