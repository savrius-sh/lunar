#pragma once

#include <QtQml/QQmlEngine>

// Drops the QML documents the engine has compiled, so edited files load fresh on
// the next use. Used by QmlReloader (src/dev.rs) for live QML editing.
template <typename T>
void lunarClearComponentCache(T& object)
{
    if (QQmlEngine* engine = qmlEngine(&object)) {
        engine->clearComponentCache();
    }
}
