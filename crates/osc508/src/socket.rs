//! The socket transport (§10): the same messages as JSON lines. zellij
//! drops OSC 508, so this is how programs in Box's panes reach Box.

use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::Instant;

use serde::Deserialize;

use crate::MESSAGE_BYTES;
use crate::session::{Accepts, Announcement, Message, Request, Session};
use crate::tree::Tree;

/// A multiplexer pane: its session and id.
pub type Pane = (String, String);

#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Line {
    Hello { name: Option<String>, pid: Option<u32>, mux: Option<String>, session: Option<String>, pane: Option<String> },
    Enable {
        #[serde(default = "yes")]
        trees: bool,
        #[serde(default)]
        actions: bool,
        #[serde(default)]
        text_actions: bool,
    },
    Disable,
    Update,
    Clear,
    Announce,
    #[serde(other)]
    Unknown,
}

fn yes() -> bool {
    true
}

/// Where programs look when `OSC508_SOCKET` is unset, as it is in a
/// multiplexer server older than the terminal (§10).
pub fn well_known_path() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        return Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/osc508/socket"));
    }
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("osc508"));
    Some(dir.or_else(|| {
        let uid = std::os::unix::fs::MetadataExt::uid(&std::fs::metadata(std::env::var_os("HOME")?).ok()?);
        Some(PathBuf::from(format!("/tmp/osc508-{uid}")))
    })?
    .join("socket"))
}

/// Points `link` at the socket at `path`, taking it over from any
/// terminal started earlier.
pub fn link(path: &Path, link: &Path) -> io::Result<()> {
    private_dir(link)?;
    remove(link)?;
    symlink(path, link)
}

