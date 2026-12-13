//! Always-on diagnostics for working out what's wrong with zellij.
//!
//! Every zellij process Box runs is recorded with how long it took and how
//! it ended, alongside the state of each session's push pipe, the session
//! watch, and the zellij servers running on this machine. All of it goes
//! to `~/Library/Application Support/box/debug/`:
//!
//! - `state.json`: a snapshot rewritten every couple of seconds, with a
//!   `problems` list summing up anything that looks wrong.
//! - `calls.jsonl`: one line per zellij call.
//! - `events.jsonl`: pipes opening and closing, session lists dropped, etc.
//!
//! The files are there for scripts and agents (see `scripts/debug.sh`), and
//! keep being written while Box's window is busy. Names given in renames
//! and the directories new tabs and panes open in are left out.
//!
//! `BOX_DEBUG_FAULTS` slows down or hangs chosen calls, to reproduce a
//! stuck server on purpose. It's a comma-separated list of
//! `<command>[@<session>]=<ms>|hang`, where `<command>` is matched against
//! the start of the call's command, e.g.
//! `BOX_DEBUG_FAULTS='action go-to-tab-by-id=3000,list-sessions=1500,action list-tabs@box=hang'`.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// How long calls are kept in memory, for the stats in `state.json`.
const KEEP_FOR: Duration = Duration::from_secs(600);
/// A cap on the calls kept, however busy things get.
const KEEP_MAX: usize = 20_000;
const KEEP_EVENTS: usize = 500;
/// Calls and events kept for `box:debug`'s log.
const KEEP_LOG: usize = 5_000;
/// Log files are moved to `<name>.1` once they reach this size.
const LOG_LIMIT: u64 = 5 * 1024 * 1024;
const WRITE_EVERY: Duration = Duration::from_secs(2);
/// How often the zellij processes on the machine are looked at.
const SCAN_EVERY: Duration = Duration::from_secs(30);
/// A server using more CPU than this between scans counts as a problem.
const BUSY_SERVER_CPU: f64 = 50.0;
/// A pipe reopened this many times without the plugin sending anything
/// counts as a problem.
const SILENT_PIPE_PROBLEM: u32 = 3;
/// Calls slower than this count as slow in `problems`.
const SLOW_CALL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Ok,
    /// zellij exited with an error.
    Failed,
    /// Killed at its deadline.
    TimedOut,
    /// Couldn't be started at all.
    SpawnFailed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Call {
    /// Unix time in milliseconds when it started.
    pub at: u64,
    pub session: Option<String>,
    pub host: Option<String>,
    /// zellij's arguments, minus `--config` and `--session`.
    pub command: String,
    pub took_ms: u64,
    pub outcome: Outcome,
    /// stderr or the error, for calls that didn't work.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Set when `BOX_DEBUG_FAULTS` delayed or hung it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault: Option<String>,
}

