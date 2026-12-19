//! One program's session (§6), whichever transport carries it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::tree::{Live, Reject, Tree, clean_text};
use crate::{CHUNK_BYTES, FLAGS, MAX_NODES, MESSAGE_BYTES, VERSION};

/// How long to wait for the full update a `demand` asks for before
/// asking again.
const DEMAND_RETRY: Duration = Duration::from_secs(1);
/// The most announcements passed on per second. Later ones replace the
/// last one waiting.
const ANNOUNCEMENTS_PER_SECOND: usize = 4;
const MAX_LOG: usize = 64;

/// A message from the program, reassembled and decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// JSON, as in §8.1.
    Update(Vec<u8>),
    Clear,
    /// JSON, as in §4.
    Announce(Vec<u8>),
}

/// An action a consumer asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// One of the standard numeric actions, by name.
    Standard(&'static str),
    Custom(u16),
    SetValue(String),
    SetNumber(f64),
    /// Code points into the node's value.
    SetSelection { anchor: usize, focus: usize },
}

/// The standard actions sent as numbers, and their codes (§9.1).
pub const NUMERIC_ACTIONS: [(&str, u16); 11] = [
    ("click", 1),
    ("focus", 2),
    ("expand", 3),
    ("collapse", 4),
    ("increment", 5),
    ("decrement", 6),
    ("scroll_into_view", 7),
    ("scroll_up", 8),
    ("scroll_down", 9),
    ("show_context_menu", 10),
    ("dismiss", 11),
];
const CUSTOM: u16 = 12;

/// A message to the program (§5).
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Capabilities,
    Demand,
    Idle,
    Action { node: u32, request: Request },
}

impl Reply {
    /// As escape sequences (§3.2, §9.3).
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::Capabilities => {
                let (chunk, message) = (CHUNK_BYTES / 1024, MESSAGE_BYTES / 1024);
                format!("\x1b[?508;1;{VERSION};{chunk};{message};{MAX_NODES};{FLAGS}y").into_bytes()
            }
            Self::Demand => b"\x1b[?508;2y".to_vec(),
            Self::Idle => b"\x1b[?508;3y".to_vec(),
            Self::Action { node, request } => {
                let (hi, lo) = (node >> 16, node & 0xffff);
                match request {
                    Request::Custom(id) => format!("\x1b[?508;4;{hi};{lo};{CUSTOM};{id}y").into_bytes(),
                    Request::Standard(name) => match NUMERIC_ACTIONS.iter().find(|(n, _)| n == name) {
                        Some((_, code)) => format!("\x1b[?508;4;{hi};{lo};{code}y").into_bytes(),
                        None => vec![],
                    },
                    _ => {
                        let data = crate::inband::encode(request.data().to_string().as_bytes());
                        format!("\x1b]508;t=action:node={node}:do={};{data}\x1b\\", request.name()).into_bytes()
                    }
                }
            }
        }
    }

    /// As a JSON line (§10).
    pub fn to_line(&self) -> Vec<u8> {
        let value = match self {
            Self::Capabilities => json!({
                "t": "caps", "v": VERSION, "chunk": CHUNK_BYTES / 1024, "msg": MESSAGE_BYTES / 1024,
                "nodes": MAX_NODES, "flags": FLAGS,
            }),
            Self::Demand => json!({"t": "demand"}),
            Self::Idle => json!({"t": "idle"}),
            Self::Action { node, request } => {
                let mut value = json!({"t": "action", "node": node, "do": request.name()});
                if let data @ Value::Object(_) = request.data() {
                    value["data"] = data;
                }
                value
            }
        };
        let mut line = value.to_string().into_bytes();
        line.push(b'\n');
        line
    }
}

