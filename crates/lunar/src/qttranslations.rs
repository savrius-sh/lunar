//! Qt's own translations, from C++: cxx-qt-lib has no QTranslator.

#[cxx::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("lunar/include/qttranslations.h");
        include!("cxx-qt-lib/qqmlapplicationengine.h");

        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;

        /// Keeps Qt's texts in the language of `Qt.uiLanguage`.
        #[cxx_name = "lunarFollowQtTranslations"]
        fn follow(engine: Pin<&mut QQmlApplicationEngine>);
    }
}

pub use ffi::follow;
