mod appicon;
mod clipboard;
mod bridge;
mod desktop;
mod dev;
mod instance;
mod messages;
mod qttranslations;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

fn main() {
    // Already running: that copy shows its window, this one is not needed.
    let quiet = std::env::args().any(|a| a == desktop::HIDDEN_FLAG);
    if let instance::Claim::Other = instance::claim(quiet) {
        return;
    }

    // The QML uses Basic controls restyled by hand; keep them independent of the
    // desktop's Qt style (qt6ct, Kvantum...).
    if std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none() {
        // SAFETY: no other threads exist yet.
        unsafe { std::env::set_var("QT_QUICK_CONTROLS_STYLE", "Basic") };
    }

    // Wayland app id: compositors and task bars find the name and icon through
    // ~/.local/share/applications/lunar.desktop. Set before the application
    // exists: Qt registers it with the desktop portal once, at start-up; setting
    // it later registers again, which the portal refuses with a warning.
    QGuiApplication::set_desktop_file_name(&QString::from(desktop::APP_ID));
    let mut app = QGuiApplication::new();
    if let Some(mut app) = app.as_mut() {
        // Shown in the side menu; also names the QML Settings file (~/.config/lunar/Lunar.conf).
        app.as_mut().set_application_name(&QString::from("Lunar"));
        app.as_mut().set_application_version(&QString::from(env!("CARGO_PKG_VERSION")));
        app.as_mut().set_organization_name(&QString::from("lunar"));
    }
    appicon::set_window_icon();
    desktop::install_entry();
    let mut engine = QQmlApplicationEngine::new();

    if let Some(mut engine) = engine.as_mut() {
        qttranslations::follow(engine.as_mut());
        engine.load(&QUrl::from("qrc:/qt/qml/lunar/qml/Main.qml"));
    }
    if let Some(app) = app.as_mut() {
        app.exec();
    }
    // The window is gone: let TDLib flush its databases before the process ends.
    drop(engine);
    instance::release();
    if let Some(backend) = lunar_tg::backend() {
        backend.shutdown(std::time::Duration::from_secs(3));
    }
}
