//! Push updates from each session, instead of polling it.
//!
//! Box's plugin (`plugin/` in the repo) runs inside each session's zellij
//! server. Box keeps a `zellij pipe` open to it per session, and the
//! plugin writes the session's tabs, panes and client focus down the pipe
//! whenever they change. Until a session's pipe is up, or if it can't be
//! opened, the session is polled as before.

use std::collections::{HashMap, HashSet};
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::{Pane, Tab, assemble, resolve, session_flag, split_key, zellij_for};

/// How long to wait before opening a session's pipe again after it closed.
const RETRY_AFTER: Duration = Duration::from_secs(30);
/// The plugin answers a new subscriber straight away, so a pipe that has
/// sent nothing by now probably never will. It's closed and opened again
/// at once, which usually works.
const FIRST_UPDATE_WITHIN: Duration = Duration::from_secs(3);
/// After the first reopen, a pipe that keeps sending nothing waits twice
/// as long each time, up to this. Each attempt makes the server load the
/// plugin again, and reopening every few seconds has kept one at 200% CPU.
const SILENT_RETRY_MAX: Duration = Duration::from_secs(10 * 60);

const PIPE_NAME: &str = "box-events";

static PLUGIN: OnceLock<PathBuf> = OnceLock::new();
static ON_CHANGE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
static SUBSCRIPTIONS: Mutex<Option<HashMap<String, Subscription>>> = Mutex::new(None);
/// Sessions seen running the plugin in the background, from its config.
/// Others, started before it was there, would have `zellij pipe` launch
/// it as a floating pane instead, which gets no events, so they're polled.
static LOADED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// Sessions last polled with no client attached. zellij runs a plugin
/// once per client, so with none there's no plugin to answer the pipe,
/// and a pipe opened then stays silent even after a client attaches.
static DETACHED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

struct Subscription {
    child: Arc<Mutex<Option<Child>>>,
    /// The session's tabs, once the plugin has sent them.
    tabs: Arc<Mutex<Option<Vec<Tab>>>>,
    /// When the pipe closed, if it has.
    closed: Arc<Mutex<Option<Instant>>>,
    opened: Instant,
    /// Whether the plugin has sent anything yet.
    heard: Arc<std::sync::atomic::AtomicBool>,
    /// Closed for sending nothing, so it's opened again without waiting.
    silent: bool,
    /// How many times in a row the session's pipe was closed for sending
    /// nothing.
    silences: u32,
}

impl Subscription {
    fn retry_after(&self) -> Duration {
        match (self.silent, self.silences) {
            (false, _) => RETRY_AFTER,
            (true, 0 | 1) => Duration::ZERO,
            (true, n) => RETRY_AFTER.saturating_mul(1 << (n - 2).min(10)).min(SILENT_RETRY_MAX),
        }
    }
}

#[derive(Deserialize)]
struct Update {
    tabs: Vec<Tab>,
    panes: Vec<Pane>,
    clients: Vec<(bool, u64)>,
}

/// Turn push updates on, using the plugin at `wasm`. It's copied to
/// box's zellij directory and granted the permissions it asks for, so
/// zellij doesn't prompt for them. `on_change` is called, from another
/// thread, whenever a session's tabs change.
pub fn enable(wasm: &Path, on_change: impl Fn() + Send + Sync + 'static) -> Result<()> {
    let home = std::env::var_os("HOME").context("HOME isn't set")?;
    let home = Path::new(&home);
    let dir = home.join("Library/Application Support/box/zellij/plugins");
    std::fs::create_dir_all(&dir)?;
    let installed = dir.join("box-events.wasm");
    let bytes = std::fs::read(wasm).with_context(|| format!("reading {}", wasm.display()))?;
    if std::fs::read(&installed).ok().as_deref() != Some(&bytes[..]) {
        let tmp = installed.with_extension("wasm.tmp");
        std::fs::write(&tmp, &bytes)?;
        std::fs::rename(&tmp, &installed)?;
    }
    grant(&home.join("Library/Caches/org.Zellij-Contributors.Zellij/permissions.kdl"), &installed)?;
    // Pipes a Box that crashed left open. They ignore SIGTERM.
    let _ = std::process::Command::new("pkill")
        .args(["-9", "-f", "--", &format!("--name {PIPE_NAME} -- subscribe")])
        .status();
    let _ = PLUGIN.set(installed);
    let _ = ON_CHANGE.set(Box::new(on_change));
    Ok(())
}

/// The plugin as installed for local sessions, once push updates are on.
pub(crate) fn plugin() -> Option<&'static Path> {
    PLUGIN.get().map(PathBuf::as_path)
}

/// Close every session's pipe. They outlive Box otherwise.
pub fn close_all() {
    retain(&[]);
}

/// Add the plugin to zellij's cache of granted permissions.
fn grant(cache: &Path, plugin: &Path) -> Result<()> {
    let key = format!("{:?}", plugin.to_string_lossy());
    let old = std::fs::read_to_string(cache).unwrap_or_default();
    if old.lines().any(|l| l.trim_end().trim_end_matches('{').trim_end() == key) {
        return Ok(());
    }
    std::fs::create_dir_all(cache.parent().context("no cache dir")?)?;
    let mut new = old;
    if !new.is_empty() && !new.ends_with('\n') {
        new.push('\n');
    }
    new.push_str(&format!("{key} {{\n    ReadApplicationState\n    ReadCliPipes\n}}\n"));
    std::fs::write(cache, new)?;
    Ok(())
}

