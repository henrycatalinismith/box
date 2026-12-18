//! Accessibility trees from molerat apps running in Box's panes.
//!
//! An app built with molerat's `box` feature connects to a Unix socket at
//! `BOX_A11Y_SOCK`, says which zellij session and pane it's in, and sends
//! its semantic tree as a JSON line each time it changes. While that pane
//! is focused, the tree takes the place of the terminal's own synthetic
//! children (the live region and cursor line), with the app's focus as
//! the terminal's active descendant, so VoiceOver reads the app's lists,
//! buttons and text rather than its box drawing. Actions VoiceOver
//! requests on those nodes go back down the same socket.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use accesskit::{Action, Live, NodeId, Role, Toggled};
use serde::{Deserialize, Serialize};

const SOCKET_ENV: &str = "BOX_A11Y_SOCK";

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Incoming {
    Hello { session: String, pane: u64, name: String, pid: u32 },
    Tree(Tree),
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Outgoing {
    Action { node: u64, action: Action },
}

/// An app's semantic tree, as the app sent it.
#[derive(Deserialize)]
pub struct Tree {
    pub focus: u64,
    pub nodes: Vec<WireNode>,
}

#[derive(Deserialize)]
pub struct WireNode {
    pub id: u64,
    pub role: Role,
    label: Option<String>,
    value: Option<String>,
    description: Option<String>,
    #[serde(default)]
    pub children: Vec<u64>,
    #[serde(default)]
    pub actions: Vec<Action>,
    selected: Option<bool>,
    expanded: Option<bool>,
    toggled: Option<Toggled>,
    live: Option<Live>,
    #[serde(default)]
    disabled: bool,
    #[serde(default)]
    hidden: bool,
    numeric_value: Option<f64>,
    min_numeric_value: Option<f64>,
    max_numeric_value: Option<f64>,
    position_in_set: Option<usize>,
    size_of_set: Option<usize>,
    row_count: Option<usize>,
    column_count: Option<usize>,
    row_index: Option<usize>,
    column_index: Option<usize>,
}

/// An app connected from a pane.
pub struct App {
    pub name: String,
    pub tree: Option<Arc<Tree>>,
    writer: UnixStream,
}

type Key = (String, u64);

static APPS: LazyLock<Mutex<HashMap<Key, App>>> = LazyLock::new(Default::default);

fn socket_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/box/a11y.sock"))
}

/// Points zellij servers Box starts, and so the apps in their panes, at
/// the socket. Must run before any threads start, because it calls
/// `env::set_var`.
pub fn export_socket() {
    if let Some(path) = socket_path() {
        unsafe { std::env::set_var(SOCKET_ENV, path) };
    }
}

/// Listens for apps, calling `changed` whenever one connects, sends a
/// tree or goes away.
pub fn start(changed: impl Fn() + Send + Sync + 'static) {
    let Some(path) = socket_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("box: molerat socket unavailable: {e}");
            return;
        }
    };
    let changed = Arc::new(changed);
    std::thread::Builder::new()
        .name("molerat-listen".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let changed = changed.clone();
                let _ = std::thread::Builder::new().name("molerat-app".into()).spawn(move || serve(stream, &*changed));
            }
        })
        .ok();
}

fn serve(stream: UnixStream, changed: &(dyn Fn() + Send + Sync)) {
    let Ok(writer) = stream.try_clone() else { return };
    let mut writer = Some(writer);
    let mut key: Option<Key> = None;
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { break };
        match serde_json::from_str::<Incoming>(&line) {
            Ok(Incoming::Hello { session, pane, name, pid }) => {
                let Some(writer) = writer.take() else { continue };
                zellij::debug::event("molerat-connect", Some(&session), format!("{name} pid {pid} in pane {pane}"));
                let k = (session, pane);
                APPS.lock().unwrap().insert(k.clone(), App { name, tree: None, writer });
                key = Some(k);
            }
            Ok(Incoming::Tree(tree)) => {
                let Some(k) = &key else { continue };
                if let Some(app) = APPS.lock().unwrap().get_mut(k) {
                    if app.tree.is_none() {
                        zellij::debug::event("molerat-tree", Some(&k.0), format!("{} nodes from pane {}", tree.nodes.len(), k.1));
                    }
                    app.tree = Some(Arc::new(tree));
                }
            }
            Err(e) => {
                zellij::debug::event("molerat-bad-line", key.as_ref().map(|k| k.0.as_str()), e.to_string());
                continue;
            }
        }
        changed();
    }
    if let Some(k) = key {
        zellij::debug::event("molerat-disconnect", Some(&k.0), format!("pane {}", k.1));
        APPS.lock().unwrap().remove(&k);
        changed();
    }
}

