#pragma once

#include <QtCore/QCoreApplication>
#include <QtCore/QLibraryInfo>
#include <QtCore/QLocale>
#include <QtCore/QTranslator>
#include <QtQml/QQmlApplicationEngine>

// Qt's own texts (the field's context menu, standard buttons) in the interface
// language. QQmlApplicationEngine loads only Lunar's translations when
// Qt.uiLanguage changes; this loads Qt's next to them: qt_<lang>.qm (qtbase,
// qtmultimedia) and qtdeclarative_<lang>.qm (Qt Quick), which qt_ leaves out.
// Installing a translator makes the engine retranslate.
inline void lunarFollowQtTranslations(QQmlApplicationEngine &engine)
{
    auto *base = new QTranslator(&engine);
    auto *quick = new QTranslator(&engine);
    auto apply = [&engine, base, quick] {
        const QString dir = QLibraryInfo::path(QLibraryInfo::TranslationsPath);
        QString language = engine.uiLanguage();
        if (language.isEmpty())
            language = QLocale::system().name().section(QLatin1Char('_'), 0, 0);
        for (auto [translator, catalog] : {std::pair{base, "qt_"}, std::pair{quick, "qtdeclarative_"}}) {
            QCoreApplication::removeTranslator(translator);
            if (translator->load(QLatin1String(catalog) + language, dir))
                QCoreApplication::installTranslator(translator);
        }
    };
    // The language App.qml picks is often the one the engine starts with: then
    // there is no change to hear about, so load it now as well.
    apply();
    QObject::connect(&engine, &QJSEngine::uiLanguageChanged, &engine, apply);
}