/// Note whether a session polled as `tabs` runs the plugin in the
/// background, which is what lets it push, and whether it has a client
/// for the plugin to run for.
pub(crate) fn note_polled(session: &str, tabs: &[Tab], attached: bool) {
    let mut detached = DETACHED.lock().unwrap_or_else(|e| e.into_inner());
    let detached = detached.get_or_insert_with(HashSet::new);
    if attached {
        detached.remove(session);
    } else {
        detached.insert(session.to_string());
    }
    let loaded = tabs.iter().flat_map(|t| &t.panes).any(|p| {
        p.is_plugin && !p.is_floating && p.plugin_url.as_deref().is_some_and(|u| u.ends_with("box-events.wasm"))
    });
    let mut set = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    let set = set.get_or_insert_with(HashSet::new);
    if loaded {
        set.insert(session.to_string());
    } else {
        set.remove(session);
    }
}

/// The session's tabs as last pushed by its plugin, or None if push
/// updates aren't available for it (yet). Opens the session's pipe if
/// it isn't open.
pub(crate) fn tabs(session: &str) -> Option<Vec<Tab>> {
    let plugin = PLUGIN.get()?;
    // Remote sessions run the copy of the plugin `remote::sync` put on
    // their host.
    let url = match split_key(session).0 {
        Some(host) => crate::remote::plugin_url(&host)?,
        None => format!("file:{}", plugin.to_string_lossy()),
    };
    if !LOADED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(session)) {
        return None;
    }
    if DETACHED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(session)) {
        return None;
    }
    let mut subs = SUBSCRIPTIONS.lock().unwrap_or_else(|e| e.into_inner());
    let subs = subs.get_or_insert_with(HashMap::new);
    if let Some(sub) = subs.get_mut(session) {
        match *sub.closed.lock().unwrap_or_else(|e| e.into_inner()) {
            None => {
                if !sub.heard.load(std::sync::atomic::Ordering::Relaxed) && sub.opened.elapsed() >= FIRST_UPDATE_WITHIN {
                    // Killing it ends the pipe's thread, which marks it
                    // closed, and the next call opens it again.
                    crate::debug::pipe_silent(session);
                    if let Some(child) = sub.child.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                        let _ = child.kill();
                    }
                    sub.silent = true;
                    sub.silences += 1;
                    return None;
                }
                return sub.tabs.lock().unwrap_or_else(|e| e.into_inner()).clone();
            }
            Some(at) if at.elapsed() < sub.retry_after() => return None,
            Some(_) => {}
        }
    }
    let silences = subs.get(session).filter(|s| s.silent).map_or(0, |s| s.silences);
    subs.insert(session.to_string(), subscribe(session, url, silences));
    None
}

/// Close the pipes of sessions not in `names`, e.g. ones that were
/// killed or renamed.
pub(crate) fn retain(names: &[String]) {
    crate::debug::pipes_retain(names);
    let mut subs = SUBSCRIPTIONS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(subs) = subs.as_mut() else { return };
    subs.retain(|name, sub| {
        let keep = names.contains(name);
        if !keep && let Some(mut child) = sub.child.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        keep
    });
}

/// Sessions seen running the plugin, for diagnostics.
pub(crate) fn loaded() -> Vec<String> {
    let mut names: Vec<String> =
        LOADED.lock().unwrap_or_else(|e| e.into_inner()).iter().flatten().cloned().collect();
    names.sort();
    names
}

fn subscribe(session: &str, url: String, silences: u32) -> Subscription {
    let sub = Subscription {
        child: Arc::new(Mutex::new(None)),
        tabs: Arc::new(Mutex::new(None)),
        closed: Arc::new(Mutex::new(None)),
        opened: Instant::now(),
        heard: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        silent: false,
        silences,
    };
    let (child_slot, tabs, closed, heard) = (sub.child.clone(), sub.tabs.clone(), sub.closed.clone(), sub.heard.clone());
    let session = session.to_string();
    crate::debug::pipe_opening(&session);
    std::thread::spawn(move || {
        use std::os::unix::process::CommandExt;
        let (mut cmd, name) = zellij_for(&session);
        // With a payload, rather than stdin, the pipe stays open for as
        // long as the plugin holds it.
        cmd.arg(session_flag(name)).args(["pipe", "--plugin", &url, "--name", PIPE_NAME, "--", "subscribe"]);
        let spawned = resolve(&cmd)
            .0
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn();
        let mut because = "the pipe ended".to_string();
        match spawned {
            Ok(mut child) => {
                let stdout = child.stdout.take();
                *child_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
                for line in stdout.map(std::io::BufReader::new).into_iter().flat_map(|r| r.lines()) {
                    let Ok(line) = line else { break };
                    heard.store(true, std::sync::atomic::Ordering::Relaxed);
                    let Ok(update) = serde_json::from_str::<Update>(&line) else {
                        crate::debug::count("pipe.bad-update");
                        continue;
                    };
                    if update.tabs.is_empty() {
                        continue;
                    }
                    crate::debug::pipe_update(&session);
                    let new = assemble(update.tabs, update.panes, &update.clients);
                    *tabs.lock().unwrap_or_else(|e| e.into_inner()) = Some(new);
                    if let Some(on_change) = ON_CHANGE.get() {
                        on_change();
                    }
                }
                match child_slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    Some(mut child) => {
                        let _ = child.kill();
                        if let Ok(status) = child.wait() {
                            because = format!("the pipe ended ({status})");
                        }
                    }
                    None => because = "closed by Box".into(),
                }
            }
            Err(e) => because = format!("couldn't start: {e}"),
        }
        crate::debug::pipe_closed(&session, &because);
        *tabs.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *closed.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    });
    sub
}
