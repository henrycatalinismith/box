//! A history search like the spec's worked example (§16), for trying a
//! terminal's OSC 508 support by ear.
//!
//!     cargo run -p osc508 --example demo [-- --inband | --socket]
//!
//! Type to filter, ↑ ↓ to move, Enter to choose, Ctrl-C to quit. It uses
//! escape sequences if the terminal answers the query, otherwise the
//! socket, and the last line shows which, and what has gone back and forth.

mod common;

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;

use osc508::inband::encode;
use serde_json::{Value, json};

const HISTORY: [&str; 8] = [
    "cargo build --release",
    "cargo test",
    "cargo fmt",
    "git status",
    "git commit --amend",
    "ls -la",
    "ssh darkstar",
    "brew upgrade",
];
const ROOT: u32 = 1;
const SEARCH: u32 = 2;
const STATUS: u32 = 3;
const RESULTS: u32 = 4;
const FIRST_RESULT: u32 = 10;

enum Input {
    Key(Key),
    /// DECRPM for mode 2508.
    Supported(bool),
    /// DA1: anything unanswered by now won't be.
    Fence,
    Capabilities,
    Demand,
    Idle,
    Action { node: u32, name: String, data: Value },
}

enum Key {
    Char(char),
    Backspace,
    Up,
    Down,
    Enter,
    Quit,
}

struct Parser(mpsc::Sender<Input>);

impl vte::Perform for Parser {
    fn print(&mut self, c: char) {
        let _ = self.0.send(Input::Key(if c == '\x7f' { Key::Backspace } else { Key::Char(c) }));
    }

    fn execute(&mut self, byte: u8) {
        let key = match byte {
            b'\r' => Key::Enter,
            3 => Key::Quit,
            8 => Key::Backspace,
            _ => return,
        };
        let _ = self.0.send(Input::Key(key));
    }

    fn csi_dispatch(&mut self, params: &vte::Params, intermediates: &[u8], _: bool, action: char) {
        let p: Vec<u16> = params.iter().map(|p| p[0]).collect();
        let input = match (intermediates, action, &p[..]) {
            (b"", 'A', _) => Input::Key(Key::Up),
            (b"", 'B', _) => Input::Key(Key::Down),
            (b"?$", 'y', [2508, state, ..]) => Input::Supported(*state == 1 || *state == 2),
            (b"?", 'c', _) => Input::Fence,
            (b"?", 'y', [508, 1, ..]) => Input::Capabilities,
            (b"?", 'y', [508, 2]) => Input::Demand,
            (b"?", 'y', [508, 3]) => Input::Idle,
            (b"?", 'y', [508, 4, hi, lo, code, ..]) => {
                let name = osc508::session::NUMERIC_ACTIONS.iter().find(|(_, c)| c == code).map_or("custom", |(n, _)| n);
                Input::Action { node: u32::from(*hi) << 16 | u32::from(*lo), name: name.into(), data: Value::Null }
            }
            _ => return,
        };
        let _ = self.0.send(input);
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _: bool) {
        let [b"508", args, payload] = params else { return };
        let args = String::from_utf8_lossy(args).into_owned();
        let get = |key: &str| args.split(':').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| v.to_string());
        let (Some(node), Some(name)) = (get("node").and_then(|n| n.parse().ok()), get("do")) else { return };
        let data = osc508::inband::decode(payload).and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        let _ = self.0.send(Input::Action { node, name, data });
    }
}

enum Transport {
    None,
    InBand,
    Socket(UnixStream),
}

struct App {
    query: String,
    selected: usize,
    chosen: Option<String>,
    transport: Transport,
    demanded: bool,
    seq: u64,
    /// The nodes as last sent, to send only what changes.
    sent: BTreeMap<u32, Value>,
    heard: String,
}

impl App {
    fn results(&self) -> Vec<(usize, &'static str)> {
        HISTORY.iter().copied().enumerate().filter(|(_, h)| h.contains(&self.query)).collect()
    }

