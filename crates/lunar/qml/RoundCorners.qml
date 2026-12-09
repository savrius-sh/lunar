import QtQuick
import QtQuick.Shapes

// Rounds the corners of what lies under it by painting them over in `color`
// (the chat's background): media that fills a bubble up to its edges takes
// the bubble's rounded corners this way.
Shape {
    id: corners

    property color color: "black"
    property real radius: 14
    property bool topLeft: true
    property bool topRight: true
    property bool bottomRight: true
    property bool bottomLeft: true

    visible: topLeft || topRight || bottomRight || bottomLeft
    preferredRendererType: Shape.CurveRenderer

    ShapePath {
        fillColor: corners.color
        strokeWidth: -1
        fillRule: ShapePath.OddEvenFill

        PathSvg {
            path: {
                const w = corners.width, h = corners.height, r = corners.radius;
                const tl = corners.topLeft ? r : 0, tr = corners.topRight ? r : 0;
                const br = corners.bottomRight ? r : 0, bl = corners.bottomLeft ? r : 0;
                // The whole box, minus the rounded rectangle inside it.
                let p = "M0 0 H" + w + " V" + h + " H0 Z";
                p += " M" + tl + " 0 H" + (w - tr);
                if (tr) p += " A" + r + " " + r + " 0 0 1 " + w + " " + r;
                p += " V" + (h - br);
                if (br) p += " A" + r + " " + r + " 0 0 1 " + (w - r) + " " + h;
                p += " H" + bl;
                if (bl) p += " A" + r + " " + r + " 0 0 1 0 " + (h - r);
                p += " V" + tl;
                if (tl) p += " A" + r + " " + r + " 0 0 1 " + r + " 0";
                return p + " Z";
            }
        }
    }
}