impl Call {
    /// The command without its arguments, e.g. `action list-tabs`, for
    /// grouping calls.
    pub fn kind(&self) -> String {
        let mut words = self.command.split_whitespace();
        match words.next() {
            Some("action") => format!("action {}", words.next().unwrap_or("")),
            Some(w) => w.to_string(),
            None => String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub at: u64,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    pub detail: String,
}

/// What the app knows about each session and its own state, which this
/// crate can't see. Set with `set_app`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct AppState {
    pub active: Option<String>,
    pub window_active: bool,
    /// Edits made in the app; session lists fetched before the latest
    /// one are dropped.
    pub edits: u64,
    pub tab_switches_in_flight: usize,
    pub frozen: bool,
    pub poll_error: Option<String>,
    pub error: Option<String>,
    pub slow_zellij_note: Option<String>,
    pub sessions: Vec<AppSession>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct AppSession {
    pub name: String,
    pub tabs: usize,
    pub panes: usize,
    /// Started in the app but not listed by zellij yet.
    pub pending: bool,
    /// Its last read failed.
    pub stale: bool,
    pub failed_reads: u32,
    /// Shown as not responding.
    pub stuck: bool,
    pub last_read_secs_ago: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct InFlight {
    pub command: String,
    pub session: Option<String>,
    pub running_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Pipe {
    pub session: String,
    /// `opening`, `open` or `closed`.
    pub state: &'static str,
    pub opened_at: u64,
    pub last_update: Option<u64>,
    pub updates: u64,
    pub closed_at: Option<u64>,
    pub closed_because: Option<String>,
    /// Times in a row the pipe was closed for sending nothing and
    /// reopened.
    pub silent_in_a_row: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Watch {
    /// Whether the socket directory is being watched. Without it, every
    /// poll runs `zellij list-sessions`.
    pub watching: Option<bool>,
    pub changes_seen: u64,
    pub last_change: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Listing {
    pub at: u64,
    pub took_ms: u64,
    pub running: Vec<String>,
    /// Sessions zellij lists as exited. A server that has stopped
    /// accepting connections is listed as exited while still running.
    pub exited: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Server {
    pub pid: i32,
    pub socket: String,
    /// The session's name, from zellij's session index.
    pub session: Option<String>,
    /// `running` or `exited` as zellij last listed it, or `unlisted`.
    pub listed_as: &'static str,
    /// Whether its socket is in the directory Box's zellij uses. Servers
    /// elsewhere (another `ZELLIJ_SOCKET_DIR`) can't be reached by Box.
    pub own_socket_dir: bool,
    pub elapsed: String,
    pub threads: Option<i32>,
    pub open_files: Option<usize>,
    pub cpu_secs: Option<f64>,
    /// CPU use between the last two scans, where 100 is one core.
    pub cpu_percent: Option<f64>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Process {
    pub pid: i32,
    pub ppid: i32,
    pub elapsed: String,
    pub kind: &'static str,
    pub command: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub count: usize,
    pub failed: usize,
    pub timed_out: usize,
    pub p50_ms: u64,
    pub p95_ms: u64,
    pub max_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Env {
    pub box_pid: u32,
    pub box_started_at: u64,
    pub zellij_path: Option<String>,
    pub zellij_version: Option<String>,
    pub path: Option<String>,
    pub open_file_limit: (u64, u64),
    pub socket_dir: Option<String>,
    pub zellij_socket_dir_env: Option<String>,
    pub plugin: Option<String>,
    pub faults: Option<String>,
    pub debug_dir: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    pub written_at: u64,
    /// Anything that looks wrong, worst first. Empty when all is well.
    pub problems: Vec<String>,
    pub env: Env,
    pub app: Option<AppState>,
    pub in_flight: Vec<InFlight>,
    pub stats_1m: BTreeMap<String, Stats>,
    pub stats_10m: BTreeMap<String, Stats>,
    /// The slowest calls of the last 10 minutes.
    pub slowest: Vec<Call>,
    pub recent_failures: Vec<Call>,
    pub recent_calls: Vec<Call>,
    pub pipes: Vec<Pipe>,
    /// Sessions seen running Box's plugin, which can push their changes.
    pub plugin_loaded: Vec<String>,
    pub watch: Watch,
    pub listing: Option<Listing>,
    pub servers: Vec<Server>,
    /// Box's own zellij children by kind.
    pub children: BTreeMap<String, usize>,
    /// Box-started zellij clients and queries whose parent has gone.
    pub orphans: Vec<Process>,
    pub counters: BTreeMap<String, u64>,
    pub recent_events: Vec<Event>,
}

/// A line in the log `box:debug` shows.
#[derive(Clone, Debug)]
pub enum Entry {
    Call(Call),
    Event(Event),
}

impl Entry {
    pub fn at(&self) -> u64 {
        match self {
            Entry::Call(c) => c.at,
            Entry::Event(e) => e.at,
        }
    }
}

/// One session's p95 call time over the last few minutes, for the
/// latency graph.
#[derive(Clone, Debug)]
pub struct Latency {
    /// The session, or `None` for calls that aren't about one (e.g.
    /// `list-sessions`).
    pub session: Option<String>,
    /// p95 in ms for each interval, oldest first; `None` where there
    /// were no calls.
    pub p95_ms: Vec<Option<u64>>,
    /// Calls in each interval.
    pub calls: Vec<usize>,
    /// Calls in each interval that failed or timed out.
    pub failed: Vec<usize>,
}

/// What the latency graph shows: each session's p95 call time in fixed
/// intervals, and when Box started and stopped in that time.
#[derive(Clone, Debug, Default)]
pub struct LatencyGraph {
    /// Unix ms where the first interval starts and the last one ends.
    pub start: u64,
    pub end: u64,
    pub series: Vec<Latency>,
    pub markers: Vec<Marker>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    Started,
    /// Box quit, or, for one that crashed, the last thing it recorded.
    Stopped,
}

#[derive(Clone, Copy, Debug)]
pub struct Marker {
    pub at: u64,
    pub kind: MarkerKind,
}

#[derive(Default)]
struct State {
    calls: VecDeque<Call>,
    /// Calls earlier Boxes recorded in the last `KEEP_FOR`, read from
    /// `calls.jsonl` on starting. Only the latency graph uses them.
    history: Vec<Call>,
    markers: Vec<Marker>,
    events: VecDeque<Event>,
    /// Calls and events since Box started, up to `KEEP_LOG`.
    log: VecDeque<Entry>,
    /// Bumped whenever `log` changes.
    log_version: u64,
    in_flight: HashMap<u64, (String, Option<String>, Instant)>,
    next_id: u64,
    pipes: BTreeMap<String, Pipe>,
    watch: Watch,
    listing: Option<Listing>,
    app: Option<AppState>,
    scan: Scan,
    counters: BTreeMap<String, u64>,
}

#[derive(Default, Clone)]
struct Scan {
    servers: Vec<Server>,
    children: BTreeMap<String, usize>,
    orphans: Vec<Process>,
    at: Option<Instant>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
static STARTED: LazyLock<(Instant, u64)> = LazyLock::new(|| (Instant::now(), now_ms()));
static ENV: OnceLock<Env> = OnceLock::new();
static FAULTS: LazyLock<Vec<Fault>> = LazyLock::new(parse_faults);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Where the debug files go.
pub fn dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let home = std::env::var_os("HOME")?;
    Some(Path::new(&home).join("Library/Application Support/box/debug"))
}

/// Start writing `state.json` in the background.
pub fn start() {
    LazyLock::force(&STARTED);
    if let Some(dir) = dir() {
        let _ = std::fs::create_dir_all(&dir);
    }
    event("box-started", None, format!("pid {}", std::process::id()));
    std::thread::Builder::new()
        .name("box-debug".into())
        .spawn(|| {
            let _ = ENV.set(environment());
            if let Some(dir) = dir() {
                load_history(&dir);
            }
            let mut scanned: Option<Instant> = None;
            // Problems already logged, without their numbers, so one whose
            // numbers keep changing (a call's running time) is logged once.
            let mut known: std::collections::HashSet<String> = Default::default();
            loop {
                if scanned.is_none_or(|t| t.elapsed() >= SCAN_EVERY) {
                    let prev = state().scan.clone();
                    let scan = scan(&prev);
                    state().scan = scan;
                    scanned = Some(Instant::now());
                }
                let snap = snapshot();
                let key = |p: &str| p.chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
                let now: std::collections::HashSet<String> = snap.problems.iter().map(|p| key(p)).collect();
                for problem in &snap.problems {
                    if !known.contains(&key(problem)) {
                        event("problem", None, problem.clone());
                    }
                }
                known = now;
                if let Some(dir) = dir()
                    && let Ok(json) = serde_json::to_vec_pretty(&snap)
                {
                    let tmp = dir.join("state.json.tmp");
                    if std::fs::write(&tmp, json).is_ok() {
                        let _ = std::fs::rename(&tmp, dir.join("state.json"));
                    }
                }
                std::thread::sleep(WRITE_EVERY);
            }
        })
        .ok();
}

/// A call that has started. Hand it back to `end`.
pub(crate) struct Started {
    id: u64,
    at: u64,
    since: Instant,
    pub(crate) session: Option<String>,
    pub(crate) host: Option<String>,
    pub(crate) command: String,
}

/// Record that `cmd`, a `zellij()` command, is about to run.
pub(crate) fn begin(cmd: &Command) -> Started {
    let host = cmd
        .get_envs()
        .find(|(k, _)| *k == crate::HOST_ENV)
        .and_then(|(_, v)| v)
        .map(|v| v.to_string_lossy().into_owned());
    let mut session = None;
    let mut words = Vec::new();
    let mut args = cmd.get_args().map(|a| a.to_string_lossy().into_owned());
    let mut renaming = false;
    while let Some(arg) = args.next() {
        if arg == "--config" {
            args.next();
        } else if arg == "--cwd" {
            args.next();
            words.extend([arg, "<dir>".into()]);
        } else if renaming && arg == "--" {
            // Everything after is the new name.
            words.extend([arg, "<name>".into()]);
            break;
        } else if let Some(name) = arg.strip_prefix("--session=") {
            session = Some(match &host {
                Some(host) => crate::remote_key(host, name),
                None => name.to_string(),
            });
        } else {
            renaming |= arg.starts_with("rename-");
            words.push(arg);
        }
    }
    let mut command = words.join(" ");
    truncate(&mut command, 160);
    let mut st = state();
    st.next_id += 1;
    let id = st.next_id;
    st.in_flight.insert(id, (command.clone(), session.clone(), Instant::now()));
    Started { id, at: now_ms(), since: Instant::now(), session, host, command }
}

/// Record how a call ended.
pub(crate) fn finish(call: Started, outcome: Outcome, detail: Option<String>, fault: Option<String>) {
    let detail = detail.map(|mut d| {
        truncate(&mut d, 400);
        d
    });
    let id = call.id;
    let call = Call {
        at: call.at,
        session: call.session,
        host: call.host,
        command: call.command,
        took_ms: call.since.elapsed().as_millis() as u64,
        outcome,
        detail,
        fault,
    };
    append("calls.jsonl", &call);
    let mut st = state();
    st.in_flight.remove(&id);
    let now = now_ms();
    push_capped(&mut st.log, Entry::Call(call.clone()), KEEP_LOG);
    st.log_version += 1;
    push(&mut st.calls, call, |c| c.at, now);
}

/// Something worth knowing about that isn't a call.
pub fn event(kind: &str, session: Option<&str>, detail: impl Into<String>) {
    let event = Event { at: now_ms(), kind: kind.into(), session: session.map(String::from), detail: redact_home(detail.into()) };
    append("events.jsonl", &event);
    let mut st = state();
    push_capped(&mut st.log, Entry::Event(event.clone()), KEEP_LOG);
    st.log_version += 1;
    push_capped(&mut st.events, event, KEEP_EVENTS);
}

/// Swap the home directory for `~` so shared logs don't carry the username.
fn redact_home(text: String) -> String {
    match std::env::var("HOME") {
        Ok(home) if home.len() > 1 => text.replace(home.trim_end_matches('/'), "~"),
        _ => text,
    }
}

/// Bump a named counter, e.g. why the session list was read.
pub fn count(name: &str) {
    *state().counters.entry(name.to_string()).or_default() += 1;
}

/// Bumped whenever a call or event is added to the log.
pub fn log_version() -> u64 {
    state().log_version
}

/// The newest `limit` log entries that `keep` accepts, oldest first, each
/// with its place in the log since Box started.
pub fn log(keep: impl Fn(&Entry) -> bool, limit: usize) -> Vec<(u64, Entry)> {
    let st = state();
    let first = st.log_version - st.log.len() as u64;
    let mut out: Vec<(u64, Entry)> = st
        .log
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, e)| keep(e))
        .take(limit)
        .map(|(i, e)| (first + i as u64, e.clone()))
        .collect();
    out.reverse();
    out
}

/// The average time zellij calls took over the last minute, in ms.
pub fn recent_avg_ms() -> Option<u64> {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
        .saturating_sub(60_000);
    let st = state();
    let (mut total, mut count) = (0u64, 0u64);
    for entry in &st.log {
        if let Entry::Call(c) = entry
            && c.at >= since
        {
            total += c.took_ms;
            count += 1;
        }
    }
    (count > 0).then(|| total / count)
}

/// How many log entries fall in each of `N` buckets, with `bucket` giving
/// each entry's index.
pub fn log_counts<const N: usize>(bucket: impl Fn(&Entry) -> usize) -> [usize; N] {
    let mut counts = [0; N];
    for entry in &state().log {
        counts[bucket(entry)] += 1;
    }
    counts
}

/// Every session named in the log, and `None` if some lines have none.
pub fn log_sessions() -> Vec<Option<String>> {
    let st = state();
    let mut names: std::collections::BTreeSet<Option<String>> = Default::default();
    for entry in &st.log {
        let session = match entry {
            Entry::Call(c) => &c.session,
            Entry::Event(e) => &e.session,
        };
        if !names.contains(session) {
            names.insert(session.clone());
        }
    }
    names.into_iter().collect()
}

/// Each session's p95 call time in `count` intervals of `every`, ending
/// now, including calls earlier Boxes made. Only goes back `KEEP_FOR`.
pub fn latency(count: usize, every: Duration) -> LatencyGraph {
    let every = every.as_millis().max(1) as u64;
    // Intervals start at multiples of `every`, so a call stays in the
    // same one from one redraw to the next. The last is still filling.
    let end = (now_ms() / every + 1) * every;
    let start = end.saturating_sub(every * count as u64);
    let mut by_session: BTreeMap<Option<String>, Vec<Vec<&Call>>> = BTreeMap::new();
    let st = state();
    for call in st.history.iter().chain(&st.calls).filter(|c| c.at >= start) {
        let i = (((call.at - start) / every) as usize).min(count - 1);
        by_session.entry(call.session.clone()).or_insert_with(|| vec![vec![]; count])[i].push(call);
    }
    let series = by_session
        .into_iter()
        .map(|(session, buckets)| Latency {
            session,
            p95_ms: buckets.iter().map(|b| p95(b)).collect(),
            calls: buckets.iter().map(Vec::len).collect(),
            failed: buckets.iter().map(|b| b.iter().filter(|c| c.outcome != Outcome::Ok).count()).collect(),
        })
        .collect();
    let markers = st.markers.iter().filter(|m| m.at >= start).copied().collect();
    LatencyGraph { start, end, series, markers }
}

/// Read what earlier Boxes recorded in the last `KEEP_FOR`: their calls,
/// and when each started and stopped.
fn load_history(dir: &Path) {
    let since = STARTED.1.saturating_sub(KEEP_FOR.as_millis() as u64);
    let read = |name: &str| -> Vec<String> {
        [format!("{name}.1"), name.to_string()]
            .iter()
            .filter_map(|f| std::fs::read_to_string(dir.join(f)).ok())
            .flat_map(|s| s.lines().map(String::from).collect::<Vec<_>>())
            .collect()
    };
    let history: Vec<Call> = read("calls.jsonl")
        .iter()
        .filter_map(|l| serde_json::from_str::<Call>(l).ok())
        .filter(|c| c.at >= since && c.at < STARTED.1)
        .collect();
    let events: Vec<Event> = read("events.jsonl")
        .iter()
        .filter_map(|l| serde_json::from_str::<Event>(l).ok())
        .filter(|e| e.at >= since && e.at < STARTED.1)
        .collect();
    let mut markers = Vec::new();
    let mut running = false;
    // The last thing recorded so far, for a Box that crashed.
    let mut last_seen = None;
    let mut calls = history.iter().map(|c| c.at).peekable();
    for event in &events {
        while let Some(at) = calls.next_if(|at| *at <= event.at) {
            last_seen = Some(at);
        }
        match event.kind.as_str() {
            "box-started" => {
                if running && let Some(at) = last_seen {
                    markers.push(Marker { at, kind: MarkerKind::Stopped });
                }
                markers.push(Marker { at: event.at, kind: MarkerKind::Started });
                running = true;
            }
            "box-quit" => {
                markers.push(Marker { at: event.at, kind: MarkerKind::Stopped });
                running = false;
            }
            _ => {}
        }
        last_seen = Some(last_seen.map_or(event.at, |s: u64| s.max(event.at)));
    }
    if running && let Some(at) = calls.last().or(last_seen) {
        markers.push(Marker { at, kind: MarkerKind::Stopped });
    }
    markers.push(Marker { at: STARTED.1, kind: MarkerKind::Started });
    let mut st = state();
    st.history = history;
    st.markers = markers;
}

fn p95(calls: &[&Call]) -> Option<u64> {
    let mut took: Vec<u64> = calls.iter().map(|c| c.took_ms).collect();
    took.sort_unstable();
    Some(took[((took.len().checked_sub(1)?) as f64 * 0.95).round() as usize])
}



pub fn set_app(app: AppState) {
    state().app = Some(app);
}

pub(crate) fn note_listing(stdout: &str, took: Duration) {
    let mut listing = Listing { at: now_ms(), took_ms: took.as_millis() as u64, ..Default::default() };
    for line in stdout.lines() {
        let mut words = line.split_whitespace();
        let Some(name) = words.next() else { continue };
        if words.any(|w| w.starts_with("(EXITED")) {
            listing.exited.push(name.to_string());
        } else {
            listing.running.push(name.to_string());
        }
    }
    state().listing = Some(listing);
}

pub(crate) fn watching(on: bool) {
    state().watch.watching = Some(on);
}

pub(crate) fn watch_change() {
    let mut st = state();
    st.watch.changes_seen += 1;
    st.watch.last_change = Some(now_ms());
}

pub(crate) fn pipe_opening(session: &str) {
    let mut st = state();
    let silent_in_a_row = st.pipes.get(session).map_or(0, |p| p.silent_in_a_row);
    let pipe = Pipe { session: session.into(), state: "opening", opened_at: now_ms(), silent_in_a_row, ..Default::default() };
    st.pipes.insert(session.into(), pipe);
    drop(st);
    event("pipe-opening", Some(session), "");
}

pub(crate) fn pipe_silent(session: &str) {
    if let Some(pipe) = state().pipes.get_mut(session) {
        pipe.silent_in_a_row += 1;
    }
    event("pipe-silent", Some(session), "nothing sent, reopening it");
}

pub(crate) fn pipe_update(session: &str) {
    if let Some(pipe) = state().pipes.get_mut(session) {
        pipe.state = "open";
        pipe.updates += 1;
        pipe.last_update = Some(now_ms());
        pipe.silent_in_a_row = 0;
    }
}

pub(crate) fn pipe_closed(session: &str, because: &str) {
    if let Some(pipe) = state().pipes.get_mut(session) {
        if pipe.state == "closed" {
            return;
        }
        pipe.state = "closed";
        pipe.closed_at = Some(now_ms());
        pipe.closed_because = Some(because.into());
    }
    event("pipe-closed", Some(session), because);
}

/// Forget pipes for sessions that are gone.
pub(crate) fn pipes_retain(names: &[String]) {
    state().pipes.retain(|name, _| names.contains(name));
}

fn push_capped<T>(queue: &mut VecDeque<T>, item: T, keep: usize) {
    if queue.len() >= keep {
        queue.pop_front();
    }
    queue.push_back(item);
}

/// Add to a history, dropping what's older than `KEEP_FOR`.
fn push<T>(queue: &mut VecDeque<T>, item: T, at: impl Fn(&T) -> u64, now: u64) {
    let oldest = now.saturating_sub(KEEP_FOR.as_millis() as u64);
    while queue.front().is_some_and(|i| at(i) < oldest) || queue.len() >= KEEP_MAX {
        queue.pop_front();
    }
    queue.push_back(item);
}


fn truncate(s: &mut String, max: usize) {
    if s.len() > max {
        let mut end = max;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
        s.push('…');
    }
}

fn append(name: &str, item: &impl Serialize) {
    let Some(dir) = dir() else { return };
    let path = dir.join(name);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() >= LOG_LIMIT) {
        let _ = std::fs::rename(&path, dir.join(format!("{name}.1")));
    }
    let Ok(mut line) = serde_json::to_vec(item) else { return };
    line.push(b'\n');
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(&line);
    }
}

struct Fault {
    command: String,
    session: Option<String>,
    /// None hangs until the call's deadline.
    delay: Option<Duration>,
}

fn parse_faults() -> Vec<Fault> {
    let Ok(spec) = std::env::var("BOX_DEBUG_FAULTS") else { return vec![] };
    spec.split(',')
        .filter_map(|f| {
            let (target, what) = f.trim().rsplit_once('=')?;
            let (command, session) = match target.rsplit_once('@') {
                Some((c, s)) => (c.trim(), Some(s.trim().to_string())),
                None => (target.trim(), None),
            };
            let delay = match what.trim() {
                "hang" => None,
                ms => Some(Duration::from_millis(ms.parse().ok()?)),
            };
            Some(Fault { command: command.to_string(), session, delay })
        })
        .collect()
}

/// A delay `BOX_DEBUG_FAULTS` asks for on this call: `Some(None)` to
/// hang, `Some(Some(d))` to wait `d` first.
pub(crate) fn fault(call: &Started) -> Option<Option<Duration>> {
    FAULTS
        .iter()
        .find(|f| {
            call.command.starts_with(&f.command)
                && f.session.as_ref().is_none_or(|s| call.session.as_deref() == Some(s.as_str()))
        })
        .map(|f| f.delay)
}

fn environment() -> Env {
    let path = std::env::var("PATH").ok();
    let zellij_path = path.as_deref().and_then(|p| {
        std::env::split_paths(p).map(|d| d.join("zellij")).find(|f| f.is_file()).map(|f| f.display().to_string())
    });
    let zellij_version = Command::new("zellij")
        .arg("--version")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: getrlimit fills in the struct it's given.
    unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) };
    Env {
        box_pid: std::process::id(),
        box_started_at: STARTED.1,
        zellij_path,
        zellij_version,
        path,
        open_file_limit: (limit.rlim_cur, limit.rlim_max),
        socket_dir: socket_dir().map(|d| d.display().to_string()),
        zellij_socket_dir_env: std::env::var("ZELLIJ_SOCKET_DIR").ok(),
        plugin: crate::events::plugin().map(|p| p.display().to_string()),
        faults: std::env::var("BOX_DEBUG_FAULTS").ok(),
        debug_dir: dir().map(|d| d.display().to_string()),
    }
}

/// zellij 0.46's socket directory on macOS.
pub(crate) fn socket_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("ZELLIJ_SOCKET_DIR") {
        return Some(PathBuf::from(dir));
    }
    // SAFETY: getuid can't fail.
    let uid = unsafe { libc::getuid() };
    Some(std::env::temp_dir().join(format!("zellij-{uid}/contract_version_1")))
}

/// Session ids to names, from zellij's session index.
fn session_ids() -> HashMap<String, String> {
    let Some(home) = std::env::var_os("HOME") else { return HashMap::new() };
    let index = Path::new(&home).join("Library/Caches/org.Zellij-Contributors.Zellij/contract_version_1/session_index.sqlite");
    let Ok(out) = Command::new("sqlite3")
        .args(["-readonly", "-separator", "\t"])
        .arg(&index)
        .arg("select id, name from sessions where id is not null")
        .output()
    else {
        return HashMap::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_once('\t').map(|(id, name)| (id.to_string(), name.to_string())))
        .collect()
}

/// Look at every zellij process on the machine.
fn scan(prev: &Scan) -> Scan {
    let Ok(out) = Command::new("ps").args(["-axww", "-o", "pid=,ppid=,etime=,command="]).output() else {
        return Scan::default();
    };
    let since_prev = prev.at.map(|t| t.elapsed().as_secs_f64()).filter(|s| *s > 0.0);
    let ours = std::process::id() as i32;
    let config = crate::config_path().map(|p| p.display().to_string()).unwrap_or_default();
    let own_dir = socket_dir();
    let ids = session_ids();
    let listing = state().listing.clone();
    let mut scan = Scan { at: Some(Instant::now()), ..Default::default() };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut parts = line.split_whitespace();
        let (Some(pid), Some(ppid), Some(elapsed)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let (Ok(pid), Ok(ppid)) = (pid.parse::<i32>(), ppid.parse::<i32>()) else { continue };
        let command = parts.collect::<Vec<_>>().join(" ");
        let program = command.split_whitespace().next().unwrap_or("");
        if program.rsplit('/').next() != Some("zellij") {
            continue;
        }
        let kind = if command.contains(" --server ") {
            "server"
        } else if command.contains(" web") {
            "web"
        } else if command.contains("--name box-events") {
            "pipe"
        } else if !config.is_empty() && command.contains(&config) && command.contains(" attach ") {
            "attach"
        } else if command.contains(" action ") {
            "action"
        } else {
            "other"
        };
        if kind == "server" {
            let socket = command.split(" --server ").nth(1).unwrap_or("").trim().to_string();
            let socket_path = Path::new(&socket);
            let id = socket_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let own_socket_dir = own_dir.as_deref().is_some_and(|d| socket_path.parent() == Some(d));
            let session = ids.get(&id).cloned().or_else(|| Some(id.clone()));
            let listed_as = match (&listing, &session) {
                (Some(l), Some(s)) if l.running.contains(s) => "running",
                (Some(l), Some(s)) if l.exited.contains(s) => "exited",
                _ => "unlisted",
            };
            let (threads, cpu_secs) = task_info(pid).map_or((None, None), |(t, c)| (Some(t), Some(c)));
            let open_files = open_files(pid);
            let cpu_percent = since_prev.and_then(|secs| {
                let before = prev.servers.iter().find(|s| s.pid == pid)?.cpu_secs?;
                Some(((cpu_secs? - before) / secs * 100.0).max(0.0).round())
            });
            let mut warnings = Vec::new();
            if listed_as == "exited" {
                warnings.push(if own_socket_dir {
                    "zellij lists it as exited but its server is still running: it has probably stopped accepting \
                     connections, which slows every zellij command down"
                        .to_string()
                } else {
                    "zellij lists it as exited, but its socket is in another directory".to_string()
                });
            }
            if threads.is_some_and(|t| t > 100) {
                warnings.push(format!("{} threads (connections that were never answered pile up as threads)", threads.unwrap_or(0)));
            }
            if open_files.is_some_and(|n| n > 200) {
                warnings.push(format!("{} open files", open_files.unwrap_or(0)));
            }
            if let Some(cpu) = cpu_percent.filter(|c| *c >= BUSY_SERVER_CPU) {
                warnings.push(format!("using {cpu}% CPU since the last scan"));
            }
            scan.servers.push(Server {
                pid,
                socket,
                session,
                listed_as,
                own_socket_dir,
                elapsed: elapsed.to_string(),
                threads,
                open_files,
                cpu_secs,
                cpu_percent,
                warnings,
            });
            continue;
        }
        if ppid == ours {
            *scan.children.entry(kind.to_string()).or_default() += 1;
        } else if ppid == 1 && matches!(kind, "attach" | "action" | "pipe") {
            let mut command = command;
            truncate(&mut command, 200);
            scan.orphans.push(Process { pid, ppid, elapsed: elapsed.to_string(), kind, command });
        }
    }
    scan
}

/// A process's thread count and CPU time in seconds.
fn task_info(pid: i32) -> Option<(i32, f64)> {
    let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_taskinfo>() as i32;
    // SAFETY: a buffer of the size given.
    let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTASKINFO, 0, (&mut info as *mut libc::proc_taskinfo).cast(), size) };
    (n == size).then(|| {
        // In mach ticks, which aren't nanoseconds on Apple Silicon.
        let mut base = libc::mach_timebase_info { numer: 1, denom: 1 };
        // SAFETY: fills in the struct it's given.
        unsafe { libc::mach_timebase_info(&mut base) };
        let ticks = (info.pti_total_user + info.pti_total_system) as f64;
        (info.pti_threadnum, ticks * base.numer as f64 / base.denom.max(1) as f64 / 1e9)
    })
}