    fn nodes(&self) -> BTreeMap<u32, Value> {
        let results = self.results();
        let caret = self.query.chars().count();
        let ids: Vec<u32> = results.iter().map(|(i, _)| FIRST_RESULT + *i as u32).collect();
        let mut nodes = vec![
            json!({"id": ROOT, "role": "group", "label": "Search history", "children": [SEARCH, STATUS, RESULTS]}),
            json!({"id": SEARCH, "role": "searchbox", "label": "Search", "value": self.query, "actions": ["set_value"],
                "sel": {"anchor": caret, "focus": caret}, "bounds": [0, 0, 60, 1]}),
            json!({"id": STATUS, "role": "status", "value": format!("{} results", results.len()), "bounds": [0, 1, 60, 1]}),
            json!({"id": RESULTS, "role": "listbox", "label": "Results", "children": ids, "bounds": [0, 2, 60, results.len()]}),
        ];
        for (row, (i, text)) in results.iter().enumerate() {
            nodes.push(json!({"id": FIRST_RESULT + *i as u32, "role": "option", "label": text, "selected": row == self.selected,
                "pos": row + 1, "size": results.len(), "actions": ["click", "focus"], "bounds": [0, row + 2, 60, 1]}));
        }
        nodes.into_iter().map(|n| (n["id"].as_u64().unwrap() as u32, n)).collect()
    }

    fn draw(&mut self) {
        let mut out = String::from("\x1b[?2026h\x1b[H\x1b[2J");
        out += &format!("> {}\r\n{} results\r\n", self.query, self.results().len());
        for (row, (_, text)) in self.results().iter().enumerate() {
            out += &if row == self.selected { format!("\x1b[7m {text} \x1b[0m\r\n") } else { format!(" {text}\r\n") };
        }
        if let Some(chosen) = &self.chosen {
            out += &format!("\r\nran: {chosen}\r\n");
        }
        let transport = match self.transport {
            Transport::None => "no OSC 508 support found",
            Transport::InBand => "in-band",
            Transport::Socket(_) => "socket",
        };
        let state = if self.demanded { "demanded" } else { "idle" };
        out += &format!("\r\n\x1b[2m{transport}, {state}, seq {}, last heard: {}\x1b[0m\x1b[1;{}H", self.seq, self.heard, self.query.chars().count() + 3);
        let in_band = matches!(self.transport, Transport::InBand);
        if let Some(update) = self.update() {
            match &mut self.transport {
                Transport::Socket(s) => {
                    let mut line = update;
                    line["t"] = "update".into();
                    common::send(s, line);
                }
                _ if in_band => out += &osc("update", self.seq, &update),
                _ => {}
            }
        }
        out += "\x1b[?2026l";
        print(&out);
    }

    /// What changed since the last update, or everything if nothing has
    /// been sent since the last `demand`.
    fn update(&mut self) -> Option<Value> {
        if !self.demanded {
            return None;
        }
        let nodes = self.nodes();
        let full = self.sent.is_empty();
        let changed: Vec<_> = nodes.iter().filter(|(id, n)| self.sent.get(id) != Some(n)).map(|(_, n)| n.clone()).collect();
        if changed.is_empty() {
            return None;
        }
        self.seq += 1;
        let focus = self.results().get(self.selected).map_or(SEARCH, |(i, _)| FIRST_RESULT + *i as u32);
        let mut update = json!({"seq": self.seq, "focus": focus, "nodes": changed});
        if full {
            update["full"] = true.into();
            update["root"] = ROOT.into();
            update["name"] = "demo".into();
        }
        self.sent = nodes;
        Some(update)
    }

    fn choose(&mut self) {
        let Some((_, text)) = self.results().get(self.selected).copied() else { return };
        self.chosen = Some(text.into());
        let message = json!({"text": format!("Ran {text}"), "priority": "assertive"});
        match &mut self.transport {
            Transport::InBand => print(&osc("announce", self.seq, &message)),
            Transport::Socket(s) => {
                let mut line = message;
                line["t"] = "announce".into();
                common::send(s, line);
            }
            Transport::None => {}
        }
    }