impl Request {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Standard(name) => name,
            Self::Custom(_) => "custom",
            Self::SetValue(_) | Self::SetNumber(_) => "set_value",
            Self::SetSelection { .. } => "set_selection",
        }
    }

    fn data(&self) -> Value {
        match self {
            Self::Standard(_) => Value::Null,
            Self::Custom(id) => json!({"id": id}),
            Self::SetValue(value) => json!({"value": value}),
            Self::SetNumber(num) => json!({"num": num}),
            Self::SetSelection { anchor, focus } => json!({"anchor": anchor, "focus": focus}),
        }
    }

    fn is_text(&self) -> bool {
        matches!(self, Self::SetValue(_) | Self::SetNumber(_) | Self::SetSelection { .. })
    }
}

/// Something to say that has no node (§4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Announcement {
    pub text: String,
    pub assertive: bool,
}

/// Which actions the program can be sent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Accepts {
    pub numeric: bool,
    pub text: bool,
}

#[derive(Debug, Default)]
pub struct Session {
    enabled: bool,
    accepts: Accepts,
    /// Whether a consumer is attached.
    wanted: bool,
    tree: Option<Arc<Tree>>,
    /// When a full update was asked for, until it comes. Incremental
    /// updates already on their way are ignored meanwhile, so that each
    /// one doesn't ask for another full tree.
    demanded: Option<Instant>,
    replies: Vec<Reply>,
    announcements: Vec<Announcement>,
    announced: Vec<Instant>,
    log: Vec<String>,
}

impl Session {
    /// Starts a session, replacing any the last program left behind. The
    /// action modes start off, so a program never gets an OSC because a
    /// crashed one asked for them.
    pub fn enable(&mut self, now: Instant) {
        self.end();
        self.enabled = true;
        self.note("enable");
        self.replies.push(Reply::Capabilities);
        if self.wanted {
            self.demand(now);
        }
    }

