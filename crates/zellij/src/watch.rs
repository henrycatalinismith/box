//! Notice sessions starting, stopping and being renamed without running
//! `zellij list-sessions` to find out.
//!
//! Each running session has a socket in zellij's socket directory, named
//! by session id, and zellij keeps the names those ids go by in a SQLite
//! index. A kqueue on the directory and on the index's files says when
//! either changes, which is when the session list needs reading again.

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// List sessions at least this often even when nothing seems to have
/// changed, in case a change slipped past the watch.
const LIST_AT_LEAST_EVERY: Duration = Duration::from_secs(30);

/// Whether a change has been seen since the last listing. Starts set, so
/// the first poll lists.
static DIRTY: AtomicBool = AtomicBool::new(true);
static WATCHING: OnceLock<bool> = OnceLock::new();
/// The running sessions' names from the last listing, and when it was.
static LAST: Mutex<Option<(Vec<String>, Instant)>> = Mutex::new(None);

/// The running sessions' names from the last listing, if nothing has
/// changed since. Otherwise why they need listing again.
pub(crate) fn cached_names() -> Result<Vec<String>, &'static str> {
    if !*WATCHING.get_or_init(start) {
        return Err("unwatched");
    }
    if DIRTY.load(Ordering::Acquire) {
        return Err("changed");
    }
    let last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let Some((names, at)) = last.as_ref() else { return Err("first") };
    if at.elapsed() >= LIST_AT_LEAST_EVERY {
        return Err("safety-net");
    }
    Ok(names.clone())
}

/// Record a fresh listing. Call before reading the sessions, so a change
/// that lands while they're being listed marks the list dirty again
/// rather than being lost.
pub(crate) fn listing() {
    DIRTY.store(false, Ordering::Release);
}

pub(crate) fn listed(names: &[String]) {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((names.to_vec(), Instant::now()));
}

/// Start watching, or return false if there's nothing to watch: a socket
/// directory set with ZELLIJ_SOCKET_DIR (which also changes the index's
/// name), or a zellij that keeps them somewhere unexpected.
fn start() -> bool {
    let watching = start_watching();
    crate::debug::watching(watching);
    watching
}

fn start_watching() -> bool {
    if std::env::var_os("ZELLIJ_SOCKET_DIR").is_some() {
        return false;
    }
    let Some(home) = std::env::var_os("HOME") else { return false };
    // SAFETY: getuid can't fail.
    let uid = unsafe { libc::getuid() };
    let sockets = std::env::temp_dir().join(format!("zellij-{uid}/contract_version_1"));
    let index = Path::new(&home).join("Library/Caches/org.Zellij-Contributors.Zellij/contract_version_1");
    if !sockets.is_dir() {
        return false;
    }
    let paths = vec![
        sockets,
        index.join("session_index.sqlite"),
        index.join("session_index.sqlite-wal"),
    ];
    std::thread::spawn(move || watch(&paths));
    true
}

/// Mark the list dirty whenever any of `paths` changes. Files that don't
/// exist yet, or get replaced, are picked up again every so often.
fn watch(paths: &[PathBuf]) {
    // SAFETY: kqueue takes no arguments.
    let kq = unsafe { libc::kqueue() };
    if kq < 0 {
        DIRTY.store(true, Ordering::Release);
        return;
    }
    let mut fds: Vec<Option<i32>> = vec![None; paths.len()];
    loop {
        for (path, fd) in paths.iter().zip(fds.iter_mut()) {
            if fd.is_none() {
                *fd = open_watch(kq, path);
            }
        }
        let mut event: libc::kevent = unsafe { std::mem::zeroed() };
        let timeout = libc::timespec { tv_sec: LIST_AT_LEAST_EVERY.as_secs() as _, tv_nsec: 0 };
        // SAFETY: one event buffer of the length given.
        let n = unsafe { libc::kevent(kq, std::ptr::null(), 0, &mut event, 1, &timeout) };
        if n <= 0 {
            continue;
        }
        DIRTY.store(true, Ordering::Release);
        crate::debug::watch_change();
        if event.fflags & (libc::NOTE_DELETE | libc::NOTE_RENAME | libc::NOTE_REVOKE) != 0 {
            let gone = event.ident as i32;
            if let Some(fd) = fds.iter_mut().find(|fd| **fd == Some(gone)) {
                // SAFETY: a descriptor this thread opened. Closing it
                // removes its kevent.
                unsafe { libc::close(gone) };
                *fd = None;
            }
        }
    }
}

fn open_watch(kq: i32, path: &Path) -> Option<i32> {
    let c = CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    // SAFETY: a valid C string. O_EVTONLY opens it for notifications only,
    // so it doesn't stop the volume unmounting.
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_EVTONLY) };
    if fd < 0 {
        return None;
    }
    let change = libc::kevent {
        ident: fd as usize,
        filter: libc::EVFILT_VNODE,
        flags: libc::EV_ADD | libc::EV_CLEAR,
        // Not NOTE_ATTRIB: reading the directory or the index, as
        // list-sessions does, updates their access times, so every
        // listing would ask for another.
        fflags: libc::NOTE_WRITE | libc::NOTE_EXTEND | libc::NOTE_DELETE | libc::NOTE_RENAME | libc::NOTE_REVOKE,
        data: 0,
        udata: std::ptr::null_mut(),
    };
    // SAFETY: one change of the length given, no event buffer.
    let ok = unsafe { libc::kevent(kq, &change, 1, std::ptr::null_mut(), 0, std::ptr::null()) } == 0;
    if !ok {
        unsafe { libc::close(fd) };
        return None;
    }
    // A file that just appeared may hold a change made before it was
    // watched.
    DIRTY.store(true, Ordering::Release);
    Some(fd)
}
