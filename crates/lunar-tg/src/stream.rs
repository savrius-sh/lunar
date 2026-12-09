//! Plays videos while they download. A small HTTP server on 127.0.0.1 hands
//! Qt's media player the bytes of a TDLib file as they arrive; the player asks
//! for ranges (seeking), and each answer asks TDLib for a few megabytes ahead of
//! where it reads, so only what is watched gets downloaded, like on YouTube.
//! The player reads as fast as it is fed, so answers are paced to stay about
//! `LEAD` of playback ahead (the video's byte rate comes from its duration).
//!
//! URLs carry a random token, so other local programs cannot read files by id.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use tdlib_rs::{enums, functions};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// How far ahead of the player TDLib downloads.
const LOOKAHEAD: i64 = 4 << 20;
/// Most bytes sent at once.
const CHUNK: i64 = 256 << 10;
/// How much playback to keep buffered ahead (plus `CHUNK`s to start with).
const LEAD: Duration = Duration::from_secs(30);
/// Bytes sent right away before pacing starts.
const HEAD_START: i64 = 2 << 20;
/// Give up on a range when nothing arrives for this long.
const STALL: Duration = Duration::from_secs(60);

type ClientId = Arc<dyn Fn() -> i32 + Send + Sync>;

/// (port, token) once the server listens.
static SERVER: OnceLock<(u16, String)> = OnceLock::new();

/// Files being served to a player right now, with how many requests serve each.
fn playing() -> &'static std::sync::Mutex<std::collections::HashMap<i32, usize>> {
    static PLAYING: OnceLock<std::sync::Mutex<std::collections::HashMap<i32, usize>>> = OnceLock::new();
    PLAYING.get_or_init(Default::default)
}

/// A player is reading this file: its partly downloaded data must stay.
pub fn is_playing(file_id: i32) -> bool {
    playing().lock().unwrap().contains_key(&file_id)
}

/// Marks a file as playing while it lives.
struct Playing(i32);

impl Playing {
    fn new(file_id: i32) -> Self {
        *playing().lock().unwrap().entry(file_id).or_default() += 1;
        Playing(file_id)
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        let mut playing = playing().lock().unwrap();
        if let Some(count) = playing.get_mut(&self.0) {
            *count -= 1;
            if *count == 0 {
                playing.remove(&self.0);
            }
        }
    }
}

/// Starts the server on the runtime; `client_id` gives the current TDLib client.
pub fn start(runtime: &tokio::runtime::Runtime, client_id: impl Fn() -> i32 + Send + Sync + 'static) {
    let client_id: ClientId = Arc::new(client_id);
    let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0"));
    let Ok(listener) = listener else { return };
    let Ok(address) = listener.local_addr() else { return };
    let _ = SERVER.set((address.port(), token()));
    runtime.spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            tokio::spawn(answer(socket, client_id.clone()));
        }
    });
}

/// The address to play a TDLib file from while it downloads; "" without a server.
/// `duration`: seconds, for pacing (0: unknown, send as fast as it comes).
pub fn url(file_id: i32, duration: i32) -> String {
    match SERVER.get() {
        Some((port, token)) if file_id != 0 => format!("http://127.0.0.1:{port}/{token}/{file_id}/{}", duration.max(0)),
        _ => String::new(),
    }
}

fn token() -> String {
    let part = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", part(), part())
}

/// One request: `GET /<token>/<file id>/<duration>` with an optional `Range: bytes=a-b`.
async fn answer(mut socket: TcpStream, client_id: ClientId) {
    let Some(head) = read_head(&mut socket).await else { return };
    let mut lines = head.lines();
    let mut first = lines.next().unwrap_or_default().split(' ');
    let method = first.next().unwrap_or_default();
    let target = first.next().unwrap_or_default();
    let range = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case("range"))
        .map(|(_, value)| value.trim().to_owned());

    let token = SERVER.get().map(|(_, t)| t.as_str()).unwrap_or_default();
    let mut parts = target.strip_prefix('/').unwrap_or_default().split('/');
    let file_id = (parts.next() == Some(token)).then(|| parts.next()).flatten().and_then(|id| id.parse::<i32>().ok());
    let duration: i64 = parts.next().and_then(|d| d.parse().ok()).unwrap_or(0);
    let Some(file_id) = file_id.filter(|_| method == "GET" || method == "HEAD") else {
        let _ = socket.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        return;
    };
    let client = client_id();
    let size = match functions::get_file(file_id, client).await {
        Ok(enums::File::File(f)) if f.size > 0 => f.size,
        Ok(enums::File::File(f)) if f.expected_size > 0 => f.expected_size,
        _ => 0,
    };
    if size == 0 {
        let _ = socket.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        return;
    }

    let (start, end) = range.as_deref().and_then(|r| parse_range(r, size)).unwrap_or((0, size - 1));
    if start >= size || start > end {
        let reply = format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{size}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let _ = socket.write_all(reply.as_bytes()).await;
        return;
    }
    let status = if range.is_some() { "206 Partial Content" } else { "200 OK" };
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: video/mp4\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{size}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        end - start + 1
    );
    if socket.write_all(reply.as_bytes()).await.is_err() || method == "HEAD" {
        return;
    }
    let byte_rate = if duration > 0 { size / duration } else { 0 };
    send_range(&mut socket, client, file_id, size, byte_rate, start, end).await;
}