/// Makes the directory `file` goes in, readable only by the user.
fn private_dir(file: &Path) -> io::Result<()> {
    let dir = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

fn remove(file: &Path) -> io::Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

struct Connection {
    id: u64,
    pane: Pane,
    /// When it last enabled, in order. The latest owns its pane, and the
    /// one before gets it back when it goes.
    order: u64,
    session: Session,
    writer: mpsc::Sender<Vec<u8>>,
}

#[derive(Default)]
struct State {
    wanted: bool,
    next: u64,
    connections: Vec<Connection>,
}

/// Called with an event's kind, its zellij session and details that never
/// include tree content.
pub type Log = dyn Fn(&str, Option<&str>, String) + Send + Sync;

/// Programs connected over the socket.
pub struct Server {
    state: Mutex<State>,
    changed: Box<dyn Fn() + Send + Sync>,
    log: Box<Log>,
}

/// A pane's tree, and which connection sent it.
pub struct Surface {
    pub connection: u64,
    pub tree: Arc<Tree>,
    pub accepts: Accepts,
}

impl Server {
    /// Listens at `path`, in a directory of its own only the user can
    /// read. `changed` is called whenever there may be something new.
    pub fn start(path: &Path, changed: impl Fn() + Send + Sync + 'static, log: impl Fn(&str, Option<&str>, String) + Send + Sync + 'static) -> io::Result<Arc<Self>> {
        private_dir(path)?;
        remove(path)?;
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        let server = Arc::new(Self { state: Default::default(), changed: Box::new(changed), log: Box::new(log) });
        let accepting = server.clone();
        thread::Builder::new().name("osc508-listen".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                let server = accepting.clone();
                let _ = thread::Builder::new().name("osc508-program".into()).spawn(move || server.serve(stream));
            }
        })?;
        Ok(server)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn serve(&self, stream: UnixStream) {
        let Ok(out) = stream.try_clone() else { return };
        let mut lines = BufReader::new(stream);
        let mut id = None;
        while let Ok(Some(line)) = read_line(&mut lines) {
            let Some(line) = line else {
                (self.log)("osc508-bad-line", None, "too long".into());
                continue;
            };
            let Ok(kind) = serde_json::from_slice::<Line>(&line) else {
                (self.log)("osc508-bad-line", None, format!("{} bytes", line.len()));
                continue;
            };
            let now = Instant::now();
            match kind {
                Line::Hello { name, pid, mux, session, pane } if id.is_none() => {
                    let (Some("zellij"), Some(session), Some(pane)) = (mux.as_deref(), session, pane) else {
                        // Everything Box shows is in zellij.
                        (self.log)("osc508-refused", None, "hello without a zellij pane".into());
                        return;
                    };
                    let name = name.and_then(crate::tree::clean_text).unwrap_or_default();
                    (self.log)("osc508-connect", Some(&session), format!("{name} pid {} in pane {pane}", pid.unwrap_or(0)));
                    id = Some(self.connect((session, pane), &out));
                }
                Line::Enable { trees, actions, text_actions } => {
                    let order = {
                        let mut state = self.state();
                        state.next += 1;
                        state.next
                    };
                    self.with(id, |c, wanted| {
                        c.session.set_wanted(wanted, now);
                        // Once a session is going, this only changes its flags.
                        if c.session.is_enabled() {
                            c.session.set_trees(trees, now);
                        } else {
                            c.order = order;
                            c.session.enable(trees, now);
                        }
                        c.session.set_accepts(Accepts { numeric: actions, text: text_actions });
                    });
                }
                Line::Disable => {
                    self.with(id, |c, _| c.session.end());
                }
                Line::Update => self.message(id, Message::Update { json: line, full: None }, now),
                Line::Clear => self.message(id, Message::Clear, now),
                Line::Announce => self.message(id, Message::Announce(line), now),
                Line::Hello { .. } | Line::Unknown => continue,
            }
            (self.changed)();
        }
        if let Some(id) = id {
            let mut state = self.state();
            if let Some(i) = state.connections.iter().position(|c| c.id == id) {
                let gone = state.connections.remove(i);
                drop(state);
                (self.log)("osc508-disconnect", Some(&gone.pane.0), format!("pane {}", gone.pane.1));
            }
            (self.changed)();
        }
    }

    fn connect(&self, pane: Pane, out: &UnixStream) -> u64 {
        let (writer, rx) = mpsc::channel::<Vec<u8>>();
        // Its own thread, so a program that stops reading can't block the UI.
        if let Ok(mut out) = out.try_clone() {
            thread::spawn(move || {
                for bytes in rx {
                    if out.write_all(&bytes).is_err() {
                        break;
                    }
                }
            });
        }
        let mut state = self.state();
        state.next += 1;
        let id = state.next;
        state.connections.push(Connection { id, pane, order: id, session: Session::default(), writer });
        id
    }

    fn message(&self, id: Option<u64>, message: Message, now: Instant) {
        self.with(id, |c, _| c.session.message(message, now));
    }

    /// Changes a connection, then sends and logs whatever came of it.
    fn with<T>(&self, id: Option<u64>, change: impl FnOnce(&mut Connection, bool) -> T) -> Option<T> {
        let mut state = self.state();
        let wanted = state.wanted;
        let c = state.connections.iter_mut().find(|c| Some(c.id) == id)?;
        let result = change(c, wanted);
        let logs = c.flush();
        let session = c.pane.0.clone();
        drop(state);
        for line in logs {
            (self.log)("osc508", Some(&session), line);
        }
        Some(result)
    }

    /// Says whether any consumer wants trees. Cheap when nothing changed.
    pub fn set_wanted(&self, wanted: bool) {
        let mut logs = vec![];
        {
            let mut state = self.state();
            if state.wanted == wanted {
                return;
            }
            state.wanted = wanted;
            for c in &mut state.connections {
                c.session.set_wanted(wanted, Instant::now());
                logs.extend(c.flush().into_iter().map(|l| (c.pane.0.clone(), l)));
            }
        }
        for (session, line) in logs {
            (self.log)("osc508", Some(&session), line);
        }
    }

    /// Asks again for trees that are overdue. Call every second or so.
    pub fn poll(&self) {
        let ids: Vec<_> = self.state().connections.iter().map(|c| c.id).collect();
        for id in ids {
            self.with(Some(id), |c, _| c.session.poll(Instant::now()));
        }
    }

    /// The tree of the program that owns a pane, if it has sent one.
    pub fn surface(&self, session: &str, pane: &str) -> Option<Surface> {
        let state = self.state();
        let owner = state.owner(session, pane)?;
        let (own, other) = (owner.session.accepts(), state.actions_only(&owner.pane).map(|c| c.session.accepts()).unwrap_or_default());
        let accepts = Accepts { numeric: own.numeric || other.numeric, text: own.text || other.text };
        Some(Surface { connection: owner.id, tree: owner.session.tree()?, accepts })
    }

    /// Sends an action on a node of `connection`'s tree, to the pane's
    /// actions-only connection if there's one that takes it.
    pub fn act(&self, connection: u64, node: u32, request: Request) -> bool {
        let target = {
            let state = self.state();
            let Some(owner) = state.connections.iter().find(|c| c.id == connection) else { return false };
            if !owner.session.lists(node, &request) {
                return false;
            }
            state.actions_only(&owner.pane).filter(|c| c.session.accepts().takes(&request)).map_or(connection, |c| c.id)
        };
        self.with(Some(target), |c, _| c.session.deliver(node, request)).unwrap_or(false)
    }

    /// Takes every waiting announcement, keeping those from `pane`'s owner.
    pub fn take_announcements(&self, pane: Option<(&str, &str)>) -> Vec<Announcement> {
        let mut state = self.state();
        let owner = pane.and_then(|(s, p)| state.owner(s, p)).map(|c| c.id);
        let mut kept = vec![];
        for c in &mut state.connections {
            let taken = c.session.take_announcements();
            if Some(c.id) == owner {
                kept = taken;
            }
        }
        kept
    }
}

