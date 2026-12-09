//! `QmlReloader`: where the UI (App.qml) comes from, and live reloading for
//! development.
//!
//! Normally App.qml is the copy compiled into the binary. With `LUNAR_QML_DIR`
//! set (e.g. `LUNAR_QML_DIR=qml cargo run`), QML is read from that folder instead,
//! and saving any .qml file there reloads the UI in place: no rebuild, and the
//! Telegram session (TgClient, in the window that stays) is kept.
//!
//! QML:
//!     QmlReloader { id: reloader; Component.onCompleted: start() }
//!     // reloader.appUrl: App.qml to load; it changes (to "" and back) on reload.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, app_url, cxx_name = "appUrl", READ, NOTIFY)]
        /// True when QML comes from disk and is watched.
        #[qproperty(bool, live, READ, CONSTANT)]
        type QmlReloader = super::QmlReloaderRust;
    }

    impl cxx_qt::Threading for QmlReloader {}

    extern "RustQt" {
        #[qinvokable]
        fn start(self: Pin<&mut QmlReloader>);
    }

    unsafe extern "C++" {
        include!("lunar/include/dev.h");
        #[cxx_name = "lunarClearComponentCache"]
        fn clear_component_cache(object: Pin<&mut QmlReloader>);
    }
}

use core::pin::Pin;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;

const BUILT_IN: &str = "qrc:/qt/qml/lunar/qml/App.qml";

pub struct QmlReloaderRust {
    app_url: QString,
    live: bool,
    /// The folder QML is read from, when live.
    dir: Option<PathBuf>,
}

impl Default for QmlReloaderRust {
    fn default() -> Self {
        let dir = std::env::var_os("LUNAR_QML_DIR")
            .map(PathBuf::from)
            .and_then(|dir| std::fs::canonicalize(dir).ok())
            .filter(|dir| dir.join("App.qml").is_file());
        let app_url = match &dir {
            Some(dir) => format!("file://{}", dir.join("App.qml").display()),
            None => BUILT_IN.to_owned(),
        };
        Self { app_url: QString::from(&app_url), live: dir.is_some(), dir }
    }
}

impl qobject::QmlReloader {
    fn start(self: Pin<&mut Self>) {
        let Some(dir) = self.dir.clone() else { return };
        eprintln!("lunar: live QML from {}", dir.display());

        let qt_thread = self.qt_thread();
        std::thread::Builder::new()
            .name("qml-watch".into())
            .spawn(move || {
                let mut last = newest_change(&dir);
                loop {
                    std::thread::sleep(Duration::from_millis(250));
                    let now = newest_change(&dir);
                    if now == last {
                        continue;
                    }
                    last = now;
                    // queue() fails once the reloader is gone: stop watching.
                    if qt_thread.queue(|reloader| reloader.reload()).is_err() {
                        break;
                    }
                }
            })
            .expect("qml watch thread");
    }

    /// Unloads App.qml, forgets every cached QML file and loads it again.
    fn reload(mut self: Pin<&mut Self>) {
        let url = self.app_url.clone();
        // An empty URL makes the Loader drop the old UI first.
        self.as_mut().rust_mut().app_url = QString::default();
        self.as_mut().app_url_changed();
        qobject::clear_component_cache(self.as_mut());
        self.as_mut().rust_mut().app_url = url;
        self.as_mut().app_url_changed();
        eprintln!("lunar: QML reloaded");
    }
}

/// Latest modification time among the .qml files directly in `dir`.
fn newest_change(dir: &Path) -> Option<SystemTime> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "qml"))
        .filter_map(|entry| entry.metadata().ok()?.modified().ok())
        .max()
}
