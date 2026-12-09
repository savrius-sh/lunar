import QtQuick

// An Avatar for data that is a snapshot (contacts, calls, profile): starts the
// download of a missing photo and picks it up when `client.fileReady` says so.
//
//     LiveAvatar { client: app.client; title: name; colorKey: userId; avatar: { id, path, mini } }
Avatar {
    id: live

    property var client
    // {id, path, mini} as TgClient's JSON gives it.
    property var avatar: ({})

    property string downloaded: ""

    path: downloaded !== "" ? downloaded : (avatar.path || "")
    mini: avatar.mini || ""

    Component.onCompleted: {
        if ((avatar.path || "") === "" && (avatar.id || 0) !== 0)
            client.downloadAvatar(avatar.id);
    }
    Connections {
        target: live.client
        enabled: (live.avatar.id || 0) !== 0 && live.path === ""
        function onFileReady(fileId, path) {
            if (fileId === live.avatar.id)
                live.downloaded = path;
        }
    }
}
