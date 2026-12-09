import QtQuick
import QtQuick.Controls
import QtMultimedia
import QtQuick.Shapes

// The media part of a message bubble: photo, sticker, video / GIF / video
// message (preview + play), voice and audio (inline player), document (name,
// size, download, open). Data comes from MessageModel's media roles.
//
// Small things (photos, stickers, previews) download as soon as they are shown;
// audio and documents when asked for; videos play while they download. A click
// on a download in progress cancels it. Video messages play round, in the bubble.
Item {
    id: media

    property var theme
    // The MessageModel, to start downloads.
    property var model
    property real maxWidth: 320

    property string kind
    property int fileId
    property string filePath
    property real fileSize
    property real fileDownloaded
    property bool fileDownloading
    property int thumbId
    property string thumbPath
    property string mini
    property int mediaWidth
    property int mediaHeight
    property int duration
    property string fileName
    property bool animated
    // Voice messages: loudness values 0–31, comma-separated.
    property string waveform
    // A TGS sticker: plays with Qt Lottie (package qt6-lottie) when it is
    // installed; without it the still preview stays.
    property bool lottie: false
    property var lottieItem: null

    // The "Autoplay media" setting.
    readonly property bool autoplayOn: theme ? theme.autoplayMedia === true : false
    // Plays by itself, silent and looping: GIFs, and video messages and videos
    // small enough to fetch whole (they stay in the cache like any download).
    readonly property real autoplayMax: 10 * 1024 * 1024
    readonly property bool autoplay: autoplayOn
        && (kind === "animation" ? fileSize <= 2 * autoplayMax
            : (kind === "videonote" || kind === "video") && fileSize > 0 && fileSize <= autoplayMax)
    onAutoplayChanged: if (autoplay && !downloaded && !fileDownloading) startDownload(fileId)
    onAutoplayOnChanged: {
        if (autoplayOn) {
            startLottie();
        } else if (lottieItem !== null) {
            lottieItem.destroy();
            lottieItem = null;
        }
    }

    function startLottie() {
        if (lottieItem !== null || !lottie || filePath === "" || !autoplayOn)
            return;
        const json = model.lottiePath(filePath);
        if (json === "")
            return;
        try {
            lottieItem = Qt.createQmlObject(
                'import QtQuick; import Qt.labs.lottieqt; LottieAnimation { anchors.fill: parent; loops: LottieAnimation.Infinite; autoPlay: true; quality: LottieAnimation.HighQuality }',
                box, "lottieSticker");
            lottieItem.source = "file://" + json;
        } catch (error) {
            // No Qt Lottie: keep the preview, and do not try again.
            lottie = false;
        }
    }

    // Behind a video message, to round it off.
    property color cornerColor: theme ? theme.bg : "black"
    readonly property var waveValues: waveform !== "" ? waveform.split(",").map(Number) : []

    // Opens the photo / video in the full-window viewer.
    signal viewRequested(string kind, string path)

    readonly property bool visual: kind === "photo" || kind === "video" || kind === "animation" || kind === "videonote"
    readonly property bool playable: kind === "voice" || kind === "audio"
    readonly property bool downloaded: filePath !== ""
    readonly property real progress: fileSize > 0 ? Math.min(1, fileDownloaded / fileSize) : 0

    // Set when the user asked for a file that is still downloading.
    property bool openWhenReady: false
    property bool playWhenReady: false

    // The picture's box, sized as Telegram Desktop does: shrunk (never grown)
    // to fit 430×430, at least 100 each way (a picture narrower or flatter than
    // that sits on its blurred self), then narrowed to the room the bubble has.
    // Stickers fit 256×256, video messages are 240 round.
    readonly property size boxSize: {
        const limit = kind === "sticker" ? 256 : kind === "videonote" ? 240 : 430;
        const least = kind === "sticker" ? 40 : 100;
        let w, h;
        if (kind === "videonote") {
            w = h = limit;
        } else {
            const ow = mediaWidth > 0 ? mediaWidth : limit;
            const oh = mediaHeight > 0 ? mediaHeight : (mediaWidth > 0 ? mediaWidth : limit) * 0.6;
            const scale = Math.min(1, limit / ow, limit / oh);
            w = Math.max(least, Math.round(ow * scale));
            h = Math.max(least, Math.round(oh * scale));
        }
        if (w > maxWidth && maxWidth > 0) {
            h = Math.max(least, Math.round(h * maxWidth / w));
            w = maxWidth;
        }
        return Qt.size(w, h);
    }
    readonly property real boxWidth: boxSize.width
    readonly property real boxHeight: boxSize.height
    // Fit the picture into the box, on its blurred preview, instead of cropping
    // it to the box (album cells crop).
    property bool fit: true
    readonly property bool letterboxed: {
        if (!fit || mediaWidth <= 0 || mediaHeight <= 0 || kind === "sticker" || kind === "videonote")
            return false;
        return Math.abs(mediaWidth / mediaHeight - boxWidth / boxHeight) > 0.02;
    }
    // Which corners take the bubble's rounding (media up to the bubble's edges).
    property bool roundTop: false
    property bool roundBottom: false
    property real cornerRadius: 14

    function fileUrl(path) {
        return path !== "" ? "file://" + path : "";
    }
    function formatSize(bytes) {
        if (bytes <= 0)
            return "";
        const units = [qsTr("B"), qsTr("KB"), qsTr("MB"), qsTr("GB")];
        let i = 0;
        while (bytes >= 1024 && i < units.length - 1) {
            bytes /= 1024;
            ++i;
        }
        return (i === 0 ? bytes : bytes.toFixed(1)) + " " + units[i];
    }
    function formatDuration(seconds) {
        const s = Math.max(0, Math.floor(seconds));
        return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
    }
    function startDownload(id) {
        if (id !== 0)
            media.model.download(id);
    }

    // What clicking does: open, play, or fetch first; or stop a download.
    function activate() {
        if (fileDownloading && kind !== "photo" && kind !== "sticker" && !inline.active) {
            media.model.cancelDownload(fileId);
            openWhenReady = false;
            playWhenReady = false;
            return;
        }
        if (kind === "videonote") {
            // Plays in place, while it downloads.
            if (inline.active)
                inline.item.toggle();
            else
                inline.active = true;
            return;
        }
        if (visual && kind !== "photo") {
            // Not downloaded: play while it downloads, only as far as it is watched.
            const stream = downloaded ? "" : media.model.streamUrl(fileId, duration);
            if (downloaded)
                viewRequested(kind, filePath);
            else if (stream !== "")
                viewRequested(kind, stream);
            else {
                openWhenReady = true;
                startDownload(fileId);
            }
        } else if (kind === "photo") {
            if (downloaded)
                viewRequested(kind, filePath);
        } else if (playable) {
            if (!downloaded) {
                playWhenReady = true;
                startDownload(fileId);
            } else {
                player.active = true;
                player.item.toggle();
            }
        } else if (kind === "document") {
            if (downloaded)
                Qt.openUrlExternally(fileUrl(filePath));
            else
                startDownload(fileId);
        }
    }

    onFilePathChanged: {
        if (filePath === "")
            return;
        startLottie();
        if (openWhenReady) {
            openWhenReady = false;
            viewRequested(kind, filePath);
        }
        if (playWhenReady) {
            playWhenReady = false;
            player.active = true;
            player.item.toggle();
        }
    }

    Component.onCompleted: {
        // Previews are small: fetch them right away. So are TGS stickers.
        if ((kind === "photo" || (kind === "sticker" && (!animated || lottie)) || autoplay) && !downloaded)
            startDownload(fileId);
        startLottie();
        if (thumbId !== 0 && thumbPath === "" && kind !== "document")
            startDownload(thumbId);
    }

    implicitWidth: visual || kind === "sticker" ? boxWidth : Math.min(maxWidth, 280)
    implicitHeight: visual || kind === "sticker" ? boxHeight : 48

    // --- Photos, videos, stickers -------------------------------------------

    Item {
        id: box

        anchors.fill: parent
        visible: media.visual || media.kind === "sticker"
        clip: true

        // Blurry 40-pixel preview from the message itself, then the real image.
        Image {
            anchors.fill: parent
            // Also the blurred band around a picture that does not fill the box.
            visible: media.kind !== "sticker" && (image.status !== Image.Ready || media.letterboxed)
            fillMode: Image.PreserveAspectCrop
            smooth: true
            source: media.mini !== "" ? "data:image/jpeg;base64," + media.mini : ""
        }
        Rectangle {
            anchors.fill: parent
            visible: media.kind !== "sticker" && media.mini === "" && image.status !== Image.Ready
            color: media.theme.surfaceHover
        }
        Image {
            id: image

            anchors.fill: parent
            // Under a playing TGS animation (LottieAnimation.Ready is 2).
            visible: media.lottieItem === null || media.lottieItem.status !== 2
            // TDLib still lists a file that is gone from disk (deleted outside
            // Lunar): asking for it again makes TDLib notice and fetch it anew.
            property bool refetched: false
            onStatusChanged: {
                if (status !== Image.Error || refetched)
                    return;
                refetched = true;
                media.startDownload(media.kind === "photo" || (media.kind === "sticker" && !media.animated) ? media.fileId : media.thumbId);
            }
            fillMode: media.kind === "sticker" || media.letterboxed ? Image.PreserveAspectFit : Image.PreserveAspectCrop
            asynchronous: true
            smooth: true
            mipmap: true
            sourceSize.width: media.boxWidth * 2
            source: media.kind === "photo" || (media.kind === "sticker" && !media.animated)
                    ? media.fileUrl(media.filePath) : media.fileUrl(media.thumbPath)
        }

        // A video message playing in place.
        Loader {
            id: inline

            anchors.fill: parent
            active: false
            sourceComponent: Item {
                readonly property bool playing: inlinePlayer.playbackState === MediaPlayer.PlayingState

                function toggle() {
                    if (playing)
                        inlinePlayer.pause();
                    else
                        inlinePlayer.play();
                }

                Component.onCompleted: inlinePlayer.play()

                MediaPlayer {
                    id: inlinePlayer

                    source: media.downloaded ? media.fileUrl(media.filePath) : media.model.streamUrl(media.fileId, media.duration)
                    videoOutput: inlineVideo
                    audioOutput: AudioOutput {}
                    // Back to the preview at the end.
                    onMediaStatusChanged: if (mediaStatus === MediaPlayer.EndOfMedia) inline.active = false
                }
                VideoOutput {
                    id: inlineVideo

                    anchors.fill: parent
                    fillMode: VideoOutput.PreserveAspectCrop
                }
            }
        }

        // Autoplay: silent and looping while Lunar is in front. A click still
        // opens the viewer (a video message plays in place, with sound).
        Loader {
            id: autoLoop

            anchors.fill: parent
            active: media.autoplay && media.downloaded && !inline.active
                    && Qt.application.state === Qt.ApplicationActive
            sourceComponent: Item {
                Component.onCompleted: loopPlayer.play()

                MediaPlayer {
                    id: loopPlayer

                    source: media.fileUrl(media.filePath)
                    videoOutput: loopVideo
                    loops: MediaPlayer.Infinite
                }
                VideoOutput {
                    id: loopVideo

                    anchors.fill: parent
                    fillMode: media.letterboxed ? VideoOutput.PreserveAspectFit : VideoOutput.PreserveAspectCrop
                }
            }
        }

        // Play button / download progress over videos.
        Rectangle {
            anchors.centerIn: parent
            visible: media.visual && media.kind !== "photo" && !(inline.item && inline.item.playing)
                     && !(autoLoop.active && !media.fileDownloading)
            width: 48
            height: 48
            radius: 24
            color: "#99000000"

            Icon {
                anchors.centerIn: parent
                visible: !media.fileDownloading
                width: 22
                height: 22
                name: media.downloaded ? "play" : "download"
                filled: media.downloaded
                color: "#ffffff"
            }
            Text {
                anchors.centerIn: parent
                visible: media.fileDownloading && !boxHover.hovered
                color: "#ffffff"
                font.pixelSize: 12
                font.weight: Font.DemiBold
                text: Math.round(media.progress * 100) + "%"
            }
            // Hovering a download shows that a click stops it.
            Icon {
                anchors.centerIn: parent
                visible: media.fileDownloading && boxHover.hovered
                width: 20
                height: 20
                name: "close"
                color: "#ffffff"
            }
        }

        // Duration (videos) or size (not downloaded yet), top left.
        Rectangle {
            // Round video messages: at the bottom, inside the circle.
            x: media.kind === "videonote" ? (box.width - width) / 2 : 8
            y: media.kind === "videonote" ? box.height - height - 14 : 8
            visible: media.visual && media.kind !== "photo" && label.text !== ""
            width: label.implicitWidth + 12
            height: label.implicitHeight + 6
            radius: height / 2
            color: "#99000000"

            Text {
                id: label

                anchors.centerIn: parent
                color: "#ffffff"
                font.pixelSize: 11
                text: media.kind === "animation" ? "GIF"
                    : media.duration > 0 ? media.formatDuration(media.duration)
                    : media.formatSize(media.fileSize)
            }
        }

        HoverHandler {
            id: boxHover
        }
        MouseArea {
            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor
            onClicked: media.activate()
        }
    }
    // Up to the bubble's edges: its rounded corners.
    RoundCorners {
        anchors.fill: box
        visible: box.visible && media.kind !== "videonote" && media.kind !== "sticker"
                 && (media.roundTop || media.roundBottom)
        color: media.cornerColor
        radius: media.cornerRadius
        topLeft: media.roundTop
        topRight: media.roundTop
        bottomLeft: media.roundBottom
        bottomRight: media.roundBottom
    }

    // Video messages are round: the corners take the chat's background colour.
    Shape {
        anchors.fill: box
        visible: media.kind === "videonote"
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            fillColor: media.cornerColor
            strokeWidth: -1
            fillRule: ShapePath.OddEvenFill
            PathSvg {
                readonly property real w: box.width
                readonly property real h: box.height
                path: "M0 0 H" + w + " V" + h + " H0 Z M" + w / 2 + " 0 A" + w / 2 + " " + h / 2 + " 0 1 0 " + w / 2 + " " + h
                      + " A" + w / 2 + " " + h / 2 + " 0 1 0 " + w / 2 + " 0 Z"
            }
        }
    }

    // --- Voice, audio, documents --------------------------------------------

    Row {
        anchors.verticalCenter: parent.verticalCenter
        visible: !box.visible
        spacing: 10

        Rectangle {
            id: button

            width: 44
            height: 44
            radius: 22
            color: media.theme.accent

            Icon {
                anchors.centerIn: parent
                visible: !media.fileDownloading
                width: 20
                height: 20
                strokeWidth: 2
                name: media.playable ? (player.item && player.item.playing ? "pause" : "play")
                    : media.downloaded ? "file" : "download"
                filled: media.playable && !(player.item && player.item.playing)
                color: media.theme.accentText
            }
            Text {
                anchors.centerIn: parent
                visible: media.fileDownloading && !buttonArea.containsMouse
                color: media.theme.accentText
                font.pixelSize: 11
                font.weight: Font.DemiBold
                text: Math.round(media.progress * 100) + "%"
            }
            Icon {
                anchors.centerIn: parent
                visible: media.fileDownloading && buttonArea.containsMouse
                width: 18
                height: 18
                strokeWidth: 2
                name: "close"
                color: media.theme.accentText
            }

            MouseArea {
                id: buttonArea

                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: media.activate()
            }
        }

        Column {
            anchors.verticalCenter: parent.verticalCenter
            width: media.width - button.width - 10
            spacing: 2

            Text {
                width: parent.width
                visible: !wave.visible
                elide: Text.ElideMiddle
                color: media.theme.fg
                font.pixelSize: 14
                font.weight: Font.DemiBold
                text: media.kind === "voice" ? qsTr("Voice message")
                    : media.fileName !== "" ? media.fileName : qsTr("File")
            }
            // Voice: loudness bars, the played part in the accent colour. A
            // click seeks.
            Row {
                id: wave

                readonly property int bars: Math.max(1, Math.floor(width / 4))
                readonly property real played: player.item && media.duration > 0
                                               ? player.item.position / (media.duration * 1000) : 0

                visible: media.kind === "voice" && media.waveValues.length > 0
                width: Math.min(parent.width, 200)
                height: 22
                spacing: 1

                Repeater {
                    model: wave.visible ? wave.bars : 0

                    Rectangle {
                        required property int index
                        readonly property real value: {
                            const values = media.waveValues;
                            return values[Math.floor(index * values.length / wave.bars)] || 0;
                        }

                        anchors.bottom: parent.bottom
                        width: 3
                        height: Math.max(2, value / 31 * wave.height)
                        radius: 1.5
                        color: index / wave.bars < wave.played ? media.theme.accent : media.theme.muted
                    }
                }

                TapHandler {
                    enabled: media.downloaded
                    onTapped: point => {
                        if (!player.active) {
                            player.active = true;
                            player.item.play();
                        }
                        player.item.position = point.position.x / wave.width * media.duration * 1000;
                    }
                }
            }
            Text {
                width: parent.width
                color: media.theme.muted
                font.pixelSize: 12
                text: {
                    if (player.item && (player.item.playing || player.item.position > 0))
                        return media.formatDuration(player.item.position / 1000) + " / " + media.formatDuration(media.duration);
                    if (media.fileDownloading)
                        return media.formatSize(media.fileDownloaded) + " / " + media.formatSize(media.fileSize);
                    const parts = [];
                    if (media.duration > 0)
                        parts.push(media.formatDuration(media.duration));
                    if (media.fileSize > 0)
                        parts.push(media.formatSize(media.fileSize));
                    return parts.join(" · ");
                }
            }
        }
    }

    // The audio player exists only once something was played.
    Loader {
        id: player

        active: false
        sourceComponent: MediaPlayer {
            readonly property bool playing: playbackState === MediaPlayer.PlayingState

            function toggle() {
                if (playing)
                    pause();
                else
                    play();
            }

            source: media.fileUrl(media.filePath)
            audioOutput: AudioOutput {}
        }
    }
}
