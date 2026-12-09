//! One Lunar per data folder. TDLib locks its database, so a second copy could
//! only show "Can't lock file". Instead, the first copy listens on a socket in
//! the data folder; a later launch asks it to show its window and exits, as
//! Telegram Desktop does.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Mutex;

/// What `claim` found.
pub enum Claim {
    /// No other copy: this one runs (and listens).
    First,
    /// Another copy runs and was told (unless `quiet`) to show its window.
    Other,
}

/// The listener, until `Desktop` takes it to wait for later launches.
static LISTENER: Mutex<Option<UnixListener>> = Mutex::new(None);

/// The word a later launch sends.
const SHOW: &str = "show";

fn socket_path() -> PathBuf {
    lunar_tg::data_dir().join("instance.sock")
}

/// Becomes the running copy, or hands over to the one already running.
/// `quiet` (a login launch, `--hidden`): the running copy stays as it is.
pub fn claim(quiet: bool) -> Claim {
    let path = socket_path();
    if let Ok(mut other) = UnixStream::connect(&path) {
        if !quiet {
            let _ = writeln!(other, "{SHOW}");
        }
        return Claim::Other;
    }
    // Nobody answers: a socket left by a copy that crashed, or none at all.
    let _ = std::fs::remove_file(&path);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match UnixListener::bind(&path) {
        Ok(listener) => *LISTENER.lock().unwrap() = Some(listener),
        // Lunar still works, only without the hand-over.
        Err(e) => eprintln!("lunar: {}: {e}", path.display()),
    }
    Claim::First
}

/// Calls `show` (on a thread of its own) whenever a later launch asks for the
/// window. Only the first call gets the listener.
pub fn listen(show: impl Fn() + Send + 'static) {
    let Some(listener) = LISTENER.lock().unwrap().take() else { return };
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            if BufReader::new(stream).read_line(&mut line).is_ok() && line.trim() == SHOW {
                show();
            }
        }
    });
}

/// The socket goes with the copy that made it.
/// Call only in the copy that `claim` made the first.
pub fn release() {
    let _ = std::fs::remove_file(socket_path());
}
