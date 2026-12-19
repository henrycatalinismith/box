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
/// Tries the well-known path if the variable is unset or out of date.
pub fn connect(name: &str) -> Option<UnixStream> {
    let var = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
    let mut mux = vec![json!({"kind": "zellij", "server": var("ZELLIJ_SESSION_NAME")?, "pane": var("ZELLIJ_PANE_ID")?})];
    if let (Some(tmux), Some(pane)) = (var("TMUX"), var("TMUX_PANE")) {
        mux.push(json!({"kind": "tmux", "server": tmux.split(',').next(), "pane": pane}));
    }
    let paths = std::env::var_os(osc508::SOCKET_ENV).map(Into::into).into_iter().chain(osc508::socket::well_known_path());
    let mut stream = paths.filter_map(|p: std::path::PathBuf| UnixStream::connect(p).ok()).next()?;
    send(&mut stream, json!({"t": "hello", "v": 1, "name": name, "pid": std::process::id(), "mux": mux}));
    Some(stream)
}

/// False if the terminal has gone.
pub fn send(stream: &mut UnixStream, line: Value) -> bool {
    stream.write_all(format!("{line}\n").as_bytes()).is_ok()
}

pub fn lines(stream: &UnixStream) -> impl Iterator<Item = Value> + use<> {
    let reader = BufReader::new(stream.try_clone().expect("clone socket"));
    reader.lines().map_while(Result::ok).filter_map(|l| serde_json::from_str(&l).ok())
}