/// The app in `pane` of `session` and its latest tree, if it has sent one.
pub fn tree(session: &str, pane: u64) -> Option<(String, Arc<Tree>)> {
    let apps = APPS.lock().unwrap();
    let Some(app) = apps.get(&(session.to_string(), pane)) else {
        static LAST: Mutex<String> = Mutex::new(String::new());
        let miss = format!("focused {session}/{pane}, apps {:?}", apps.keys().collect::<Vec<_>>());
        let mut last = LAST.lock().unwrap();
        if !apps.is_empty() && *last != miss {
            zellij::debug::event("molerat-miss", Some(session), miss.clone());
            *last = miss;
        }
        return None;
    };
    Some((app.name.clone(), app.tree.clone()?))
}

/// Asks the app in `pane` of `session` to perform `action` on `node`.
pub fn send_action(session: &str, pane: u64, node: u64, action: Action) {
    let mut apps = APPS.lock().unwrap();
    let Some(app) = apps.get_mut(&(session.to_string(), pane)) else { return };
    zellij::debug::event("molerat-action", Some(session), format!("{action:?} on {node} in pane {pane}"));
    let Ok(mut line) = serde_json::to_vec(&Outgoing::Action { node, action }) else { return };
    line.push(b'\n');
    let _ = app.writer.write_all(&line);
}

/// The id Box gives node `id` of the app in `pane` of `session`, unique
/// within the window.
pub fn node_id(session: &str, pane: u64, id: u64) -> NodeId {
    let mut hasher = std::hash::DefaultHasher::new();
    ("molerat", session, pane, id).hash(&mut hasher);
    NodeId(hasher.finish())
}

/// Every action the app's nodes take, as (Box's node id, the app's node
/// id, action), for registering listeners.
pub fn actions(session: &str, pane: u64, tree: &Tree) -> Vec<(NodeId, u64, Action)> {
    tree.nodes
        .iter()
        .flat_map(|n| n.actions.iter().map(move |a| (node_id(session, pane, n.id), n.id, *a)))
        .collect()
}

/// Grafts `tree` under the terminal, the element `builder` is building.
pub fn graft(builder: &mut gpui::A11ySubtreeBuilder, session: &str, pane: u64, name: &str, tree: &Tree) {
    let Some(root) = tree.nodes.first() else { return };
    let ids: HashMap<u64, NodeId> = tree.nodes.iter().map(|n| (n.id, node_id(session, pane, n.id))).collect();
    for wire in &tree.nodes {
        let mut node = accesskit::Node::new(wire.role);
        if wire.id == root.id {
            // The app's root is its window, which inside Box's is a group.
            node.set_role(Role::Group);
            node.set_label(wire.label.clone().unwrap_or_else(|| name.to_string()));
        } else if let Some(label) = &wire.label {
            node.set_label(label.clone());
        }
        if let Some(v) = &wire.value {
            node.set_value(v.clone());
        }
        if let Some(v) = &wire.description {
            node.set_description(v.clone());
        }
        node.set_children(wire.children.iter().filter_map(|c| ids.get(c).copied()).collect::<Vec<_>>());
        for action in &wire.actions {
            node.add_action(*action);
        }
        if let Some(v) = wire.selected {
            node.set_selected(v);
        }
        if let Some(v) = wire.expanded {
            node.set_expanded(v);
        }
        if let Some(v) = wire.toggled {
            node.set_toggled(v);
        }
        if let Some(v) = wire.live {
            node.set_live(v);
        }
        if wire.disabled {
            node.set_disabled();
        }
        if wire.hidden {
            node.set_hidden();
        }
        if let Some(v) = wire.numeric_value {
            node.set_numeric_value(v);
        }
        if let Some(v) = wire.min_numeric_value {
            node.set_min_numeric_value(v);
        }
        if let Some(v) = wire.max_numeric_value {
            node.set_max_numeric_value(v);
        }
        if let Some(v) = wire.position_in_set {
            node.set_position_in_set(v);
        }
        if let Some(v) = wire.size_of_set {
            node.set_size_of_set(v);
        }
        if let Some(v) = wire.row_count {
            node.set_row_count(v);
        }
        if let Some(v) = wire.column_count {
            node.set_column_count(v);
        }
        if let Some(v) = wire.row_index {
            node.set_row_index(v);
        }
        if let Some(v) = wire.column_index {
            node.set_column_index(v);
        }
        let id = ids[&wire.id];
        if wire.id == root.id {
            builder.push_child(id, node);
        } else {
            builder.push_descendant(id, node);
        }
    }
    if let Some(focus) = ids.get(&tree.focus) {
        builder.set_active_descendant(*focus);
    }
}