fn open_files(pid: i32) -> Option<usize> {
    // SAFETY: with no buffer, proc_pidinfo returns the size needed.
    let needed = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    if needed <= 0 {
        return None;
    }
    let each = std::mem::size_of::<libc::proc_fdinfo>();
    let mut fds: Vec<libc::proc_fdinfo> = vec![unsafe { std::mem::zeroed() }; needed as usize / each + 16];
    let size = (fds.len() * each) as i32;
    // SAFETY: a buffer of the size given.
    let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, fds.as_mut_ptr().cast(), size) };
    (n > 0).then(|| n as usize / each)
}

fn stats(calls: &[&Call]) -> BTreeMap<String, Stats> {
    let mut groups: BTreeMap<String, Vec<&Call>> = BTreeMap::new();
    for call in calls {
        groups.entry(call.kind()).or_default().push(call);
    }
    groups
        .into_iter()
        .map(|(kind, calls)| {
            let mut took: Vec<u64> = calls.iter().map(|c| c.took_ms).collect();
            took.sort_unstable();
            let at = |q: f64| took[((took.len() - 1) as f64 * q).round() as usize];
            let stats = Stats {
                count: calls.len(),
                failed: calls.iter().filter(|c| c.outcome != Outcome::Ok).count(),
                timed_out: calls.iter().filter(|c| c.outcome == Outcome::TimedOut).count(),
                p50_ms: at(0.5),
                p95_ms: at(0.95),
                max_ms: *took.last().unwrap_or(&0),
            };
            (kind, stats)
        })
        .collect()
}