async fn read_head(socket: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut buf = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = socket.read(&mut buf).await.ok()?;
        if n == 0 || head.len() > 16 << 10 {
            return None;
        }
        head.extend_from_slice(&buf[..n]);
    }
    String::from_utf8(head).ok()
}

/// "bytes=a-b", "bytes=a-" or "bytes=-n" → (first, last) byte.
fn parse_range(value: &str, size: i64) -> Option<(i64, i64)> {
    let (from, to) = value.strip_prefix("bytes=")?.split(',').next()?.split_once('-')?;
    let (from, to) = (from.trim(), to.trim());
    if from.is_empty() {
        let n: i64 = to.parse().ok()?;
        return Some(((size - n).max(0), size - 1));
    }
    let from: i64 = from.parse().ok()?;
    let to = if to.is_empty() { size - 1 } else { to.parse::<i64>().ok()?.min(size - 1) };
    Some((from, to))
}

/// Sends bytes `start..=end` as TDLib downloads them, keeping it `LOOKAHEAD`
/// ahead, and no more than `LEAD` of playback ahead of what the player has had
/// time to play (`byte_rate`: bytes a second, 0 for no pacing). Stops when the
/// player hangs up (it seeks with a new request).
async fn send_range(socket: &mut TcpStream, client: i32, file_id: i32, size: i64, byte_rate: i64, start: i64, end: i64) {
    let _playing = Playing::new(file_id);
    let began = Instant::now();
    let mut pos = start;
    // Where the last download request started: asking again only moves on.
    let mut asked_from = -1;
    let mut last_progress = Instant::now();
    while pos <= end {
        if byte_rate > 0 {
            let budget = HEAD_START + byte_rate * (began.elapsed() + LEAD).as_secs() as i64;
            if pos - start >= budget {
                tokio::time::sleep(Duration::from_millis(250)).await;
                last_progress = Instant::now();
                continue;
            }
        }
        let available = match functions::get_file_downloaded_prefix_size(file_id, pos, client).await {
            Ok(enums::FileDownloadedPrefixSize::FileDownloadedPrefixSize(p)) => p.size,
            Err(_) => 0,
        };
        let ahead_from = pos + available;
        if available < LOOKAHEAD / 2 && ahead_from < size && ahead_from != asked_from {
            // Not synchronous: TDLib reports progress, we poll the prefix.
            if functions::download_file(file_id, 32, ahead_from, LOOKAHEAD, false, client).await.is_err() {
                return;
            }
            asked_from = ahead_from;
        }
        if available == 0 {
            if last_progress.elapsed() > STALL {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        }
        let count = available.min(CHUNK).min(end + 1 - pos);
        let Some(bytes) = read_local(client, file_id, pos, count).await else {
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        };
        if bytes.is_empty() || socket.write_all(&bytes).await.is_err() {
            return;
        }
        pos += bytes.len() as i64;
        last_progress = Instant::now();
    }
}

/// Bytes of the local file. TDLib writes downloaded parts at their offsets, and
/// moves the file when it is complete, so the path is looked up each time.
async fn read_local(client: i32, file_id: i32, offset: i64, count: i64) -> Option<Vec<u8>> {
    let enums::File::File(file) = functions::get_file(file_id, client).await.ok()?;
    let path = file.local.path;
    if path.is_empty() {
        return None;
    }
    tokio::task::spawn_blocking(move || {
        let mut f = std::fs::File::open(path).ok()?;
        f.seek(SeekFrom::Start(offset as u64)).ok()?;
        let mut bytes = vec![0u8; count as usize];
        let mut read = 0;
        while read < bytes.len() {
            match f.read(&mut bytes[read..]) {
                Ok(0) => break,
                Ok(n) => read += n,
                Err(_) => return None,
            }
        }
        bytes.truncate(read);
        Some(bytes)
    })
    .await
    .ok()?
}

#[cfg(test)]
mod tests {
    use super::parse_range;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(parse_range("bytes=90-200", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("items=0-1", 100), None);
    }
}
