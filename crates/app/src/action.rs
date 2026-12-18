//! Everything the user can ask Box to do, whether by keyboard shortcut,
//! command palette, context menu or click. Every one goes through
//! `Workspace::dispatch`, which logs it as a box-action for the debug view.

use gpui::{ClipboardEntry, Context};

use crate::commands::CommandId;
use crate::context_menu::ContextMenu;
use crate::debug_view::DebugTab;
use crate::palette::{self, CloseTarget, Palette, RenameTarget};
use crate::{EdgeAxis, Workspace, about, box_action, config, find, notify};

#[derive(Clone, Debug)]
pub enum Action {
    // Sessions
    NewSession,
    NewRemoteSession,
    StartSession(Option<zellij::Project>),
    StartRemoteSession(String),
    CreateRemoteSession { host: String, taken: Vec<String> },
    AttachRemoteSession { host: String, name: String },
    NewHost,
    DeleteHost(String),
    ActivateSession(String),
    ToggleCollapsed(String),
    RenameSession(String),
    CloseSession(String),
    DetachSession(String),
    SaveRemoteHost(String),

    // Tabs
    NewTab(String),
    SelectTab { session: String, tab_id: u64 },
    SelectDebugTab(DebugTab),
    NextTab,
    PreviousTab,
    MoveTab { session: String, tab_id: u64, to: usize },
    RenameTab { session: String, tab_id: u64 },
    CloseTab { session: String, tab_id: u64 },
    ToggleSuspended { session: String, tab_id: u64 },