/// Everything known right now.
pub fn snapshot() -> Snapshot {
    let st = state();
    let now = now_ms();
    let within = |ms: u64| st.calls.iter().filter(move |c| now.saturating_sub(c.at) <= ms);
    let last_1m: Vec<&Call> = within(60_000).collect();
    let last_10m: Vec<&Call> = within(600_000).collect();
    let mut slowest: Vec<Call> = last_10m.iter().map(|c| (*c).clone()).collect();
    slowest.sort_by_key(|c| std::cmp::Reverse(c.took_ms));
    slowest.truncate(10);
    let recent_failures: Vec<Call> =
        st.calls.iter().rev().filter(|c| c.outcome != Outcome::Ok).take(20).cloned().collect();
    let recent_calls: Vec<Call> = st.calls.iter().rev().take(40).cloned().collect();
    let mut in_flight: Vec<InFlight> = st
        .in_flight
        .values()
        .map(|(command, session, since)| InFlight {
            command: command.clone(),
            session: session.clone(),
            running_ms: since.elapsed().as_millis() as u64,
        })
        .collect();
    in_flight.sort_by_key(|c| std::cmp::Reverse(c.running_ms));
    let mut snapshot = Snapshot {
        written_at: now,
        problems: vec![],
        env: ENV.get().cloned().unwrap_or_default(),
        app: st.app.clone(),
        in_flight,
        stats_1m: stats(&last_1m),
        stats_10m: stats(&last_10m),
        slowest,
        recent_failures,
        recent_calls,
        pipes: st.pipes.values().cloned().collect(),
        plugin_loaded: crate::events::loaded(),
        watch: st.watch.clone(),
        listing: st.listing.clone(),
        servers: st.scan.servers.clone(),
        children: st.scan.children.clone(),
        orphans: st.scan.orphans.clone(),
        counters: st.counters.clone(),
        recent_events: st.events.iter().rev().take(50).cloned().collect(),
    };
    drop(st);
    snapshot.problems = problems(&snapshot);
    snapshot
}

