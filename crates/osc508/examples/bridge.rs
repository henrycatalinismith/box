//! Runs a program that speaks OSC 508 in escape sequences inside zellij,
//! which drops them, by carrying them to Box over the socket:
//!
//!     cargo run -p osc508 --example bridge -- <program> [args...]
//!
//! To the program this looks like a terminal with OSC 508 support. Wrap a
//! shell to cover everything run from it.

mod common;

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use osc508::inband::{Assembler, Event, Modes, Scanner};
use osc508::session::{NUMERIC_ACTIONS, Message, Reply, Request};
use osc508::{MODE, MODE_ACTIONS};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use serde_json::{Value, json};

fn pty_size() -> PtySize {
    let (cols, rows) = common::size();
    PtySize { cols, rows, ..Default::default() }
}

/// A line from Box as the escape sequence a terminal would send.
fn to_bytes(line: &Value) -> Option<Vec<u8>> {
    let data = &line["data"];
    let reply = match line["t"].as_str()? {
        "caps" => {
            let n = |key: &str| line[key].as_u64().unwrap_or(0);
            return Some(format!("\x1b[?508;1;{};{};{};{};{}y", n("v"), n("chunk"), n("msg"), n("nodes"), n("flags")).into_bytes());
        }
        "demand" => Reply::Demand,
        "idle" => Reply::Idle,
        "action" => {
            let request = match line["do"].as_str()? {
                "custom" => Request::Custom(data["id"].as_u64()? as u16),
                "set_value" => match data["value"].as_str() {
                    Some(v) => Request::SetValue(v.into()),
                    None => Request::SetNumber(data["num"].as_f64()?),
                },
                "set_selection" => Request::SetSelection { anchor: data["anchor"].as_u64()? as usize, focus: data["focus"].as_u64()? as usize },
                name => Request::Standard(NUMERIC_ACTIONS.iter().find(|(n, _)| *n == name)?.0),
            };
            Reply::Action { node: line["node"].as_u64()? as u32, request }
        }
        _ => return None,
    };
    Some(reply.to_bytes())
}

struct Bridge {
    name: String,
    input: mpsc::Sender<Vec<u8>>,
    assembler: Assembler,
    modes: Modes,
    wanted: [bool; 3],
    /// The modes the socket was last told about.
    enabled: [bool; 3],
    socket: Option<UnixStream>,
    alt: bool,
    began_on_alt: bool,
}

impl Bridge {
    fn handle(&mut self, event: Event) {
        match event {
            // zellij answers the fence after this, so the order is right.
            Event::Query(mode) => {
                if let Some(reply) = self.modes.report(mode) {
                    let _ = self.input.send(reply.into_bytes());
                }
            }
            Event::Mode(mode, on) => {
                if mode == MODE {
                    self.end();
                    self.wanted = [on, false, false];
                    self.began_on_alt = self.alt;
                } else if self.wanted[0] {
                    self.wanted[if mode == MODE_ACTIONS { 1 } else { 2 }] = on;
                }
            }
            Event::AltScreen(on) => {
                self.alt = on;
                if !on && self.began_on_alt {
                    self.end();
                }
            }
            Event::Gone => self.end(),
            Event::Osc { len, params, payload } => {
                let Some(message) = self.assembler.push(len, &params, &payload, Instant::now()) else { return };
                self.sync();
                let Some(socket) = &mut self.socket else { return };
                let (kind, json) = match &message {
                    Message::Update(json) => ("update", &json[..]),
                    Message::Announce(json) => ("announce", &json[..]),
                    Message::Clear => ("clear", &b"{}"[..]),
                };
                if let Ok(mut line @ Value::Object(_)) = serde_json::from_slice(json) {
                    line["t"] = kind.into();
                    common::send(socket, line);
                }
            }
            Event::Sync(_) => {}
        }
    }

    /// Tells the socket about mode changes, all at once: `enable` starts a
    /// new session, so one per mode would ask for a tree each time.
    fn sync(&mut self) {
        if !self.wanted[0] || self.enabled == self.wanted {
            return;
        }
        if self.socket.is_none() {
            self.socket = common::connect(&self.name);
            if let Some(socket) = &self.socket {
                let (lines, input) = (common::lines(socket), self.input.clone());
                std::thread::spawn(move || lines.filter_map(|l| to_bytes(&l)).try_for_each(|b| input.send(b)));
            }
        }
        if let Some(socket) = &mut self.socket {
            common::send(socket, json!({"t": "enable", "actions": self.wanted[1], "text_actions": self.wanted[2]}));
            self.enabled = self.wanted;
        }
    }

    /// Closing the connection is the socket's `disable`.
    fn end(&mut self) {
        if let Some(socket) = self.socket.take() {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
        self.assembler = Assembler::default();
        (self.wanted, self.enabled) = Default::default();
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let name = args.first().context("usage: bridge <program> [args...]")?.clone();
    let mut cmd = CommandBuilder::new(&name);
    cmd.args(&args[1..]);
    cmd.cwd(std::env::current_dir()?);
    let pair = native_pty_system().openpty(pty_size())?;
    let mut child = pair.slave.spawn_command(cmd)?;
    drop(pair.slave);
    let mut output = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    let raw = common::Raw::new();

    let (input, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        for bytes in rx {
            if writer.write_all(&bytes).and_then(|()| writer.flush()).is_err() {
                break;
            }
        }
    });
    let typed = input.clone();
    std::thread::spawn(move || {
        let mut buf = [0; 4096];
        while let Ok(n @ 1..) = std::io::stdin().read(&mut buf) {
            if typed.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let master = pair.master;
    std::thread::spawn(move || {
        let mut last = pty_size();
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let now = pty_size();
            if now != last {
                let _ = master.resize(now);
                last = now;
            }
        }
    });

    // Without Box there's nobody to answer for, so queries go unanswered
    // and the program sees an ordinary terminal.
    let reachable = common::connect(&name).is_some();
    let mut bridge = Bridge {
        name,
        input,
        assembler: Assembler::default(),
        modes: Modes::default(),
        wanted: [false; 3],
        enabled: [false; 3],
        socket: None,
        alt: false,
        began_on_alt: false,
    };
    let mut scanner = Scanner::default();
    let mut out = std::io::stdout();
    let mut buf = [0; 64 * 1024];
    while let Ok(n @ 1..) = output.read(&mut buf) {
        let mut bytes = &buf[..n];
        while !bytes.is_empty() {
            let (n, events) = scanner.next(bytes);
            let (done, rest) = bytes.split_at(n);
            if reachable {
                // Before the bytes go on, so zellij's reply to the fence
                // can't overtake the reply to the query.
                events.into_iter().for_each(|e| bridge.handle(e));
            }
            out.write_all(done)?;
            bytes = rest;
        }
        out.flush()?;
        bridge.sync();
    }
    bridge.end();
    let status = child.wait()?;
    drop(raw);
    std::process::exit(status.exit_code() as i32);
}
