#pragma once

#include <QtGui/QGuiApplication>
#include <QtGui/QIcon>

// The icon of every Lunar window (X11 title bars and task bars; on Wayland the
// compositor finds it through the desktop entry, see src/desktop.rs).
inline void lunarSetWindowIcon()
{
    QGuiApplication::setWindowIcon(QIcon(QStringLiteral(":/lunar/icons/lunar-app.svg")));
}
