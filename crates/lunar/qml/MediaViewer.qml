import QtQuick
import QtQuick.Controls
import QtMultimedia

// Full-window view of a photo, or player for a video / GIF / video message.
// Click outside, the close button or Esc closes it. An album pages with the
// arrow keys or the buttons at the sides.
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
        player.stop();
        visible = false;
        path = "";
    }

    visible: false
    color: "#e6000000"

    Keys.onEscapePressed: close()
    Keys.onLeftPressed: step(-1)
    Keys.onRightPressed: step(1)

    MouseArea {
        anchors.fill: parent
        onClicked: viewer.close()
    }

    Image {
        anchors.fill: parent
        anchors.margins: 48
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
        anchors.margins: 48
        visible: viewer.isVideo

        // Click pauses / resumes instead of closing.
        MouseArea {
            anchors.fill: parent
            onClicked: player.playbackState === MediaPlayer.PlayingState ? player.pause() : player.play()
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
        visible: viewer.isVideo && viewer.kind !== "animation" && player.duration > 0
        height: 28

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
            visible: modelData < 0 ? viewer.galleryIndex > 0 : viewer.galleryIndex < viewer.gallery.length - 1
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
        visible: viewer.gallery.length > 1
        color: "#ffffff"
        font.pixelSize: 13
        text: qsTr("%1 of %2").arg(viewer.galleryIndex + 1).arg(viewer.gallery.length)
    }

    // Close and "open in another app", top right.
    Row {
        anchors { top: parent.top; right: parent.right; margins: 8 }
        spacing: 4

        Repeater {
            model: [{ icon: "external", tip: qsTr("Open in another app") }, { icon: "close", tip: qsTr("Close") }]

            ToolButton {
                id: tool

                required property var modelData

                width: 40
                height: 40
                Accessible.name: modelData.tip
                ToolTip.visible: hovered
                ToolTip.text: modelData.tip
                onClicked: {
                    if (modelData.icon === "close") {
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
