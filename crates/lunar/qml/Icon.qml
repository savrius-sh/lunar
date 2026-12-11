import QtQuick
import QtQuick.Shapes

// Lunar's own line icons: SVG path data on a 24×24 grid, stroked in `color`, so
// they follow the theme and stay sharp at any size. Add an icon by adding a path.
//
//     Icon { name: "saved"; color: theme.fg; width: 22; height: 22 }
Item {
    id: icon

    property string name
    property color color: "white"
    property real strokeWidth: 1.8
    // Also fill the shape (play button); most icons are outlines only.
    property bool filled: false

    readonly property var paths: ({
        menu: "M4 7 H20 M4 12 H20 M4 17 H20",
        back: "M15 5 L8 12 L15 19",
        down: "M6 9 L12 15 L18 9",
        profile: "M12 12 A4 4 0 1 0 12 4 A4 4 0 1 0 12 12 Z M4.5 20 C5.4 16.4 8.5 14.5 12 14.5 C15.5 14.5 18.6 16.4 19.5 20",
        saved: "M7 3.5 H17 A1 1 0 0 1 18 4.5 V20 L12 16.2 L6 20 V4.5 A1 1 0 0 1 7 3.5 Z",
        contacts: "M9 11 A3.5 3.5 0 1 0 9 4 A3.5 3.5 0 1 0 9 11 Z M2.5 19.5 C3.2 16.3 5.8 14.5 9 14.5 C12.2 14.5 14.8 16.3 15.5 19.5 M15.5 4.3 A3.5 3.5 0 0 1 15.5 10.7 M18 14.8 C20 15.4 21.2 17.1 21.5 19.5",
        calls: "M6.5 3.5 H9 L10.5 8 L8.3 9.5 C9.4 11.9 12.1 14.6 14.5 15.7 L16 13.5 L20.5 15 V17.5 A2.5 2.5 0 0 1 18 20 C10.3 20 4 13.7 4 6 A2.5 2.5 0 0 1 6.5 3.5 Z",
        settings: "M4 7 H13 M17 7 H20 M4 17 H7 M11 17 H20 M15 9 A2 2 0 1 0 15 5 A2 2 0 1 0 15 9 Z M9 19 A2 2 0 1 0 9 15 A2 2 0 1 0 9 19 Z",
        bell: "M6 16.5 V11 A6 6 0 0 1 18 11 V16.5 L19.5 18 H4.5 Z M10 20.5 A2 2 0 0 0 14 20.5",
        muted: "M6 16.5 V11 A6 6 0 0 1 18 11 V16.5 L19.5 18 H4.5 Z M10 20.5 A2 2 0 0 0 14 20.5 M4 4 L20 20",
        moon: "M19.5 14.5 A8 8 0 1 1 9.5 4.5 A6.5 6.5 0 0 0 19.5 14.5 Z",
        language: "M12 21 A9 9 0 1 0 12 3 A9 9 0 1 0 12 21 Z M3 12 H21 M12 3 C14.4 5.4 15.6 8.4 15.6 12 C15.6 15.6 14.4 18.6 12 21 C9.6 18.6 8.4 15.6 8.4 12 C8.4 8.4 9.6 5.4 12 3 Z",
        send: "M4 12 L20 4 L16 20 L11.5 13.5 Z M11.5 13.5 L20 4",
        mic: "M12 3.5 A3 3 0 0 1 15 6.5 V11.5 A3 3 0 0 1 9 11.5 V6.5 A3 3 0 0 1 12 3.5 Z M5.5 11 A6.5 6.5 0 0 0 18.5 11 M12 17.5 V20.5",
        pin: "M9 3.5 H15 M10 3.5 V9 L7 13 H17 L14 9 V3.5 M12 13 V20.5",
        // Sent / read by the other side.
        check: "M5 12.5 L9.5 17 L19 7.5",
        checks: "M2.5 12.5 L7 17 L16.5 7.5 M12 16 L13 17 L22.5 7.5",
        callout: "M7 17 L17 7 M9 7 H17 V15",
        callin: "M17 7 L7 17 M7 9 V17 H15",
        channel: "M4 10 V14 A1 1 0 0 0 5 15 H7 L13 19 V5 L7 9 H5 A1 1 0 0 0 4 10 Z M16.5 9 A4 4 0 0 1 16.5 15 M7.5 15 L9 20",
        devices: "M3 5 H21 V15 H3 Z M9 19 H15 M12 15 V19",
        logout: "M10 4 H6 A1 1 0 0 0 5 5 V19 A1 1 0 0 0 6 20 H10 M14 8 L18 12 L14 16 M18 12 H9",
        search: "M10.5 4 A6.5 6.5 0 1 0 10.51 4 Z M15.2 15.2 L20 20",
        chat: "M4 5.5 A1.5 1.5 0 0 1 5.5 4 H18.5 A1.5 1.5 0 0 1 20 5.5 V15.5 A1.5 1.5 0 0 1 18.5 17 H9 L5 20.5 V17 H5.5 A1.5 1.5 0 0 1 4 15.5 Z M8 9 H16 M8 12.5 H13",
        phone: "M5 4 H9 L11 9 L8.5 10.5 A11 11 0 0 0 13.5 15.5 L15 13 L20 15 V19 A2 2 0 0 1 18 21 A16 16 0 0 1 3 6 A2 2 0 0 1 5 4 Z",
        at: "M16 12 A4 4 0 1 1 16 11.99 Z M16 8 V13.5 A2.5 2.5 0 0 0 21 13.5 V12 A9 9 0 1 0 17.5 19.2",
        info: "M12 3 A9 9 0 1 0 12.01 3 Z M12 11 V16.5 M12 7.5 V8",
        link: "M10 14 A4 4 0 0 0 15.7 14.3 L18.7 11.3 A4 4 0 0 0 13 5.6 L11.5 7.1 M14 10 A4 4 0 0 0 8.3 9.7 L5.3 12.7 A4 4 0 0 0 11 18.4 L12.5 16.9",
        gift: "M4 10 H20 V20 A1 1 0 0 1 19 21 H5 A1 1 0 0 1 4 20 Z M3 7 H21 V10 H3 Z M12 7 V21 M12 7 C10 3 6 4 7.5 7 M12 7 C14 3 18 4 16.5 7",
        smile: "M12 3 A9 9 0 1 0 12.01 3 Z M8.5 14 A4 4 0 0 0 15.5 14 M9 9.5 V10 M15 9.5 V10",
        lock: "M7 11 V8 A5 5 0 0 1 17 8 V11 M6 11 H18 A1 1 0 0 1 19 12 V20 A1 1 0 0 1 18 21 H6 A1 1 0 0 1 5 20 V12 A1 1 0 0 1 6 11 Z M12 15 V17",
        block: "M12 3 A9 9 0 1 0 12.01 3 Z M5.6 5.6 L18.4 18.4",
        tray: "M4 14 V19 A1 1 0 0 0 5 20 H19 A1 1 0 0 0 20 19 V14 M4 14 L6.5 5 H17.5 L20 14 M4 14 H9 A3 3 0 0 0 15 14 H20",
        power: "M12 3.5 V11.5 M7.5 6.5 A7.5 7.5 0 1 0 16.5 6.5",
        clock: "M12 21 A9 9 0 1 0 12 3 A9 9 0 1 0 12 21 Z M12 7 V12 L15 14",
        warning: "M12 4 L2.8 19.5 H21.2 Z M12 10 V14 M12 17 V17.2",
        play: "M8.5 5.5 V18.5 L18.5 12 Z",
        pause: "M8.5 5.5 V18.5 M15.5 5.5 V18.5",
        download: "M12 4 V15 M7 10.5 L12 15.5 L17 10.5 M5 19.5 H19",
        file: "M14 3.5 H7 A1.5 1.5 0 0 0 5.5 5 V19 A1.5 1.5 0 0 0 7 20.5 H17 A1.5 1.5 0 0 0 18.5 19 V8 Z M14 3.5 V8 H18.5",
        attach: "M19.5 11.5 L12.2 18.8 A4.8 4.8 0 0 1 5.4 12 L12.9 4.5 A3.2 3.2 0 0 1 17.4 9 L10.1 16.3 A1.6 1.6 0 0 1 7.8 14 L14.6 7.2",
        storage: "M4 6 C4 4.3 7.6 3 12 3 C16.4 3 20 4.3 20 6 L20 18 C20 19.7 16.4 21 12 21 C7.6 21 4 19.7 4 18 Z M4 6 C4 7.7 7.6 9 12 9 C16.4 9 20 7.7 20 6 M4 12 C4 13.7 7.6 15 12 15 C16.4 15 20 13.7 20 12",
        trash: "M4 7 L20 7 M9 7 L9 4 L15 4 L15 7 M6 7 L7 20 L17 20 L18 7 M10 11 L10 16 M14 11 L14 16",
        key: "M14.5 9.5 A4.5 4.5 0 1 0 14.49 9.5 Z M11.3 12.7 L4 20 M6.5 17.5 L9 20 M8 16 L10 18",
        close: "M6 6 L18 18 M18 6 L6 18",
        plus: "M12 5 V19 M5 12 H19",
        reply: "M10 6 L4 12 L10 18 M4 12 H14 A6 6 0 0 1 20 18 V19",
        keyboard: "M3 6 H21 V18 H3 Z M7 10 H7.01 M11 10 H11.01 M15 10 H15.01 M7 14 H17",
        edit: "M4 20 H8 L19 9 L15 5 L4 16 Z M13 7 L17 11",
        fullscreen: "M4 9 V4 H9 M15 4 H20 V9 M20 15 V20 H15 M9 20 H4 V15",
        windowed: "M9 4 V9 H4 M20 9 H15 V4 M15 20 V15 H20 M4 15 H9 V20",
        external: "M14 4 H20 V10 M20 4 L11 13 M18 14 V19 A1 1 0 0 1 17 20 H5 A1 1 0 0 1 4 19 V7 A1 1 0 0 1 5 6 H10"
    })

    implicitWidth: 24
    implicitHeight: 24

    Shape {
        anchors.centerIn: parent
        width: 24
        height: 24
        scale: Math.min(icon.width, icon.height) / 24
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeColor: icon.color
            strokeWidth: icon.strokeWidth
            fillColor: icon.filled ? icon.color : "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin

            PathSvg { path: icon.paths[icon.name] || "" }
        }
    }
}
