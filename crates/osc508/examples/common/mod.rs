//! Shared by the examples: a raw terminal and finding Box's socket.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

use serde_json::{Value, json};

/// Puts the terminal in raw mode until dropped.
pub struct Raw(libc::termios);

impl Raw {
    pub fn new() -> Option<Self> {
        unsafe {
            let mut old = std::mem::zeroed();
            if libc::tcgetattr(0, &mut old) != 0 {
                return None;
            }
            let mut raw = old;
            libc::cfmakeraw(&mut raw);
            libc::tcsetattr(0, libc::TCSANOW, &raw);
            Some(Self(old))
        }
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &self.0) };
    }
}

pub fn size() -> (u16, u16) {
    unsafe {
        let mut size: libc::winsize = std::mem::zeroed();
        libc::ioctl(1, libc::TIOCGWINSZ, &mut size);
        (size.ws_col.max(20), size.ws_row.max(10))
    }
}

/// Connects to the terminal's socket and says which zellij pane this is.
/// Sessions older than Box's OSC 508 support lack the variable, so Box's
/// usual path is tried too.
pub fn connect(name: &str) -> Option<UnixStream> {
    let session = std::env::var("ZELLIJ_SESSION_NAME").ok()?;
    let pane = std::env::var("ZELLIJ_PANE_ID").ok()?;
    let path = std::env::var(osc508::SOCKET_ENV).ok().or_else(|| {
        Some(format!("{}/Library/Application Support/box/osc508/osc508.sock", std::env::var("HOME").ok()?))
    })?;
    let mut stream = UnixStream::connect(path).ok()?;
    send(&mut stream, json!({"t": "hello", "v": 1, "name": name, "pid": std::process::id(), "mux": "zellij", "session": session, "pane": pane}));
    Some(stream)
}

pub fn send(stream: &mut UnixStream, line: Value) {
    let _ = stream.write_all(format!("{line}\n").as_bytes());
}

pub fn lines(stream: &UnixStream) -> impl Iterator<Item = Value> + use<> {
    let reader = BufReader::new(stream.try_clone().expect("clone socket"));
    reader.lines().map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok())
}
