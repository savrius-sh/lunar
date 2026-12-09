//! `Desktop`: how Lunar fits into the desktop beyond its window.
//!
//! QML:
//!     Desktop { id: desktop }
//!     desktop.startHidden          // launched with --hidden (at login): stay in the tray
//!     desktop.autostart            // a login entry exists
//!     desktop.setAutostart(true)   // ~/.config/autostart/lunar.desktop, runs `lunar --hidden`
//!     onShowRequested: …           // Lunar was launched again: show the window

#[cxx_qt::bridge]
pub mod qobject {
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, start_hidden, cxx_name = "startHidden", READ, CONSTANT)]
        #[qproperty(bool, autostart, READ, NOTIFY)]
        type Desktop = super::DesktopRust;

        /// Adds or removes the login entry.
        #[qinvokable]
        #[cxx_name = "setAutostart"]
        fn set_autostart(self: Pin<&mut Desktop>, enabled: bool);

        /// Lunar was started again while running (see `instance`).
        #[qsignal]
        #[cxx_name = "showRequested"]
        fn show_requested(self: Pin<&mut Desktop>);
    }

    impl cxx_qt::Threading for Desktop {}
    impl cxx_qt::Initialize for Desktop {}
}

use core::pin::Pin;
use std::path::PathBuf;

use cxx_qt::{CxxQtType, Threading};

/// Command-line flag: start with the window hidden (only the tray icon).
pub const HIDDEN_FLAG: &str = "--hidden";

/// Wayland app id and the name of the desktop entry.
pub const APP_ID: &str = "lunar";

/// The app icon: installed as `lunar` in the user's icon theme for the desktop
/// entries (launchers, task bars, notifications, the login entry).
const ICON: &[u8] = include_bytes!("../icons/lunar-app.svg");

pub struct DesktopRust {
    start_hidden: bool,
    autostart: bool,
}

impl Default for DesktopRust {
    fn default() -> Self {
        Self {
            start_hidden: std::env::args().any(|a| a == HIDDEN_FLAG),
            autostart: autostart_file().is_some_and(|f| f.exists()),
        }
    }
}

impl cxx_qt::Initialize for qobject::Desktop {
    fn initialize(self: Pin<&mut Self>) {
        let qt_thread = self.qt_thread();
        crate::instance::listen(move || {
            let _ = qt_thread.queue(|desktop| desktop.show_requested());
        });
    }
}

impl qobject::Desktop {
    fn set_autostart(mut self: Pin<&mut Self>, enabled: bool) {
        let Some(file) = autostart_file() else { return };
        let result = if enabled { write_entry(&file) } else { remove_entry(&file) };
        if let Err(e) = result {
            eprintln!("lunar: login entry {}: {e}", file.display());
        }
        let exists = file.exists();
        if self.autostart != exists {
            self.as_mut().rust_mut().autostart = exists;
            self.autostart_changed();
        }
    }
}

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

fn autostart_file() -> Option<PathBuf> {
    Some(config_dir()?.join("autostart").join("lunar.desktop"))
}

fn write_entry(file: &std::path::Path) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    // Desktop entries quote arguments with double quotes; escape what needs it.
    let exe = exe.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
    std::fs::create_dir_all(file.parent().unwrap_or(file))?;
    std::fs::write(
        file,
        format!(
            "[Desktop Entry]\nType=Application\nName=Lunar\nComment=Telegram client\nExec=\"{exe}\" {HIDDEN_FLAG}\nIcon={APP_ID}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        ),
    )
}

fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

/// Writes a file unless it already has these contents.
fn write_if_changed(path: &std::path::Path, contents: &[u8]) -> std::io::Result<()> {
    if std::fs::read(path).is_ok_and(|old| old == contents) {
        return Ok(());
    }
    std::fs::create_dir_all(path.parent().unwrap_or(path))?;
    std::fs::write(path, contents)
}

/// The desktop entry and icon for this build: Wayland compositors, task bars,
/// launchers and notification daemons look the app up by its app id there.
/// Rewritten only when they change (another build, a moved binary).
pub fn install_entry() {
    let Some(data) = data_home() else { return };
    let icon = data.join("icons/hicolor/scalable/apps").join(format!("{APP_ID}.svg"));
    let entry = data.join("applications").join(format!("{APP_ID}.desktop"));
    let result = (|| {
        write_if_changed(&icon, ICON)?;
        let exe = std::env::current_exe()?;
        let exe = exe.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
        let text = format!(
            "[Desktop Entry]\nType=Application\nName=Lunar\nGenericName=Telegram client\nComment=Chat on Telegram\nExec=\"{exe}\"\nIcon={APP_ID}\nTerminal=false\nCategories=Network;InstantMessaging;Chat;\nStartupWMClass={APP_ID}\n"
        );
        write_if_changed(&entry, text.as_bytes())
    })();
    if let Err(e) = result {
        eprintln!("lunar: desktop entry {}: {e}", entry.display());
    }
}

fn remove_entry(file: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
