#pragma once

#include <QtCore/QDateTime>
#include <QtCore/QDir>
#include <QtCore/QMimeData>
#include <QtCore/QUrl>
#include <QtGui/QClipboard>
#include <QtGui/QGuiApplication>
#include <QtGui/QImage>

#include "rust/cxx.h"

// Files on the clipboard, one path per line: copied files, or a copied picture
// saved as PNG into `dir`. Empty when the clipboard holds something else (text).
inline rust::String lunarClipboardFiles(rust::Str dir)
{
    const QMimeData *data = QGuiApplication::clipboard()->mimeData();
    if (!data)
        return rust::String();
    QStringList paths;
    if (data->hasUrls()) {
        for (const QUrl &url : data->urls()) {
            if (url.isLocalFile())
                paths << url.toLocalFile();
        }
    }
    if (paths.isEmpty() && data->hasImage()) {
        const QImage image = qvariant_cast<QImage>(data->imageData());
        if (!image.isNull()) {
            const QString folder = QString::fromUtf8(dir.data(), qsizetype(dir.size()));
            QDir().mkpath(folder);
            const QString path = folder + QStringLiteral("/pasted-")
                + QString::number(QDateTime::currentMSecsSinceEpoch()) + QStringLiteral(".png");
            if (image.save(path, "PNG"))
                paths << path;
        }
    }
    const QByteArray joined = paths.join(QLatin1Char('\n')).toUtf8();
    return rust::String(joined.constData(), std::size_t(joined.size()));
}
