import QtQuick
import QtQuick.Shapes
import QtMultimedia

// One sticker in the picker, shown the way Telegram Desktop does: the small
// still while there is one, the sticker itself once downloaded (TGS and WEBM
// play while the cell is on screen), and before that the sticker's outline,
// pulsing. Only cells in view exist (GridView), so only they download and play.
//
//     PickerSticker { item: model; theme: app; chat: messages }
Item {
    id: cell

    // {fileId, filePath, imageId, imagePath, mini, animated, lottie, outline, width, height}
    property var item
    property var theme
    // The MessageModel: downloads and TGS conversion.
    property var chat
    // GIFs fill their cell; stickers keep their shape.
    property bool crop: false
    readonly property bool play: item.animated && item.filePath !== "" && theme.autoplayMedia
    property var lottieItem: null

    function startLottie() {
        if (lottieItem !== null || !item.lottie || !play)
            return;
        const json = chat.lottiePath(item.filePath);
        if (json === "")
            return;
        try {
            lottieItem = Qt.createQmlObject(
                'import QtQuick; import Qt.labs.lottieqt; LottieAnimation { anchors.fill: parent; loops: LottieAnimation.Infinite; autoPlay: true }',
                cell, "pickerLottie");
            lottieItem.source = "file://" + json;
        } catch (e) {
            // No Qt Lottie (qt6-lottie): the still stays.
        }
    }
    onPlayChanged: startLottie()
    Component.onCompleted: {
        // The still first; the sticker itself when it is the only picture, or
        // to animate it (Telegram Desktop loads both for animated stickers).
        if (item.imageId !== 0 && item.imagePath === "")
            chat.download(item.imageId);
        if ((item.animated || item.imageId === 0) && item.filePath === "")
            chat.download(item.fileId);
        startLottie();
    }

    // The outline, until a picture is there.
    Item {
        id: placeholder

        readonly property real side: Math.max(cell.item.width, cell.item.height, 1)

        anchors.centerIn: parent
        width: cell.item.width
        height: cell.item.height
        scale: Math.min(cell.width, cell.height) / side
        visible: cell.item.outline !== "" && still.status !== Image.Ready && !moving.visible
                 && (cell.lottieItem === null || cell.lottieItem.status !== 2)

        Shape {
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer

            ShapePath {
                strokeWidth: -1
                fillColor: cell.theme.muted
                PathSvg { path: cell.item.outline }
            }
        }
        SequentialAnimation on opacity {
            running: placeholder.visible
            loops: Animation.Infinite
            NumberAnimation { from: 0.12; to: 0.3; duration: 700; easing.type: Easing.InOutQuad }
            NumberAnimation { from: 0.3; to: 0.12; duration: 700; easing.type: Easing.InOutQuad }
        }
    }

    // The still: a thumbnail, or a WEBP sticker itself.
    Image {
        id: still

        anchors.fill: parent
        visible: !moving.visible && (cell.lottieItem === null || cell.lottieItem.status !== 2)
        fillMode: cell.crop ? Image.PreserveAspectCrop : Image.PreserveAspectFit
        asynchronous: true
        smooth: true
        mipmap: true
        sourceSize.width: 160
        source: cell.item.imagePath !== "" ? "file://" + cell.item.imagePath
              : !cell.item.animated && cell.item.filePath !== "" ? "file://" + cell.item.filePath
              : cell.item.mini !== "" ? "data:image/jpeg;base64," + cell.item.mini : ""
    }

    // A WEBM sticker or a GIF (an MP4), muted and looping.
    Loader {
        id: moving

        anchors.fill: parent
        active: cell.play && !cell.item.lottie
        visible: active && status === Loader.Ready && item.shown

        sourceComponent: Item {
            readonly property bool shown: player.playbackState === MediaPlayer.PlayingState && player.hasVideo

            MediaPlayer {
                id: player

                source: "file://" + cell.item.filePath
                videoOutput: output
                loops: MediaPlayer.Infinite
                Component.onCompleted: play()
            }
            VideoOutput {
                id: output

                anchors.fill: parent
                fillMode: cell.crop ? VideoOutput.PreserveAspectCrop : VideoOutput.PreserveAspectFit
            }
        }
    }
}
