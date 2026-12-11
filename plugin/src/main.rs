//! Streams a zellij session's tabs, panes and client focus to Box.
//!
//! Box runs `zellij pipe --name box-events` against each session. The
//! pipe stays open, and every time the session's state changes the plugin
//! writes it down the pipe as one line of JSON. This replaces polling the
//! session with `list-tabs`, `list-panes` and `list-clients`.

use std::collections::{BTreeMap, HashMap};

use zellij_tile::prelude::*;

/// What a pane runs and where, which zellij has no events for, is
/// checked this often while anyone is listening.
const REFRESH_SECS: f64 = 1.0;

/// Subscribers Box abandoned (by quitting, say) can't be detected, so
/// only the most recent ones are kept.
const MAX_SUBSCRIBERS: usize = 8;

#[derive(Default)]
struct State {
    tabs: Vec<TabInfo>,
    panes: PaneManifest,
    clients: Vec<ClientInfo>,
    subscribers: Vec<String>,
    last: String,
    ticking: bool,
}

register_plugin!(State);

impl ZellijPlugin for State {
    fn load(&mut self, _: BTreeMap<String, String>) {
        request_permission(&[PermissionType::ReadApplicationState, PermissionType::ReadCliPipes]);
        subscribe(&[
            EventType::TabUpdate,
            EventType::PaneUpdate,
            EventType::ListClients,
            EventType::CwdChanged,
            EventType::PermissionRequestResult,
            EventType::Timer,
        ]);
        set_selectable(false);
    }

    fn update(&mut self, event: Event) -> bool {
        match event {
            Event::TabUpdate(tabs) => {
                self.tabs = tabs;
                list_clients();
            }
            Event::PaneUpdate(panes) => {
                self.panes = panes;
                list_clients();
            }
            Event::ListClients(clients) => self.clients = clients,
            Event::CwdChanged(..) => {}
            Event::Timer(_) => {
                self.ticking = false;
                self.tick();
            }
            _ => return false,
        }
        self.publish();
        false
    }

    fn pipe(&mut self, message: PipeMessage) -> bool {
        if let PipeSource::Cli(id) = message.source {
            if message.name == "box-events" {
                // Holding the pipe's input keeps the CLI waiting, so its
                // output side stays open for updates.
                block_cli_pipe_input(&id);
                if self.subscribers.len() >= MAX_SUBSCRIBERS {
                    self.subscribers.remove(0);
                }
                self.subscribers.push(id.clone());
                list_clients();
                // A new subscriber is sent the state once there is one:
                // straight away, or with the first update.
                self.last.clear();
                self.publish();
                self.tick();
            }
        }
        false
    }

    fn render(&mut self, _: usize, _: usize) {}
}

impl State {
    fn tick(&mut self) {
        if self.subscribers.is_empty() || self.ticking {
            return;
        }
        self.ticking = true;
        set_timeout(REFRESH_SECS);
    }

    fn publish(&mut self) {
        // Until zellij has sent the tabs and panes, there's nothing true
        // to say: every session has at least one tab.
        if self.subscribers.is_empty() || self.tabs.is_empty() || self.panes.panes.is_empty() {
            return;
        }
        let snapshot = self.snapshot();
        if snapshot == self.last {
            return;
        }
        for id in &self.subscribers {
            cli_pipe_output(id, &snapshot);
        }
        self.last = snapshot;
    }

    /// The session's state in the shapes `list-tabs --json`,
    /// `list-panes --json` and `list-clients` give, as one JSON line.
    fn snapshot(&self) -> String {
        let tabs_by_position: HashMap<usize, &TabInfo> = self.tabs.iter().map(|t| (t.position, t)).collect();
        let mut panes = vec![];
        for (position, infos) in &self.panes.panes {
            let Some(tab) = tabs_by_position.get(position) else { continue };
            for info in infos {
                let id = if info.is_plugin { PaneId::Plugin(info.id) } else { PaneId::Terminal(info.id) };
                let (command, cwd) = if info.is_plugin {
                    (None, None)
                } else {
                    (
                        get_pane_running_command(id).ok().filter(|c| !c.is_empty()).map(|c| c.join(" ")),
                        get_pane_cwd(id).ok().map(|p| p.to_string_lossy().into_owned()),
                    )
                };
                panes.push(PaneListEntry {
                    pane_info: info.clone(),
                    tab_id: tab.tab_id,
                    tab_position: *position,
                    tab_name: tab.name.clone(),
                    pane_command: command,
                    pane_cwd: cwd,
                });
            }
        }
        panes.sort_by_key(|p| (p.tab_position, p.pane_info.is_plugin, p.pane_info.id));
        let clients: Vec<(bool, u32)> = self
            .clients
            .iter()
            .map(|c| match c.pane_id {
                PaneId::Terminal(id) => (false, id),
                PaneId::Plugin(id) => (true, id),
            })
            .collect();
        let value = serde_json::json!({ "tabs": self.tabs, "panes": panes, "clients": clients });
        format!("{value}\n")
    }
}
