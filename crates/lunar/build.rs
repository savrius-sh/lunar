use std::path::PathBuf;

use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    // libtdjson comes with lunar-tg (its build script downloads it); the binary
    // finds it through an rpath into target/, so `cargo run` needs no install.
    // Link args do not pass from a library's build script to the binary: hence here.
    if let Ok(dir) = std::env::var("DEP_LUNAR_TDJSON_LIB_DIR") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
    }
    let (translations, languages) = compile_translations();
    // English is the source language, so it is always there.
    println!("cargo:rustc-env=LUNAR_LANGUAGES={}", languages.join(","));

    let mut builder = CxxQtBuilder::new_qml_module(QmlModule::new("lunar").qml_files([
        "qml/Main.qml",
        "qml/App.qml",
        "qml/LoginPage.qml",
        "qml/ChatListPage.qml",
        "qml/ChatPage.qml",
        "qml/RoundCorners.qml",
        "qml/PickerSticker.qml",
        "qml/SideMenu.qml",
        "qml/SectionPage.qml",
        "qml/ProfileSection.qml",
        "qml/ContactsSection.qml",
        "qml/CallsSection.qml",
        "qml/SettingsSection.qml",
        "qml/ChatInfoSection.qml",
        "qml/ManageChat.qml",
        "qml/ToggleRow.qml",
        "qml/LiveAvatar.qml",
        "qml/Icon.qml",
        "qml/Avatar.qml",
        "qml/MessageMedia.qml",
        "qml/AlbumView.qml",
        "qml/MediaViewer.qml",
    ]));
    // Tray and window icons.
    builder = builder.qrc("icons/icons.qrc");
    for icon in ["icons/icons.qrc", "icons/lunar.svg", "icons/lunar-unread.svg", "icons/lunar-app.svg", "include/appicon.h", "include/clipboard.h", "include/qttranslations.h"] {
        println!("cargo:rerun-if-changed={icon}");
    }
    if let Some(qrc) = translations {
        builder = builder.qrc(qrc);
    }
    builder
    .qt_module("Gui")
    .qt_module("Quick")
    .qt_module("QuickControls2")
    .files(["src/bridge.rs", "src/messages.rs", "src/dev.rs", "src/desktop.rs", "src/appicon.rs", "src/clipboard.rs", "src/qttranslations.rs"])
    .build();
}

/// Compiles every i18n/lunar_<lang>.ts into a .qm file with Qt's lrelease and
/// returns a .qrc that puts them where QQmlApplicationEngine looks for
/// translations (an i18n/ folder next to Main.qml, named qml_<lang>.qm), plus the
/// language codes the build offers, "en" first. A new language is a new .ts file;
/// see README.
///
/// Without lrelease (package qt6-tools) the build still works, in English only.
fn compile_translations() -> (Option<PathBuf>, Vec<String>) {
    let mut languages = vec!["en".to_owned()];
    println!("cargo:rerun-if-changed=i18n");
    println!("cargo:rerun-if-env-changed=LUNAR_LRELEASE");

    let lrelease = std::env::var_os("LUNAR_LRELEASE")
        .map(PathBuf::from)
        .or_else(|| {
            ["/usr/lib/qt6/bin/lrelease", "/usr/bin/lrelease6", "/usr/bin/lrelease"]
                .into_iter()
                .map(PathBuf::from)
                .find(|path| path.exists())
        });
    let Some(lrelease) = lrelease else {
        println!("cargo:warning=lrelease not found (install qt6-tools): the UI will be English only");
        return (None, languages);
    };

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("i18n");
    std::fs::create_dir_all(&out).unwrap();
    let mut files = String::new();
    let mut sources: Vec<PathBuf> = std::fs::read_dir("i18n")
        .map(|dir| dir.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    sources.sort();
    for path in sources {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some(language) = name.strip_prefix("lunar_").and_then(|n| n.strip_suffix(".ts")) else {
            continue;
        };
        let qm = out.join(format!("qml_{language}.qm"));
        let status = std::process::Command::new(&lrelease)
            .arg("-silent")
            .arg(&path)
            .arg("-qm")
            .arg(&qm)
            .status()
            .expect("run lrelease");
        assert!(status.success(), "lrelease failed for {}", path.display());
        files += &format!("    <file alias=\"qml_{language}.qm\">{}</file>\n", qm.display());
        languages.push(language.to_owned());
    }

    let qrc = out.join("translations.qrc");
    std::fs::write(
        &qrc,
        format!("<RCC>\n  <qresource prefix=\"/qt/qml/lunar/qml/i18n\">\n{files}  </qresource>\n</RCC>\n"),
    )
    .unwrap();
    (Some(qrc), languages)
}
