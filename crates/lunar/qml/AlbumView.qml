import QtQuick

// Several photos / videos sent together, as one grid: rows of up to three that
// fill the width, each picture as wide as its shape asks. Albums of documents or
// audio are a plain list instead. Each cell is a MessageMedia, so downloads,
// progress and playback work as for single messages.
//
//     AlbumView { items: JSON.parse(album); maxWidth: 360; theme: app; model: messages }
Item {
    id: albumView

    property var theme
    // The MessageModel, to start downloads.
    property var model
    property real maxWidth: 360
    // From MessageModel's `album` role: one object per message, oldest first.
    property var items: []
    // Which corners take the bubble's rounding (see MessageMedia).
    property bool roundTop: false
    property bool roundBottom: false

    signal viewRequested(string kind, string path)
    // A photo or video of the album was opened: the viewer can page through
    // all of them. `list` is [{kind, path}], `index` the one opened.
    signal galleryRequested(var list, int index)

    function openGallery(index) {
        const list = [];
        let at = 0;
        for (let i = 0; i < items.length; ++i) {
            const item = items[i];
            let path = item.filePath || "";
            if (path === "" && item.kind !== "photo")
                path = model.streamUrl(item.fileId, item.duration || 0);
            if (path === "")
                continue;
            if (i === index)
                at = list.length;
            list.push({ kind: item.kind, path: path });
        }
        if (list.length > 0)
            galleryRequested(list, at);
    }

    readonly property real gap: 2
    readonly property bool visual: items.every(i => i.kind === "photo" || i.kind === "video" || i.kind === "animation")

    // How many pictures each row gets: the odd ones out go first, so the
    // last rows are full.
    function rowSizes(count) {
        if (count <= 2)
            return [count];
        if (count === 3)
            return [1, 2];
        const sizes = [];
        const first = count % 3;
        if (first !== 0)
            sizes.push(first);
        for (let left = count - first; left > 0; left -= 3)
            sizes.push(3);
        return sizes;
    }

    // Cell rectangles, in item order. A row is as tall as it must be for its
    // pictures (at their own shape) to fill the width.
    readonly property var cells: {
        const result = [];
        const width = maxWidth;
        let y = 0;
        let at = 0;
        for (const size of rowSizes(items.length)) {
            const shapes = [];
            for (let i = 0; i < size; ++i) {
                const item = items[at + i];
                const shape = item.mediaWidth > 0 && item.mediaHeight > 0 ? item.mediaWidth / item.mediaHeight : 1;
                shapes.push(Math.max(0.5, Math.min(2.5, shape)));
            }
            const sum = shapes.reduce((a, b) => a + b, 0);
            const height = Math.min((width - albumView.gap * (size - 1)) / sum, width * 0.8);
            let x = 0;
            for (let i = 0; i < size; ++i) {
                // The last one takes what rounding left, so the row ends flush.
                const w = i === size - 1 ? width - x : Math.round(shapes[i] * height);
                result.push({ x: x, y: y, w: w, h: Math.round(height) });
                x += w + albumView.gap;
            }
            y += Math.round(height) + albumView.gap;
            at += size;
        }
        return result;
    }

    implicitWidth: visual ? maxWidth : list.implicitWidth
    implicitHeight: {
        if (!visual)
            return list.implicitHeight;
        const last = cells[cells.length - 1];
        return last ? last.y + last.h : 0;
    }

    component Cell: MessageMedia {
        required property int index
        readonly property var item: albumView.items[index] || ({})

        theme: albumView.theme
        model: albumView.model
        kind: item.kind || ""
        fileId: item.fileId || 0
        filePath: item.filePath || ""
        fileSize: item.fileSize || 0
        fileDownloaded: item.fileDownloaded || 0
        fileDownloading: item.fileDownloading || false
        thumbId: item.thumbId || 0
        thumbPath: item.thumbPath || ""
        mini: item.mini || ""
        mediaWidth: item.mediaWidth || 0
        mediaHeight: item.mediaHeight || 0
        duration: item.duration || 0
        fileName: item.fileName || ""
        animated: item.animated || false
        onViewRequested: (kind, path) => albumView.visual ? albumView.openGallery(index)
                                                            : albumView.viewRequested(kind, path)
    }

    // The model is a count, not the items: rows changing (download progress)
    // update the cells instead of recreating them.
    Repeater {
        model: albumView.visual ? albumView.items.length : 0

        Cell {
            readonly property var cell: albumView.cells[index] || ({ x: 0, y: 0, w: 0, h: 0 })

            x: cell.x
            y: cell.y
            width: cell.w
            height: cell.h
            maxWidth: cell.w
            fit: false
        }
    }
    RoundCorners {
        width: albumView.width
        height: albumView.implicitHeight
        visible: albumView.visual && (albumView.roundTop || albumView.roundBottom)
        color: albumView.theme ? albumView.theme.bg : "black"
        topLeft: albumView.roundTop
        topRight: albumView.roundTop
        bottomLeft: albumView.roundBottom
        bottomRight: albumView.roundBottom
    }

    Column {
        id: list

        visible: !albumView.visual
        spacing: 6

        Repeater {
            model: albumView.visual ? 0 : albumView.items.length

            Cell {
                width: Math.min(implicitWidth, albumView.maxWidth)
                height: implicitHeight
                maxWidth: albumView.maxWidth
            }
        }
    }
}