impl State {
    fn owner(&self, session: &str, pane: &str) -> Option<&Connection> {
        self.connections.iter().filter(|c| c.session.sends_trees() && c.pane.0 == session && c.pane.1 == pane).max_by_key(|c| c.order)
    }

    fn actions_only(&self, pane: &Pane) -> Option<&Connection> {
        self.connections.iter().filter(|c| c.session.is_enabled() && !c.session.sends_trees() && c.pane == *pane).max_by_key(|c| c.order)
    }
}

impl Connection {
    fn flush(&mut self) -> Vec<String> {
        for reply in self.session.take_replies() {
            let _ = self.writer.send(reply.to_line());
        }
        self.session.take_log().into_iter().map(|l| format!("pane {}: {l}", self.pane.1)).collect()
    }
}

/// The next line: `None` at the end, `Some(None)` if it was too long.
fn read_line(reader: &mut impl BufRead) -> io::Result<Option<Option<Vec<u8>>>> {
    let mut line = vec![];
    let mut too_long = false;
    loop {
        let available = match reader.fill_buf() {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            other => other?,
        };
        if available.is_empty() {
            return Ok(None);
        }
        let end = available.iter().position(|b| *b == b'\n');
        let n = end.map_or(available.len(), |i| i + 1);
        too_long |= line.len() + n > MESSAGE_BYTES;
        if !too_long {
            line.extend_from_slice(&available[..n]);
        }
        reader.consume(n);
        if end.is_some() {
            return Ok(Some((!too_long).then_some(line)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::time::Duration;

    struct Rig {
        server: Arc<Server>,
        changed: mpsc::Receiver<()>,
        path: std::path::PathBuf,
    }

    struct Program(BufReader<UnixStream>);

    impl Rig {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("osc508-{}-{name}", std::process::id())).join("sock");
            let (tx, changed) = mpsc::channel();
            let server = Server::start(&path, move || { let _ = tx.send(()); }, |_, _, _| {}).unwrap();
            Self { server, changed, path }
        }

        fn program(&self, pane: &str) -> Program {
            let stream = UnixStream::connect(&self.path).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut p = Program(BufReader::new(stream));
            p.send(json!({"t":"hello","v":1,"name":"t","pid":1,"mux":"zellij","session":"s","pane":pane}));
            p.send(json!({"t":"enable","actions":true,"text_actions":true}));
            assert_eq!(p.receive()["t"], "caps");
            p
        }

        fn wait(&self, what: impl Fn(&Server) -> bool) {
            while !what(&self.server) {
                self.changed.recv_timeout(Duration::from_secs(5)).expect("timed out");
            }
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.path.parent().unwrap());
        }
    }

    impl Program {
        fn send(&mut self, line: Value) {
            self.0.get_mut().write_all(format!("{line}\n").as_bytes()).unwrap();
        }

        fn send_tree(&mut self, name: &str) {
            self.send(json!({"t":"update","full":true,"seq":1,"root":1,"focus":1,"name":name,
                "nodes":[{"id":1,"role":"textbox","actions":["set_value"]}]}));
        }

        fn receive(&mut self) -> Value {
            let mut line = String::new();
            self.0.read_line(&mut line).unwrap();
            serde_json::from_str(&line).unwrap()
        }
    }

    fn name(server: &Server) -> Option<String> {
        server.surface("s", "3").map(|s| s.tree.name.clone())
    }

    #[test]
    fn a_tree_goes_up_and_an_action_comes_back() {
        let rig = Rig::new("round-trip");
        let mut p = rig.program("3");
        rig.server.set_wanted(true);
        assert_eq!(p.receive(), json!({"t":"demand"}));
        p.send_tree("one");
        rig.wait(|s| name(s).is_some());
        let surface = rig.server.surface("s", "3").unwrap();
        assert!(rig.server.act(surface.connection, 1, Request::SetValue("hi".into())));
        assert_eq!(p.receive(), json!({"t":"action","node":1,"do":"set_value","data":{"value":"hi"}}));
        assert!(rig.server.surface("s", "4").is_none());
        rig.server.set_wanted(false);
        assert_eq!(p.receive(), json!({"t":"idle"}));
        drop(p);
        rig.wait(|s| name(s).is_none());
    }

    #[test]
    fn the_latest_program_owns_the_pane_until_it_goes() {
        let rig = Rig::new("owner");
        let mut outer = rig.program("3");
        outer.send_tree("outer");
        rig.wait(|s| name(s).as_deref() == Some("outer"));
        let mut inner = rig.program("3");
        inner.send_tree("inner");
        rig.wait(|s| name(s).as_deref() == Some("inner"));
        drop(inner);
        rig.wait(|s| name(s).as_deref() == Some("outer"));
    }

    #[test]
    fn flags_change_and_sessions_end_without_reconnecting() {
        let rig = Rig::new("flags");
        rig.server.set_wanted(true);
        let mut p = rig.program("3");
        assert_eq!(p.receive()["t"], "demand");
        p.send_tree("one");
        rig.wait(|s| name(s).is_some());
        p.send(json!({"t":"enable","actions":true}));
        rig.wait(|s| s.surface("s", "3").is_some_and(|s| s.accepts == Accepts { numeric: true, text: false }));
        p.send(json!({"t":"disable"}));
        rig.wait(|s| name(s).is_none());
        // The change of flags sent nothing: capabilities come next.
        p.send(json!({"t":"enable"}));
        assert_eq!(p.receive()["t"], "caps");
        assert_eq!(p.receive()["t"], "demand");
    }

    #[test]
    fn an_actions_only_connection_takes_its_panes_actions() {
        let rig = Rig::new("actions-only");
        rig.server.set_wanted(true);
        let mut trees = rig.program("3");
        assert_eq!(trees.receive()["t"], "demand");
        trees.send_tree("one");
        rig.wait(|s| name(s).is_some());
        let mut actions = rig.program("3");
        assert_eq!(actions.receive()["t"], "demand");
        actions.send(json!({"t":"enable","trees":false,"text_actions":true}));
        // Its own tree would be ignored, and the other keeps the pane.
        actions.send_tree("two");
        rig.wait(|s| name(s).as_deref() == Some("one"));
        let surface = rig.server.surface("s", "3").unwrap();
        assert!(rig.server.act(surface.connection, 1, Request::SetValue("hi".into())));
        assert_eq!(actions.receive()["do"], "set_value");
        assert!(!rig.server.act(surface.connection, 1, Request::Standard("click")));
        // Sending trees after all asks for one.
        actions.send(json!({"t":"enable"}));
        assert_eq!(actions.receive()["t"], "demand");
    }

    #[test]
    fn a_link_leads_to_the_latest_socket() {
        let (one, two) = (Rig::new("link-one"), Rig::new("link-two"));
        let well_known = one.path.with_file_name("dir").join("socket");
        link(&one.path, &well_known).unwrap();
        link(&two.path, &well_known).unwrap();
        let mut p = Program(BufReader::new(UnixStream::connect(&well_known).unwrap()));
        p.send(json!({"t":"hello","mux":"zellij","session":"s","pane":"3"}));
        p.send(json!({"t":"enable"}));
        p.send_tree("linked");
        two.wait(|s| name(s).is_some());
        assert!(name(&one.server).is_none());
    }

    #[test]
    fn only_the_user_can_reach_the_socket() {
        let rig = Rig::new("modes");
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&rig.path), mode(rig.path.parent().unwrap())), (0o600, 0o700));
    }

    #[test]
    fn long_and_bad_lines_are_skipped() {
        let rig = Rig::new("long");
        let mut p = rig.program("3");
        p.send(json!({"t":"update","pad":"x".repeat(MESSAGE_BYTES)}));
        p.0.get_mut().write_all(b"nonsense\n").unwrap();
        p.send(json!({"t":"later-addition"}));
        p.send_tree("still here");
        rig.wait(|s| name(s).is_some());
    }
}
