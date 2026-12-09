import QtQuick
import QtQuick.Effects

// Round profile picture. Until the photo is downloaded: its blurred preview, or a
// colored circle with the first letter of the name (or an icon).
//
//     Avatar { width: 48; height: 48; title: name; colorKey: chatId; path: avatarPath; mini: avatarMini }
Item {
    id: avatar

    property string title
    // Picks the placeholder color, stable per chat / user.
    property real colorKey
    // Local file of the photo, "" until downloaded.
    property string path
    // Base64 JPEG preview.
    property string mini
    // Shown instead of the letter (e.g. "saved").
    property string iconName

    readonly property var colors: ["#fb7185", "#fbbf24", "#6ee7b7", "#67e8f9", "#818cf8", "#c084fc", "#f472b6"]
    readonly property bool hasImage: image.status === Image.Ready

    implicitWidth: 48
    implicitHeight: 48

    Rectangle {
        anchors.fill: parent
        radius: width / 2
        visible: !avatar.hasImage
        color: avatar.colors[Math.abs(Math.round(avatar.colorKey)) % avatar.colors.length]

        Text {
            anchors.centerIn: parent
            visible: avatar.iconName === ""
            color: "#0b0a1e"
            font.pixelSize: avatar.height * 0.4
            font.weight: Font.DemiBold
            text: avatar.title.length > 0 ? avatar.title.charAt(0).toUpperCase() : "?"
        }
        Icon {
            anchors.centerIn: parent
            visible: avatar.iconName !== ""
            width: avatar.width * 0.5
            height: avatar.height * 0.5
            name: avatar.iconName
            color: "#0b0a1e"
            strokeWidth: 2
        }
    }

    // The photo, or the preview while it downloads; cut round by the mask below.
    Image {
        id: image

        anchors.fill: parent
        visible: false
        fillMode: Image.PreserveAspectCrop
        asynchronous: true
        smooth: true
        mipmap: true
        sourceSize.width: avatar.width * 2
        sourceSize.height: avatar.height * 2
        source: avatar.iconName !== "" ? ""
              : avatar.path !== "" ? "file://" + avatar.path
              : avatar.mini !== "" ? "data:image/jpeg;base64," + avatar.mini : ""
    }
    MultiEffect {
        anchors.fill: parent
        visible: avatar.hasImage
        source: image
        maskEnabled: true
        maskSource: mask
        // Soft edge instead of jagged pixels.
        maskThresholdMin: 0.5
        maskSpreadAtMin: 1.0
    }
    Item {
        id: mask

        anchors.fill: parent
        visible: false
        layer.enabled: true
        layer.smooth: true

        Rectangle {
            anchors.fill: parent
            radius: width / 2
            color: "black"
        }
    }
}