    // Panes in the active tab. `None` means the focused pane.
    FocusPane(u64),
    MoveFocus(&'static str),
    SplitPane { pane: Option<u64>, direction: &'static str },
    ToggleZoom(Option<u64>),
    ResizePane { session: String, pane: (u64, bool, String), axis: EdgeAxis, target: usize },
    RenamePane(Option<u64>),
    ClosePane(Option<String>),

    // Palette results
    Rename(RenameTarget, String),
    ConfirmClose(CloseTarget),
    ChooseSetting(palette::Choice),
    ClosePalette,

    // Terminal
    Paste,
    ClearScreen(String),
    ResetTerminal,
    OpenUrl(String),
    OpenFile { path: String, line: Option<u32> },

    // Find bar
    Find,
    FindNext,
    FindPrevious,
    ToggleFindCase,
    ToggleFindWord,
    CloseFind,

    // App
    OpenContextMenu(ContextMenu),
    CloseContextMenu,
    ResizeSidebar(f32),
    CommandPalette,
    Settings,
    ToggleSidebar,
    ToggleActivity,
    ToggleDebugView,
    ToggleAnnounceOutput,
    IncreaseFontSize,
    DecreaseFontSize,
    ResetFontSize,
    Restart,
    CopyVersionInfo,
}

impl Action {
    /// The session the action is about, if it names one.
    fn session(&self) -> Option<&str> {
        match self {
            Action::StartRemoteSession(_)
            | Action::CreateRemoteSession { .. }
            | Action::AttachRemoteSession { .. }
            | Action::NewHost
            | Action::DeleteHost(_) => None,
            Action::ActivateSession(s)
            | Action::ToggleCollapsed(s)
            | Action::RenameSession(s)
            | Action::CloseSession(s)
            | Action::DetachSession(s)
            | Action::SaveRemoteHost(s)
            | Action::NewTab(s)
            | Action::ClearScreen(s)
            | Action::SelectTab { session: s, .. }
            | Action::MoveTab { session: s, .. }
            | Action::RenameTab { session: s, .. }
            | Action::CloseTab { session: s, .. }
            | Action::ToggleSuspended { session: s, .. }
            | Action::ResizePane { session: s, .. }
            | Action::Rename(RenameTarget::Session(s) | RenameTarget::Tab { session: s, .. } | RenameTarget::Pane { session: s, .. }, _)
            | Action::ConfirmClose(CloseTarget::Session(s) | CloseTarget::Tab { session: s, .. } | CloseTarget::Pane { session: s, .. }) => Some(s),
            _ => None,
        }
    }

    fn uses_find(&self) -> bool {
        matches!(
            self,
            Action::Find | Action::FindNext | Action::FindPrevious | Action::ToggleFindCase | Action::ToggleFindWord | Action::Paste
        )
    }
}

impl Workspace {
    /// The action a command stands for right now, filling in the active
    /// session, tab or pane it applies to.
    pub(crate) fn command_action(&self, id: CommandId) -> Option<Action> {
        let active = || self.active.clone();
        let active_tab = || self.active_tab().map(|(s, t)| (s.to_string(), t.id));
        Some(match id {
            CommandId::NewTab => Action::NewTab(active()?),
            CommandId::NewSession => Action::NewSession,
            CommandId::NewRemoteSession => Action::NewRemoteSession,
            CommandId::SaveRemoteHost => Action::SaveRemoteHost(active()?),
            CommandId::CloseSession | CommandId::DeleteSession => Action::CloseSession(active()?),
            CommandId::DetachSession => Action::DetachSession(active()?),
            CommandId::Paste => Action::Paste,
            CommandId::ClearScreen => Action::ClearScreen(active()?),
            CommandId::ResetTerminal => Action::ResetTerminal,
            CommandId::Find => Action::Find,
            CommandId::FindNext => Action::FindNext,
            CommandId::FindPrevious => Action::FindPrevious,
            // Closes the focused pane, or the tab with its last one.
            CommandId::CloseTab => Action::ClosePane(None),
            CommandId::ToggleSuspended => {
                let (session, tab_id) = active_tab()?;
                Action::ToggleSuspended { session, tab_id }
            }
            CommandId::SplitRight => Action::SplitPane { pane: None, direction: "right" },
            CommandId::SplitLeft => Action::SplitPane { pane: None, direction: "left" },
            CommandId::SplitDown => Action::SplitPane { pane: None, direction: "down" },
            CommandId::SplitUp => Action::SplitPane { pane: None, direction: "up" },
            CommandId::ToggleZoom => Action::ToggleZoom(None),
            CommandId::FocusLeft => Action::MoveFocus("left"),
            CommandId::FocusRight => Action::MoveFocus("right"),
            CommandId::FocusUp => Action::MoveFocus("up"),
            CommandId::FocusDown => Action::MoveFocus("down"),
            CommandId::NextTab => Action::NextTab,
            CommandId::PreviousTab => Action::PreviousTab,
            CommandId::RenameSession => Action::RenameSession(active()?),
            CommandId::RenameTab => {
                let (session, tab_id) = active_tab()?;
                Action::RenameTab { session, tab_id }
            }
            CommandId::RenamePane => Action::RenamePane(None),
            CommandId::ToggleSidebar => Action::ToggleSidebar,
            CommandId::ToggleActivity => Action::ToggleActivity,
            CommandId::ToggleDebugView => Action::ToggleDebugView,
            CommandId::ToggleAnnounceOutput => Action::ToggleAnnounceOutput,
            CommandId::CommandPalette => Action::CommandPalette,
            CommandId::Settings => Action::Settings,
            CommandId::IncreaseFontSize => Action::IncreaseFontSize,
            CommandId::DecreaseFontSize => Action::DecreaseFontSize,
            CommandId::ResetFontSize => Action::ResetFontSize,
            CommandId::Restart => Action::Restart,
            CommandId::CopyVersionInfo => Action::CopyVersionInfo,
        })
    }

    pub(crate) fn run_command(&mut self, id: CommandId, cx: &mut Context<Self>) {
        if let Some(action) = self.command_action(id) {
            self.dispatch(action, cx);
        }
    }

    /// The action for a tab from `nav_order`, which may be one of box:debug's.
    pub(crate) fn go_to_action(&self, session: &str, tab_id: u64) -> Option<Action> {
        if session == crate::debug_view::SESSION {
            let tab = crate::debug_view::TABS.into_iter().find(|t| t.id() == tab_id)?;
            Some(Action::SelectDebugTab(tab))
        } else {
            Some(Action::SelectTab { session: session.to_string(), tab_id })
        }
    }

    /// Log an action and carry it out.
    pub(crate) fn dispatch(&mut self, action: Action, cx: &mut Context<Self>) {
        box_action(action.session().or(self.active.as_deref()), &format!("{action:?}"));
        if self.find.is_some() && !action.uses_find() && !matches!(action, Action::CloseFind) {
            self.close_find(cx);
        }
        match action {
            Action::NewSession => self.new_session(cx),
            Action::NewRemoteSession => self.new_remote_session(cx),
            Action::StartSession(project) => self.start_session(project, cx),
            Action::StartRemoteSession(address) => self.pick_remote_session(address, cx),
            Action::CreateRemoteSession { host, taken } => self.start_remote_session(host, taken, cx),
            Action::AttachRemoteSession { host, name } => self.attach_remote_session(host, name, cx),
            Action::NewHost => self.new_host(cx),
            Action::DeleteHost(name) => self.delete_host(&name, cx),
            Action::ActivateSession(name) => self.activate(&name, cx),
            Action::ToggleCollapsed(session) => self.toggle_collapsed(&session, cx),
            Action::RenameSession(session) => {
                self.palette = Some(Palette::rename(RenameTarget::Session(session.clone()), session));
            }
            Action::CloseSession(session) => self.request_close_session(&session, cx),
            Action::DetachSession(session) => self.detach_session(&session, cx),
            Action::SaveRemoteHost(session) => self.save_remote_host(&session, cx),

            Action::NewTab(session) => self.new_tab(&session, cx),
            Action::SelectTab { session, tab_id } => self.select_tab(&session, tab_id, cx),
            Action::SelectDebugTab(tab) => self.select_debug_tab(tab, cx),
            Action::NextTab => self.cycle_tab(true, cx),
            Action::PreviousTab => self.cycle_tab(false, cx),
            Action::MoveTab { session, tab_id, to } => self.move_tab(&session, tab_id, to, cx),
            Action::RenameTab { session, tab_id } => {
                let current = self.find_tab(&session, tab_id).map(|t| t.name.clone()).unwrap_or_default();
                self.palette = Some(Palette::rename(RenameTarget::Tab { session, tab_id }, current));
            }
            Action::CloseTab { session, tab_id } => self.request_close_tab(&session, tab_id, cx),
            Action::ToggleSuspended { session, tab_id } => self.toggle_suspended(&session, tab_id, cx),

            Action::FocusPane(pane_id) => self.focus_pane(pane_id, cx),
            Action::MoveFocus(direction) => self.move_focus(direction, cx),
            Action::SplitPane { pane, direction } => self.split_pane(pane, direction, cx),
            Action::ToggleZoom(pane) => self.toggle_zoom(pane, cx),
            Action::ResizePane { session, pane, axis, target } => self.resize_pane(session, pane, axis, target, cx),
            Action::RenamePane(pane_id) => {
                let Some((session, tab)) = self.active_tab() else { return };
                let pane = match pane_id {
                    Some(id) => tab.panes.iter().find(|p| p.id == id && !p.is_plugin),
                    None => tab.focused_pane(),
                };
                let Some(pane) = pane else { return };
                let target = RenameTarget::Pane { session: session.to_string(), pane_id: pane.qualified_id() };
                self.palette = Some(Palette::rename(target, pane.title.clone()));
            }
            Action::ClosePane(pane_id) => self.close_pane(pane_id, cx),

            Action::Rename(target, name) => self.rename(target, name, cx),
            Action::ConfirmClose(CloseTarget::Session(session)) => self.close_session(&session, cx),
            Action::ConfirmClose(CloseTarget::Tab { session, tab_id, .. }) => self.close_tab(&session, tab_id, cx),
            Action::ConfirmClose(CloseTarget::Pane { session, tab_id, pane_id }) => {
                // The confirmed pane may have become the tab's last one.
                let last = self.find_tab(&session, tab_id).is_some_and(|t| {
                    t.panes.iter().filter(|p| !p.is_plugin && !p.is_suppressed).count() <= 1
                });
                if last {
                    self.close_tab(&session, tab_id, cx);
                } else {
                    self.close_pane_now(&session, Some(pane_id), cx);
                }
            }
            Action::ChooseSetting(choice) => {
                if choice == palette::Choice::Toggle(palette::Setting::Notifications, true) {
                    notify::request_permission();
                }
                if let Err(e) = choice.save() {
                    eprintln!("couldn't save the setting: {e}");
                    config::load();
                }
                self.previewing = None;
            }
            Action::ClosePalette => self.palette = None,

            Action::Paste => self.paste(cx),
            Action::ClearScreen(session) => {
                // Clear the pane and its scrollback, then send Ctrl-L so the
                // shell redraws its prompt at the top.
                let actions = vec![vec!["clear".into()], vec!["write".into(), "12".into()]];
                self.run_actions(&session, actions, cx);
            }
            Action::ResetTerminal => {
                if let Some(term) = self.active_terminal() {
                    term.reset();
                }
            }
            Action::OpenUrl(url) => crate::open_url(url),
            Action::OpenFile { path, line } => self.open_in_editor(path, line, cx),

            Action::Find => self.open_find(cx),
            Action::FindNext | Action::FindPrevious => {
                if let Some(find) = &mut self.find {
                    find.step(matches!(action, Action::FindNext));
                } else {
                    self.open_find(cx);
                }
            }
            Action::ToggleFindCase | Action::ToggleFindWord => {
                if let Some(find) = &mut self.find {
                    if matches!(action, Action::ToggleFindCase) {
                        find.case_sensitive = !find.case_sensitive;
                    } else {
                        find.whole_word = !find.whole_word;
                    }
                    find.search();
                }
            }
            Action::CloseFind => self.close_find(cx),

            Action::OpenContextMenu(menu) => {
                self.palette = None;
                self.context_menu = Some(menu);
            }
            Action::CloseContextMenu => self.context_menu = None,
            Action::ResizeSidebar(width) => {
                self.sidebar_width = width;
                self.resizing_sidebar = false;
                self.save_window_state(cx);
            }
            Action::CommandPalette => self.toggle_palette(cx),
            Action::Settings => self.toggle_settings(cx),
            Action::ToggleSidebar => {
                self.sidebar_slide = Some((std::time::Instant::now(), self.sidebar_openness()));
                self.sidebar_visible = !self.sidebar_visible;
                self.resizing_sidebar = false;
            }
            Action::ToggleActivity => self.activity_view = !self.activity_view,
            Action::ToggleDebugView => {
                self.debug_view = !self.debug_view;
                self.save_window_state(cx);
            }
            Action::ToggleAnnounceOutput => {
                self.announce_output = !self.announce_output;
                self.announcer.reset();
                self.announce_task = None;
                // After the palette closes, so VoiceOver doesn't cut it
                // short to read where focus went.
                let text = if self.announce_output { "Announcing output" } else { "Not announcing output" };
                cx.spawn(async move |_, cx| {
                    cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
                    let _ = cx.update(|_| crate::announce::announce(text));
                })
                .detach();
            }
            Action::IncreaseFontSize => self.change_font_size(Some(1.0), cx),
            Action::DecreaseFontSize => self.change_font_size(Some(-1.0), cx),
            Action::ResetFontSize => self.change_font_size(None, cx),
            Action::Restart => cx.restart(),
            Action::CopyVersionInfo => about::copy_version_info(cx),
        }
        cx.notify();
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else { return };
        if let Some(find) = &mut self.find {
            if let Some(text) = item.text()
                && find.paste(&text) == find::Outcome::Changed
            {
                find.search();
            }
            return;
        }
        let Some(term) = self.active_terminal() else { return };
        if let Some(text) = item.text() {
            term.paste(&text);
        } else if item.entries().iter().any(|e| matches!(e, ClipboardEntry::Image(_))) {
            // Like other terminals, signal an image paste with an empty
            // bracketed paste so programs such as opencode read the image
            // from the clipboard themselves.
            term.paste_empty();
        }
    }
}
