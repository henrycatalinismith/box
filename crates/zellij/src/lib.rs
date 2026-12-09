use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub name: String,
    pub tabs: Vec<Tab>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Tab {
    #[serde(rename = "tab_id")]
    pub id: u64,
    pub position: usize,
    pub name: String,
    pub active: bool,
    #[serde(skip)]
    pub panes: Vec<Pane>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Pane {
    pub id: u64,
    pub tab_id: u64,
    pub title: String,
    pub is_plugin: bool,
    pub is_focused: bool,
    pub is_floating: bool,
    pub is_suppressed: bool,
    /// The command zellij reports for the pane's process.
    pub pane_command: Option<String>,
    pub pane_cwd: Option<String>,
    #[serde(default)]
    pub attention: Attention,
    #[serde(default)]
    pub program_status: Vec<ProgramStatus>,
    /// Where the pane sits in the tab, in cells, including its frame.
    #[serde(default)]
    pub pane_x: usize,
    #[serde(default)]
    pub pane_y: usize,
    #[serde(default)]
    pub pane_columns: usize,
    #[serde(default)]
    pub pane_rows: usize,
    /// The pane's content area, inside its frame.
    #[serde(default)]
    pub pane_content_x: usize,
    #[serde(default)]
    pub pane_content_y: usize,
    #[serde(default)]
    pub pane_content_columns: usize,
    #[serde(default)]
    pub pane_content_rows: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Attention {
    pub status: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct ProgramStatus {
    pub state: String,
}

fn is_busy_state(state: &str) -> bool {
    matches!(state, "Working" | "Busy")
}

impl Pane {
    /// Whether a program in this pane (e.g. an agent) reports that it's working.
    pub fn is_busy(&self) -> bool {
        is_busy_state(&self.attention.status)
            || self.program_status.iter().any(|p| is_busy_state(&p.state))
    }

    /// Whether zellij draws a frame around the pane. Sessions started
    /// before box turned frames on have none.
    pub fn has_frame(&self) -> bool {
        self.pane_content_y > self.pane_y
    }

    /// The id zellij's `--pane-id` options take.
    pub fn qualified_id(&self) -> String {
        format!("{}_{}", if self.is_plugin { "plugin" } else { "terminal" }, self.id)
    }
}

impl Tab {
    pub fn is_busy(&self) -> bool {
        self.panes.iter().any(|p| !p.is_plugin && p.is_busy())
    }

    /// The pane the user is looking at in this tab.
    pub fn focused_pane(&self) -> Option<&Pane> {
        let visible = || self.panes.iter().filter(|p| !p.is_plugin && !p.is_suppressed);
        visible().find(|p| p.is_focused && !p.is_floating).or_else(|| visible().next())
    }
}

fn zellij() -> Command {
    let mut cmd = Command::new("zellij");
    // Allow driving zellij from inside a zellij pane.
    cmd.env_remove("ZELLIJ").env_remove("ZELLIJ_SESSION_NAME");
    cmd
}

fn run(cmd: &mut Command) -> Result<String> {
    let out = match cmd.output() {
        Ok(out) => out,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            bail!("zellij isn't installed, or isn't on PATH")
        }
        Err(e) => return Err(e).context("failed to run zellij"),
    };
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn list_sessions() -> Result<Vec<Session>> {
    let out = match run(zellij().args(["list-sessions", "--no-formatting"])) {
        Ok(out) => out,
        Err(e) if e.to_string().contains("No active zellij sessions") => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    // Exited sessions are resurrectable but not running; skip them.
    let names: Vec<String> = out
        .lines()
        .filter(|line| !line.contains("EXITED"))
        .filter_map(|line| line.split_whitespace().next().map(str::to_string))
        .collect();
    // Each query is a separate zellij process talking to the server, so
    // query every session at once rather than one after another.
    Ok(std::thread::scope(|scope| {
        let handles: Vec<_> = names
            .iter()
            .map(|name| scope.spawn(move || list_tabs(name).unwrap_or_default()))
            .collect();
        names
            .iter()
            .zip(handles)
            .map(|(name, handle)| Session { name: name.clone(), tabs: handle.join().unwrap_or_default() })
            .collect()
    }))
}

/// Names of every session, including exited ones that can be resurrected.
pub fn session_names() -> Result<Vec<String>> {
    let out = match run(zellij().args(["list-sessions", "--no-formatting"])) {
        Ok(out) => out,
        Err(e) if e.to_string().contains("No active zellij sessions") => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    Ok(out.lines().filter_map(|line| line.split_whitespace().next().map(str::to_string)).collect())
}

/// Rename a session. zellij only logs a failed rename, so check that the
/// new name took effect.
pub fn rename_session(session: &str, name: &str) -> Result<()> {
    if session_names()?.iter().any(|n| n == name) {
        bail!("a session named {name} already exists");
    }
    action(session, &["rename-session", name])?;
    if !session_names()?.iter().any(|n| n == name) {
        bail!("zellij couldn't rename {session} to {name}");
    }
    Ok(())
}

pub fn list_tabs(session: &str) -> Result<Vec<Tab>> {
    let (tabs, panes) = std::thread::scope(|scope| {
        let panes = scope.spawn(|| list_panes(session).unwrap_or_default());
        let tabs = run(zellij().args(["--session", session, "action", "list-tabs", "--json", "--state"]));
        (tabs, panes.join().unwrap_or_default())
    });
    let mut tabs: Vec<Tab> = serde_json::from_str(&tabs?)?;
    tabs.sort_by_key(|t| t.position);
    for tab in &mut tabs {
        tab.panes = panes.iter().filter(|p| p.tab_id == tab.id).cloned().collect();
    }
    Ok(tabs)
}

pub fn list_panes(session: &str) -> Result<Vec<Pane>> {
    let out = run(zellij().args(["--session", session, "action", "list-panes", "--json", "--all"]))?;
    Ok(serde_json::from_str(&out)?)
}

pub fn action(session: &str, args: &[&str]) -> Result<()> {
    run(zellij().args(["--session", session, "action"]).args(args)).map(|_| ())
}

pub fn go_to_tab(session: &str, tab_id: u64) -> Result<()> {
    action(session, &["go-to-tab-by-id", &tab_id.to_string()])
}

/// Kill a session if it's running and delete it so it can't be resurrected.
pub fn delete_session(session: &str) -> Result<()> {
    run(zellij().args(["delete-session", "--force", session])).map(|_| ())
}

const LAYOUT: &str = "layout {
    default_tab_template {
        children
    }
    tab {
        pane
    }
}
";

/// zellij's default theme with pane frames drawn in the pane background
/// colour, so frame cells painted before box's pane positions catch up
/// don't show.
const THEME: &str = include_str!("../assets/theme.kdl");

/// Write box's own zellij config, which has no tab or status bars and starts
/// locked so the native UI owns all the chrome and keys. Pane frames stay
/// on: box hides them and draws its own chrome in the space they take.
/// It replaces the user's zellij config rather than merging with it.
fn write_config() -> Result<std::path::PathBuf> {
    let home = std::env::var_os("HOME").context("HOME isn't set")?;
    let dir = std::path::Path::new(&home).join("Library/Application Support/box/zellij");
    std::fs::create_dir_all(&dir)?;
    let layout = dir.join("layout.kdl");
    std::fs::write(&layout, LAYOUT)?;
    let config = dir.join("config.kdl");
    std::fs::write(
        &config,
        format!(
            "default_layout {:?}\n\
             default_mode \"locked\"\n\
             pane_frames true\n\
             simplified_ui true\n\
             show_startup_tips false\n\
             show_release_notes false\n\
             theme \"box\"\n\
             {THEME}",
            layout.to_string_lossy()
        ),
    )?;
    Ok(config)
}

/// Command that attaches a client to `session` (creating it if needed).
/// The layout only takes effect for new sessions; existing ones keep theirs.
pub fn attach_command(session: &str) -> Result<Vec<String>> {
    let config = write_config()?;
    Ok(vec![
        "zellij".into(),
        "--config".into(),
        config.to_string_lossy().into_owned(),
        "attach".into(),
        "--create".into(),
        session.into(),
    ])
}