fn problems(s: &Snapshot) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(app) = &s.app {
        if let Some(e) = &app.poll_error {
            out.push(format!("Polling sessions failed: {e}"));
        }
        for session in app.sessions.iter().filter(|s| s.stuck) {
            out.push(format!("Session {} isn't responding ({} reads in a row failed)", session.name, session.failed_reads));
        }
        if let Some(note) = &app.slow_zellij_note {
            out.push(note.clone());
        }
    }
    for server in &s.servers {
        for warning in &server.warnings {
            let name = server.session.as_deref().unwrap_or("?");
            out.push(format!("Server for {name} (pid {}): {warning}", server.pid));
        }
    }
    for call in s.in_flight.iter().filter(|c| c.running_ms >= SLOW_CALL.as_millis() as u64) {
        out.push(format!(
            "`zellij {}` has been running for {:.1}s{}",
            call.command,
            call.running_ms as f64 / 1000.0,
            call.session.as_ref().map_or(String::new(), |s| format!(" in {s}"))
        ));
    }
    for (kind, stats) in &s.stats_1m {
        if stats.timed_out > 0 {
            out.push(format!("{} of {} `{kind}` calls timed out in the last minute", stats.timed_out, stats.count));
        }
        if stats.p95_ms >= SLOW_CALL.as_millis() as u64 {
            out.push(format!("`{kind}` is slow: p95 {} ms over the last minute", stats.p95_ms));
        }
    }
    if !s.orphans.is_empty() {
        out.push(format!("{} zellij clients or queries left behind by an earlier Box", s.orphans.len()));
    }
    for pipe in s.pipes.iter().filter(|p| p.state == "closed") {
        out.push(format!(
            "Push pipe for {} closed ({}); the session is polled instead",
            pipe.session,
            pipe.closed_because.as_deref().unwrap_or("unknown")
        ));
    }
    for pipe in s.pipes.iter().filter(|p| p.silent_in_a_row >= SILENT_PIPE_PROBLEM) {
        out.push(format!(
            "Push pipe for {} has been reopened {} times in a row without the plugin sending anything",
            pipe.session, pipe.silent_in_a_row
        ));
    }
    if s.watch.watching == Some(false) {
        out.push("Not watching zellij's socket directory, so every poll lists sessions".into());
    }
    if let Some(faults) = &s.env.faults {
        out.push(format!("BOX_DEBUG_FAULTS is set: {faults}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        let call = |command: &str| Call {
            at: 0,
            session: None,
            host: None,
            command: command.into(),
            took_ms: 0,
            outcome: Outcome::Ok,
            detail: None,
            fault: None,
        };
        assert_eq!(call("action list-tabs --json --state").kind(), "action list-tabs");
        assert_eq!(call("list-sessions --no-formatting").kind(), "list-sessions");
    }

    #[test]
    fn describes_commands() {
        let mut cmd = Command::new("zellij");
        cmd.args(["--config", "/x/config.kdl", "--session=box", "action", "list-tabs"]);
        let started = begin(&cmd);
        assert_eq!(started.session.as_deref(), Some("box"));
        assert_eq!(started.command, "action list-tabs");
        finish(started, Outcome::Ok, None, None);
    }

    #[test]
    fn leaves_out_names_and_directories() {
        let describe = |args: &[&str]| {
            let mut cmd = Command::new("zellij");
            cmd.args(args);
            let started = begin(&cmd);
            let command = started.command.clone();
            finish(started, Outcome::Ok, None, None);
            command
        };
        assert_eq!(
            describe(&["--session=s", "action", "new-tab", "--cwd", "/Users/me/secret"]),
            "action new-tab --cwd <dir>"
        );
        assert_eq!(
            describe(&["--session=s", "action", "rename-tab", "--tab-id", "3", "--", "Acme merger"]),
            "action rename-tab --tab-id 3 -- <name>"
        );
        assert_eq!(describe(&["--session=s", "action", "rename-session", "--", "acme"]), "action rename-session -- <name>");
    }
}
