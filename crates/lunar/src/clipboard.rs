//! Files and pictures on the clipboard, from C++: cxx-qt-lib has no QClipboard.

#[cxx::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("lunar/include/clipboard.h");

        #[cxx_name = "lunarClipboardFiles"]
        fn clipboard_files(dir: &str) -> String;
    }
}

/// Local paths of files on the clipboard; a copied picture is saved under
/// Lunar's data folder first. Empty when the clipboard holds no files.
pub fn files() -> Vec<String> {
    let dir = lunar_tg::data_dir().join("pasted");
    ffi::clipboard_files(&dir.to_string_lossy())
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}