    /// False to quit.
    fn handle(&mut self, input: Input) -> bool {
        match input {
            Input::Key(Key::Quit) => return false,
            Input::Key(Key::Char(c)) => {
                self.query.push(c);
                self.selected = 0;
            }
            Input::Key(Key::Backspace) => {
                self.query.pop();
                self.selected = 0;
            }
            Input::Key(Key::Up) => self.selected = self.selected.saturating_sub(1),
            Input::Key(Key::Down) => self.selected = (self.selected + 1).min(self.results().len().saturating_sub(1)),
            Input::Key(Key::Enter) => self.choose(),
            Input::Supported(_) | Input::Fence => {}
            Input::Capabilities => self.heard = "capabilities".into(),
            Input::Demand => {
                self.demanded = true;
                self.sent.clear();
                self.heard = "demand".into();
            }
            Input::Idle => {
                self.demanded = false;
                self.heard = "idle".into();
            }
            Input::Action { node, name, data } => {
                self.heard = format!("{name} on {node}");
                let row = self.results().iter().position(|(i, _)| FIRST_RESULT + *i as u32 == node);
                match (name.as_str(), row) {
                    ("focus", Some(row)) => self.selected = row,
                    ("click", Some(row)) => {
                        self.selected = row;
                        self.choose();
                    }
                    ("set_value", None) if node == SEARCH => {
                        self.query = data["value"].as_str().unwrap_or_default().into();
                        self.selected = 0;
                    }
                    _ => {}
                }
            }
        }
        true
    }
}

/// `payload` as one OSC 508 message, in as many chunks as it takes.
fn osc(kind: &str, id: u64, payload: &Value) -> String {
    let full = if payload["full"] == true { ":f=1" } else { "" };
    let payload = encode(payload.to_string().as_bytes());
    let chunks: Vec<_> = payload.as_bytes().chunks(4000).collect();
    let last = chunks.len() - 1;
    let chunk = |(n, c): (usize, &&[u8])| {
        let more = if n < last { ":m=1" } else { "" };
        format!("\x1b]508;t={kind}{full}:i={id}{more};{}\x1b\\", std::str::from_utf8(c).unwrap())
    };
    chunks.iter().enumerate().map(chunk).collect()
}

fn print(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}

fn main() {
    let only = std::env::args().nth(1);
    let Some(_raw) = common::Raw::new() else {
        eprintln!("demo needs a terminal");
        return;
    };
    let (tx, rx) = mpsc::channel();
    let keys = tx.clone();
    std::thread::spawn(move || {
        let (mut parser, mut perform) = (vte::Parser::new(), Parser(keys));
        let mut buf = [0; 4096];
        while let Ok(n @ 1..) = std::io::stdin().read(&mut buf) {
            parser.advance(&mut perform, &buf[..n]);
        }
        let _ = perform.0.send(Input::Key(Key::Quit));
    });

    let mut transport = Transport::None;
    print("\x1b[?1049h");
    if only.as_deref() != Some("--socket") {
        print("\x1b[?2508$p\x1b[c");
        while let Ok(input) = rx.recv_timeout(Duration::from_secs(1)) {
            match input {
                Input::Supported(true) => transport = Transport::InBand,
                Input::Fence => break,
                _ => {}
            }
        }
    }
    if matches!(transport, Transport::InBand) {
        print("\x1b[?2508h\x1b[?2509h\x1b[?2510h");
    } else if only.as_deref() != Some("--inband")
        && let Some(mut stream) = common::connect("demo")
    {
        common::send(&mut stream, json!({"t": "enable", "actions": true, "text_actions": true}));
        let incoming = common::lines(&stream);
        std::thread::spawn(move || {
            for line in incoming {
                let input = match line["t"].as_str() {
                    Some("caps") => Input::Capabilities,
                    Some("demand") => Input::Demand,
                    Some("idle") => Input::Idle,
                    Some("action") => Input::Action {
                        node: line["node"].as_u64().unwrap_or(0) as u32,
                        name: line["do"].as_str().unwrap_or_default().into(),
                        data: line["data"].clone(),
                    },
                    _ => continue,
                };
                if tx.send(input).is_err() {
                    break;
                }
            }
        });
        transport = Transport::Socket(stream);
    }

    let mut app = App {
        query: String::new(),
        selected: 0,
        chosen: None,
        transport,
        demanded: false,
        seq: 0,
        sent: BTreeMap::new(),
        heard: "nothing".into(),
    };
    app.draw();
    while let Ok(input) = rx.recv() {
        if !app.handle(input) {
            break;
        }
        app.draw();
    }
    print("\x1b[?2508l\x1b[?1049l");
}