    /// Ends the session and drops the tree.
    pub fn end(&mut self) {
        if self.enabled {
            self.note("end");
        }
        self.enabled = false;
        self.accepts = Accepts::default();
        self.tree = None;
        self.demanded = None;
        self.announcements.clear();
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn accepts(&self) -> Accepts {
        self.accepts
    }

    /// Ignored outside a session.
    pub fn set_accepts(&mut self, accepts: Accepts) {
        if self.enabled {
            self.accepts = accepts;
        }
    }

    /// Says whether any consumer wants trees, sending `demand` or `idle`
    /// when that changes.
    pub fn set_wanted(&mut self, wanted: bool, now: Instant) {
        if self.wanted == wanted {
            return;
        }
        self.wanted = wanted;
        if !self.enabled {
            return;
        }
        if wanted {
            self.demand(now);
        } else {
            self.demanded = None;
            self.note("idle");
            self.replies.push(Reply::Idle);
        }
    }

    fn demand(&mut self, now: Instant) {
        self.demanded = Some(now);
        self.note("demand");
        self.replies.push(Reply::Demand);
    }

    pub fn message(&mut self, message: Message, now: Instant) {
        if !self.enabled {
            return;
        }
        match message {
            Message::Update(json) => self.update(&json, now),
            Message::Clear => {
                self.note("clear");
                self.tree = None;
            }
            Message::Announce(json) => self.announce(&json, now),
        }
    }

    fn update(&mut self, json: &[u8], now: Instant) {
        let update: Result<crate::tree::Update, _> = serde_json::from_slice(json);
        let full = update.as_ref().is_ok_and(|u| u.full);
        let resyncing = self.demanded.is_some_and(|at| now.duration_since(at) < DEMAND_RETRY);
        if !full && resyncing {
            return;
        }
        let result = update
            // serde's messages can quote the input, so only say where.
            .map_err(|e| Reject::Malformed(format!("JSON at line {} column {}", e.line(), e.column())))
            .and_then(|u| Tree::apply(self.tree.as_deref(), u));
        match result {
            Ok(tree) => {
                if full {
                    self.note(format!("full update seq {}, {} nodes", tree.seq, tree.nodes.len()));
                    self.demanded = None;
                }
                self.tree = Some(Arc::new(tree));
            }
            Err(why) => {
                self.note(format!("rejected update: {why}"));
                // Asking again after a bad full update would only get the
                // same one back, forever.
                if full {
                    self.demanded = None;
                } else if self.wanted {
                    self.demand(now);
                }
            }
        }
    }

    fn announce(&mut self, json: &[u8], now: Instant) {
        #[derive(Deserialize)]
        struct Wire {
            text: String,
            priority: Option<Live>,
        }
        let Some((text, priority)) =
            serde_json::from_slice::<Wire>(json).ok().and_then(|w| Some((clean_text(w.text)?, w.priority)))
        else {
            self.note("rejected announcement");
            return;
        };
        let announcement = Announcement { text, assertive: priority == Some(Live::Assertive) };
        self.announced.retain(|at| now.duration_since(*at) < Duration::from_secs(1));
        if self.announced.len() < ANNOUNCEMENTS_PER_SECOND {
            self.announced.push(now);
            self.announcements.push(announcement);
        } else if let Some(last) = self.announcements.last_mut() {
            *last = announcement;
        }
    }

    /// The program's tree, if a consumer should see one.
    pub fn tree(&self) -> Option<Arc<Tree>> {
        self.tree.clone()
    }

    /// Passes on an action, if the node still exists, lists it, and the
    /// program can receive it (§9).
    pub fn act(&mut self, node: u32, request: Request) -> bool {
        let Some(target) = self.tree.as_ref().and_then(|t| t.nodes.get(&node)) else { return false };
        let listed = match &request {
            Request::Custom(id) => target.custom_actions.iter().any(|a| a.id == *id),
            r => target.accepts(r.name()),
        };
        let deliverable = if request.is_text() { self.accepts.text } else { self.accepts.numeric };
        if !listed || !deliverable {
            return false;
        }
        self.note(format!("action {} on node {node}", request.name()));
        self.replies.push(Reply::Action { node, request });
        true
    }

    pub fn take_replies(&mut self) -> Vec<Reply> {
        std::mem::take(&mut self.replies)
    }

    pub fn take_announcements(&mut self) -> Vec<Announcement> {
        std::mem::take(&mut self.announcements)
    }

    fn note(&mut self, line: impl Into<String>) {
        if self.log.len() < MAX_LOG {
            self.log.push(line.into());
        }
    }

    /// What has happened since the last call, without any tree content.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = r#"{"full":true,"seq":1,"root":1,"focus":2,"name":"t","nodes":[
        {"id":1,"role":"group","children":[2,65538]},
        {"id":2,"role":"textbox","value":"x","actions":["click","set_value"]},
        {"id":65538,"role":"button","custom_actions":[{"id":3,"label":"Stage"}]}]}"#;

    fn update(s: &mut Session, json: &str, now: Instant) {
        s.message(Message::Update(json.into()), now);
    }

    fn started(now: Instant) -> Session {
        let mut s = Session::default();
        s.set_wanted(true, now);
        s.enable(now);
        assert_eq!(s.take_replies(), [Reply::Capabilities, Reply::Demand]);
        update(&mut s, FULL, now);
        s
    }

    #[test]
    fn nothing_happens_before_enable() {
        let now = Instant::now();
        let mut s = Session::default();
        update(&mut s, FULL, now);
        s.set_wanted(true, now);
        assert!(s.tree().is_none() && s.take_replies().is_empty());
    }

    #[test]
    fn consumers_coming_and_going_send_demand_and_idle() {
        let now = Instant::now();
        let mut s = Session::default();
        s.enable(now);
        assert_eq!(s.take_replies(), [Reply::Capabilities]);
        s.set_wanted(true, now);
        s.set_wanted(true, now);
        s.set_wanted(false, now);
        assert_eq!(s.take_replies(), [Reply::Demand, Reply::Idle]);
    }

    #[test]
    fn a_gap_asks_once_then_recovers_with_a_full_update() {
        let now = Instant::now();
        let mut s = started(now);
        for seq in [3, 4, 5] {
            update(&mut s, &format!(r#"{{"seq":{seq}}}"#), now);
        }
        assert_eq!(s.take_replies(), [Reply::Demand]);
        assert_eq!(s.tree().unwrap().seq, 1);
        // The answer got lost, so it's asked for again.
        update(&mut s, r#"{"seq":6}"#, now + Duration::from_secs(2));
        assert_eq!(s.take_replies(), [Reply::Demand]);
        update(&mut s, &FULL.replace("\"seq\":1", "\"seq\":7"), now);
        update(&mut s, r#"{"seq":8}"#, now);
        assert!(s.take_replies().is_empty());
        assert_eq!(s.tree().unwrap().seq, 8);
    }

    #[test]
    fn a_bad_full_update_does_not_loop() {
        let now = Instant::now();
        let mut s = started(now);
        update(&mut s, r#"{"full":true,"seq":2,"root":1,"focus":1,"name":"t","nodes":[]}"#, now);
        assert!(s.take_replies().is_empty());
        assert_eq!(s.tree().unwrap().seq, 1);
    }

    #[test]
    fn actions_need_a_listing_node_and_a_willing_program() {
        let mut s = started(Instant::now());
        assert!(!s.act(2, Request::Standard("click")));
        s.set_accepts(Accepts { numeric: true, text: false });
        assert!(s.act(2, Request::Standard("click")));
        assert!(s.act(65538, Request::Custom(3)));
        assert!(!s.act(65538, Request::Standard("click")));
        assert!(!s.act(9, Request::Standard("click")));
        assert!(!s.act(2, Request::SetValue("y".into())));
        let sent: Vec<_> = s.take_replies().iter().map(|r| String::from_utf8(r.to_bytes()).unwrap()).collect();
        assert_eq!(sent, ["\x1b[?508;4;0;2;1y", "\x1b[?508;4;1;2;12;3y"]);
    }

    #[test]
    fn text_actions_are_encoded_for_each_transport() {
        let action = Reply::Action { node: 2, request: Request::SetValue("cargo t".into()) };
        // The example in §9.3.
        assert_eq!(action.to_bytes(), b"\x1b]508;t=action:node=2:do=set_value;eyJ2YWx1ZSI6ImNhcmdvIHQifQ==\x1b\\");
        let line: Value = serde_json::from_slice(&action.to_line()).unwrap();
        assert_eq!(line, json!({"t":"action","node":2,"do":"set_value","data":{"value":"cargo t"}}));
    }

    #[test]
    fn a_new_session_starts_clean() {
        let now = Instant::now();
        let mut s = started(now);
        s.set_accepts(Accepts { numeric: true, text: true });
        s.enable(now);
        assert!(s.tree().is_none());
        assert_eq!(s.accepts(), Accepts::default());
    }

    #[test]
    fn announcements_are_limited_and_the_last_one_wins() {
        let now = Instant::now();
        let mut s = started(now);
        for i in 0..9 {
            s.message(Message::Announce(format!(r#"{{"text":"{i}","priority":"assertive"}}"#).into()), now);
        }
        let texts: Vec<_> = s.take_announcements().into_iter().map(|a| a.text).collect();
        assert_eq!(texts, ["0", "1", "2", "8"]);
    }

    #[test]
    fn logs_never_carry_content() {
        let now = Instant::now();
        let mut s = started(now);
        update(&mut s, r#"{"seq":2,"nodes":[{"id":2,"role":"textbox","value":"hunter2","checked":"hunter2"}]}"#, now);
        update(&mut s, &FULL.replace("\"x\"", "\"hunter2\\u0007\""), now);
        let log = s.take_log().join("\n");
        assert!(log.contains("rejected") && !log.contains("hunter2"), "{log}");
    }
}
