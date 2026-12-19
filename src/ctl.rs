//! The control socket: how other programs steer a running viewer.
//!
//! Each viewer listens on a Unix socket named after its Rex pane. A request
//! is one line, `command<TAB>argument`. The reply is text, ending when the
//! viewer closes the connection.

use crate::image::cache_dir;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

pub enum Event {
    Input(Vec<u8>),
    InputClosed,
    Control(String, Sender<String>),
    /// A remote image finished downloading, or failed to.
    Fetched(String, Result<PathBuf, String>),
}

fn run_dir(app: &str) -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir).join(app),
        None => cache_dir(app).join("run"),
    }
}

/// A short name for a pane: the tail of its Rex block ID. Socket paths have
/// a tight length limit, so the full ID is not used.
pub fn pane_key(id: &str) -> String {
    let hex: String = id.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    hex[hex.len().saturating_sub(12)..].to_lowercase()
}

/// The name of this process's socket: its Rex pane, or its process ID
/// outside Rex.
pub fn own_key() -> String {
    match std::env::var("REX_BLOCK") {
        Ok(id) if !pane_key(&id).is_empty() => pane_key(&id),
        _ => format!("pid{}", std::process::id()),
    }
}

/// Starts listening and forwards each request to the viewer's event loop.
/// Returns the socket path so it can be removed on exit.
pub fn serve(app: &str, tx: Sender<Event>) -> std::io::Result<PathBuf> {
    let dir = run_dir(app);
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let path = dir.join(format!("{}.sock", own_key()));
    let _ = std::fs::remove_file(&path);
    // A viewer whose pane was closed leaves its socket behind; clear those.
    for entry in std::fs::read_dir(&dir)?.flatten() {
        let other = entry.path();
        if other.extension().is_some_and(|x| x == "sock") {
            if let Err(e) = UnixStream::connect(&other) {
                if e.kind() == std::io::ErrorKind::ConnectionRefused {
                    let _ = std::fs::remove_file(&other);
                }
            }
        }
    }
    let listener = UnixListener::bind(&path)?;
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut line = String::new();
            let mut reader = BufReader::new((&stream).take(64 * 1024));
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let (reply_tx, reply_rx) = mpsc::channel();
            if tx.send(Event::Control(line.trim_end_matches(['\r', '\n']).to_string(), reply_tx)).is_err() {
                break;
            }
            let reply = reply_rx.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| "err\ttimed out".into());
            let _ = stream.write_all(reply.as_bytes());
            let _ = stream.write_all(b"\n");
        }
    });
    Ok(path)
}

fn try_send(path: &Path, request: &str) -> std::io::Result<String> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(6)))?;
    stream.write_all(request.as_bytes())?;
    stream.write_all(b"\n")?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    Ok(reply.trim_end().to_string())
}

/// Sends a request to the viewer in `pane`, or to the most recently started
/// one. Sockets left behind by viewers that have gone are cleaned up.
pub fn send(app: &str, pane: Option<&str>, request: &str) -> Result<String, String> {
    let dir = run_dir(app);
    let mut sockets: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&dir)
        .map_err(|_| "no viewer is running".to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "sock"))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .collect();
    sockets.sort_by(|a, b| b.0.cmp(&a.0));

    if let Some(pane) = pane {
        let key = pane_key(pane);
        sockets.retain(|(_, p)| {
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            !key.is_empty() && stem.ends_with(&key)
        });
        if sockets.is_empty() {
            return Err(format!("no viewer is running in pane {pane}"));
        }
    }
    for (_, path) in &sockets {
        match try_send(path, request) {
            Ok(reply) => return Ok(reply),
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                let _ = std::fs::remove_file(path);
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("no viewer is running".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pane_keys_are_short_and_stable() {
        assert_eq!(pane_key("block:01a28edb-7bdb-7f07-afff-2ac47c54bd30"), "2ac47c54bd30");
        assert_eq!(pane_key("54bd30"), "54bd30");
        assert_eq!(pane_key(""), "");
    }
}
