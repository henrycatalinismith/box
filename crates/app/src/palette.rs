//! Command palette state, keyboard handling and rendering.

use gpui::{AnyElement, Div, KeyDownEvent, MouseButton, Role, SharedString, Stateful, div, prelude::*, px, rgb};

use kdl::KdlValue;

use crate::commands::{self, Command, CommandId};
use crate::config::{self, Config, MAX_FONT_SIZE, MIN_FONT_SIZE, Mode};
use crate::theme::THEMES;


#[derive(Default, Clone)]
pub struct Palette {
    pub query: String,
    pub selected: usize,
    /// Whether the arrow keys have moved the selection since the query
    /// last changed, which moves screen readers from the input to it.
    pub browsing: bool,
    /// When set, the palette is a prompt for a new name instead of a
    /// command search.
    pub rename: Option<RenameTarget>,
    /// Whether the sidebar was showing when the palette opened, which
    /// decides whether its toggle reads Hide or Show.
    pub sidebar_visible: bool,
    /// Whether the focused pane was zoomed when the palette opened, which
    /// decides whether its toggle reads Zoom or Restore.
    pub pane_zoomed: bool,
    /// Whether the debug view was showing when the palette opened, which
    /// decides whether its toggle reads Enable or Disable.
    pub debug_view: bool,
    /// Whether the active session was remote when the palette opened,
    /// which decides whether Save Remote Host is offered.
    pub remote: bool,
    /// Which font size commands would change the active tab's size when
    /// the palette opened.
    pub font: commands::FontSizeChanges,
    pub scroll: gpui::ScrollHandle,
    /// When set, the palette asks whether to close a session whose tabs
    /// still need attention.
    pub close_confirm: Option<CloseConfirm>,
    /// Whether the whole query is selected, so typing replaces it.
    pub all_selected: bool,
    /// When set, the palette picks the project for a new session.
    pub projects: Option<Vec<zellij::Project>>,
    /// When set, the palette picks the host for a new remote session.
    pub hosts: Option<Vec<zellij::SavedHost>>,
    /// When set, the palette picks a session on a remote host to attach
    /// to, or a new one.
    pub remote_sessions: Option<RemoteSessions>,
    /// When set, the palette is the settings menu or one of its pickers.
    pub menu: Option<Menu>,
    /// Installed monospace fonts, for the font picker.
    pub fonts: Vec<SharedString>,
    /// The saved value when a picker opened, which gets a checkmark.
    pub current: Option<Choice>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Setting {
    Theme(Mode),
    Font,
    FontSize,
    Notifications,
}

const SETTINGS: [Setting; 5] = [
    Setting::Theme(Mode::Light),
    Setting::Theme(Mode::Dark),
    Setting::Font,
    Setting::FontSize,
    Setting::Notifications,
];

impl Setting {
    pub fn label(self) -> &'static str {
        match self {
            Setting::Theme(Mode::Light) => "Light Theme",
            Setting::Theme(Mode::Dark) => "Dark Theme",
            Setting::Font => "Font",
            Setting::FontSize => "Font Size",
            Setting::Notifications => "Notifications",
        }
    }

    fn value(self) -> String {
        let config = config::get();
        match self {
            Setting::Theme(mode) => config.theme_for(mode).name.into(),
            Setting::Font => config.font_family.to_string(),
            Setting::FontSize => format!("{}", config.font_size),
            Setting::Notifications => Choice::current(self).label(),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Setting::Theme(_) => "\u{f03d8}",
            Setting::Font => "\u{f0284}",
            Setting::FontSize => "\u{f027f}",
            Setting::Notifications => "\u{f009a}",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Menu {
    Settings,
    Picker(Setting),
}

impl Menu {
    pub fn title(self) -> &'static str {
        match self {
            Menu::Settings => "Settings",
            Menu::Picker(s) => s.label(),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Menu::Settings => "\u{f013}",
            Menu::Picker(s) => s.icon(),
        }
    }
}

/// A value a settings picker can choose.
#[derive(Clone, PartialEq, Debug)]
pub enum Choice {
    Theme(Mode, &'static str),
    Font(SharedString),
    Size(f32),
    Toggle(Setting, bool),
}

impl Choice {
    fn label(&self) -> String {
        match self {
            Choice::Theme(_, name) => (*name).into(),
            Choice::Font(name) => name.to_string(),
            Choice::Size(size) => format!("{size}"),
            Choice::Toggle(_, on) => (if *on { "On" } else { "Off" }).into(),
        }
    }

    fn current(setting: Setting) -> Choice {
        let config = config::get();
        match setting {
            Setting::Theme(mode) => Choice::Theme(mode, config.theme_for(mode).name),
            Setting::Font => Choice::Font(config.font_family),
            Setting::FontSize => Choice::Size(config.font_size),
            Setting::Notifications => Choice::Toggle(setting, config.notifications),
        }
    }

    /// Applies the choice to `config`, for previewing it.
    pub fn apply(&self, config: &mut Config) {
        match self {
            // Shown even when it's the other mode's theme, so it can be
            // seen before it's picked.
            Choice::Theme(_, name) => config.theme = crate::theme::by_name(name).unwrap_or(config.theme),
            Choice::Font(name) => config.font_family = name.clone(),
            Choice::Size(size) => config.font_size = size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
            Choice::Toggle(..) => {}
        }
    }

    /// Saves the choice to the config file.
    pub fn save(&self) -> Result<(), String> {
        match self {
            Choice::Theme(mode, name) => config::set(mode.key(), KdlValue::String((*name).into())),
            Choice::Font(name) => config::set("font-family", KdlValue::String(name.to_string())),
            Choice::Toggle(_, on) => config::set("notifications", KdlValue::Bool(*on)),
            Choice::Size(size) => {
                let value = if size.fract() == 0.0 { KdlValue::Integer(*size as i128) } else { KdlValue::Float(*size as f64) };
                config::set("font-size", value)
            }
        }
    }
}

/// Installed font families whose letters are all the same width.
pub fn monospace_fonts(window: &gpui::Window) -> Vec<SharedString> {
    let text = window.text_system();
    let mut names = text.all_font_names();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
        .into_iter()
        .filter(|name| !name.starts_with('.') && !name.contains("Emoji") && name != "Symbols Nerd Font Mono")
        .filter(|name| {
            let id = text.resolve_font(&gpui::font(name.clone()));
            let width = |c| text.advance(id, px(16.0), c).ok().map(|s| s.width);
            let i = width('i');
            i.is_some_and(|w| w > px(0.0)) && ['m', 'W', '0', '.'].iter().all(|&c| width(c) == i)
        })
        .map(SharedString::from)
        .collect()
}

#[derive(Clone)]
pub struct CloseConfirm {
    pub session: String,
    pub target: CloseTarget,
    pub tabs: Vec<(u64, String, Reason)>,
}

/// What a close confirmation closes.
#[derive(Clone, Debug)]
pub enum CloseTarget {
    Session(String),
    Tab { session: String, tab_id: u64, name: String },
    Pane { session: String, tab_id: u64, pane_id: String },
}

impl CloseTarget {
    fn label(&self) -> &'static str {
        match self {
            CloseTarget::Session(name) if zellij::is_remote(name) => "Delete Session",
            CloseTarget::Session(_) => "Close Session",
            CloseTarget::Tab { .. } => "Close Tab",
            CloseTarget::Pane { .. } => "Close Pane",
        }
    }

    fn question(&self) -> String {
        match self {
            CloseTarget::Session(name) if zellij::is_remote(name) => format!("Did you mean to delete {name}?"),
            CloseTarget::Session(name) | CloseTarget::Tab { name, .. } => format!("Did you mean to close {name}?"),
            CloseTarget::Pane { .. } => "Did you mean to close this command pane?".into(),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Reason {
    Unseen,
    Working,
    Suspended,
    Command,
}

pub enum Item<'a> {
    Command(&'static Command),
    Tab(u64, &'a str, Reason),
    CloseSession,
    BlankSession,
    Project(&'a zellij::Project),
    NewHost,
    SavedHost(&'a zellij::SavedHost),
    NewRemoteSession,
    /// A running session on the host, and whether Box already shows it.
    RemoteSession(&'a str, bool),
    Setting(Setting),
    Choice(Choice),
}

/// The sessions on a host, as offered by the remote session picker.
#[derive(Clone)]
pub struct RemoteSessions {
    pub host: String,
    pub sessions: RemoteListing,
}

#[derive(Clone)]
pub enum RemoteListing {
    Loading,
    /// Each running session, and whether Box already shows it.
    Loaded(Vec<(String, bool)>),
    Failed(String),
}

#[derive(Clone, Debug)]
pub enum RenameTarget {
    Session(String),
    Tab { session: String, tab_id: u64 },
    Pane { session: String, pane_id: String },
    /// Not a rename: the address of a host to start a session on.
    RemoteHost,
    /// Not a rename: the name to save the host at `address` under.
    SaveHost { address: String },
}

pub enum Outcome {
    /// The key was used by the palette.
    Handled,
    Close,
    Run(CommandId),
    Rename(RenameTarget, String),
    JumpToTab(String, u64),
    ConfirmClose(CloseTarget),
    NewSession(Option<zellij::Project>),
    /// Start a remote session on a saved host's address, or ask for one.
    NewRemoteSession(Option<String>),
    /// Start a new session on `host`, not named any of `taken`, the
    /// sessions already running there.
    CreateRemoteSession { host: String, taken: Vec<String> },
    /// Attach to the running session `name` on `host`.
    AttachRemoteSession { host: String, name: String },
    /// Delete the saved host with this name.
    DeleteHost(String),
    OpenPicker(Setting),
    /// Leave a picker for the settings menu.
    Back(Setting),
    Choose(Choice),
}

impl Palette {
    /// A rename prompt, starting with the current name.
    pub fn rename(target: RenameTarget, current: String) -> Self {
        let all_selected = !current.is_empty();
        Self { query: current, rename: Some(target), sidebar_visible: true, all_selected, ..Default::default() }
    }

    /// Asks before closing `target` in `session`, listing the tabs that
    /// need attention. Starts on the close row so Enter confirms.
    pub fn close_confirm(session: String, target: CloseTarget, tabs: Vec<(u64, String, Reason)>) -> Self {
        let selected = tabs.len();
        Self { selected, close_confirm: Some(CloseConfirm { session, target, tabs }), ..Default::default() }
    }

    /// Picks the project for a new session, starting on Blank Session.
    pub fn session_picker(projects: Vec<zellij::Project>) -> Self {
        Self { projects: Some(projects), ..Default::default() }
    }

    /// Picks the host for a new remote session, starting on New Host.
    pub fn host_picker(hosts: Vec<zellij::SavedHost>) -> Self {
        Self { hosts: Some(hosts), ..Default::default() }
    }

    /// Picks a session on `host` to attach to, starting on New Session.
    /// Its sessions are `Loading` until `set_remote_sessions`.
    pub fn remote_session_picker(host: String) -> Self {
        Self { remote_sessions: Some(RemoteSessions { host, sessions: RemoteListing::Loading }), ..Default::default() }
    }

    /// Fill in the remote session picker for `host`, if it's still open.
    pub fn set_remote_sessions(&mut self, host: &str, sessions: RemoteListing) {
        if let Some(r) = self.remote_sessions.as_mut().filter(|r| r.host == host) {
            r.sessions = sessions;
            self.selected = self.selected.min(self.results().len().saturating_sub(1));
        }
    }

    /// The settings menu, starting on `selected`.
    pub fn settings(selected: Option<Setting>) -> Self {
        let selected = selected.and_then(|s| SETTINGS.iter().position(|&x| x == s)).unwrap_or(0);
        Self { menu: Some(Menu::Settings), selected, ..Default::default() }
    }

    /// A picker for `setting`, starting on its current value. The font
    /// picker starts empty if `fonts` is; see `set_fonts`.
    pub fn picker(setting: Setting, fonts: Vec<SharedString>) -> Self {
        let mut palette = Self { menu: Some(Menu::Picker(setting)), current: Some(Choice::current(setting)), ..Default::default() };
        palette.set_fonts(fonts);
        palette
    }

    pub fn set_fonts(&mut self, fonts: Vec<SharedString>) {
        self.fonts = fonts;
        let current = self.current.clone();
        self.selected = self.choices().iter().position(|c| Some(c) == current.as_ref()).unwrap_or(0);
        self.scroll.scroll_to_item(self.selected);
    }

    fn choices(&self) -> Vec<Choice> {
        let q = self.query.to_lowercase();
        let all: Vec<Choice> = match self.menu {
            Some(Menu::Picker(Setting::Theme(mode))) => THEMES.iter().map(|t| Choice::Theme(mode, t.name)).collect(),
            Some(Menu::Picker(Setting::Font)) => self.fonts.iter().cloned().map(Choice::Font).collect(),
            Some(Menu::Picker(Setting::FontSize)) => {
                let mut sizes: Vec<f32> = (MIN_FONT_SIZE as u32..=MAX_FONT_SIZE as u32).map(|s| s as f32).collect();
                if let Some(Choice::Size(s)) = self.current
                    && s.fract() != 0.0
                {
                    sizes.push(s);
                    sizes.sort_by(f32::total_cmp);
                }
                sizes.into_iter().map(Choice::Size).collect()
            }
            Some(Menu::Picker(s @ (Setting::Notifications))) => {
                vec![Choice::Toggle(s, true), Choice::Toggle(s, false)]
            }
            _ => vec![],
        };
        all.into_iter().filter(|c| c.label().to_lowercase().contains(&q)).collect()
    }

    /// The picker choice under the selection.
    pub fn highlighted_choice(&self) -> Option<Choice> {
        match self.menu {
            Some(Menu::Picker(_)) => self.choices().into_iter().nth(self.selected),
            _ => None,
        }
    }

    /// The icon and name in the palette's title bar.
    pub fn header(&self) -> (&'static str, &'static str) {
        if let Some(menu) = self.menu {
            return (menu.icon(), menu.title());
        }
        match (&self.rename, &self.close_confirm) {
            (Some(RenameTarget::Session(_)), _) => ("\u{f03eb}", "Rename Session"),
            (Some(RenameTarget::Tab { .. }), _) => ("\u{f03eb}", "Rename Tab"),
            (Some(RenameTarget::Pane { .. }), _) => ("\u{f03eb}", "Rename Pane"),
            (Some(RenameTarget::RemoteHost), _) => (crate::REMOTE_ICON, "New Remote Session"),
            (Some(RenameTarget::SaveHost { .. }), _) => (crate::REMOTE_ICON, "Save Remote Host"),
            (_, Some(c)) => ("\u{f0026}", c.target.label()),
            _ if self.projects.is_some() => ("\u{f0415}", "New Session"),
            _ if self.hosts.is_some() || self.remote_sessions.is_some() => (crate::REMOTE_ICON, "New Remote Session"),
            _ => ("\u{f0633}", "Command Palette"),
        }
    }

    pub fn results(&self) -> Vec<Item<'_>> {
        if self.rename.is_some() {
            return vec![];
        }
        match self.menu {
            Some(Menu::Settings) => {
                let q = self.query.to_lowercase();
                return SETTINGS.into_iter().filter(|s| s.label().to_lowercase().contains(&q)).map(Item::Setting).collect();
            }
            Some(Menu::Picker(_)) => return self.choices().into_iter().map(Item::Choice).collect(),
            None => {}
        }
        if let Some(projects) = &self.projects {
            let q = self.query.to_lowercase();
            let blank = "blank session".contains(&q).then_some(Item::BlankSession);
            return blank
                .into_iter()
                .chain(projects.iter().filter(|t| t.name.to_lowercase().contains(&q)).map(Item::Project))
                .collect();
        }
        if let Some(hosts) = &self.hosts {
            let q = self.query.to_lowercase();
            let new = "new host".contains(&q).then_some(Item::NewHost);
            return new
                .into_iter()
                .chain(
                    hosts
                        .iter()
                        .filter(|h| h.name.to_lowercase().contains(&q) || h.address.to_lowercase().contains(&q))
                        .map(Item::SavedHost),
                )
                .collect();
        }
        if let Some(remote) = &self.remote_sessions {
            let q = self.query.to_lowercase();
            let new = "new session".contains(&q).then_some(Item::NewRemoteSession);
            let sessions: &[(String, bool)] = match &remote.sessions {
                RemoteListing::Loaded(s) => s,
                _ => &[],
            };
            return new
                .into_iter()
                .chain(
                    sessions
                        .iter()
                        .filter(|(name, _)| name.to_lowercase().contains(&q))
                        .map(|(name, shown)| Item::RemoteSession(name, *shown)),
                )
                .collect();
        }
        if let Some(confirm) = &self.close_confirm {
            let q = self.query.to_lowercase();
            let mut items: Vec<_> = confirm
                .tabs
                .iter()
                .filter(|(_, name, _)| name.to_lowercase().contains(&q))
                .map(|(id, name, reason)| Item::Tab(*id, name.as_str(), *reason))
                .collect();
            items.push(Item::CloseSession);
            return items;
        }
        commands::filter(&self.query, self.sidebar_visible, self.pane_zoomed, self.debug_view, self.remote, self.font).into_iter().map(Item::Command).collect()
    }

    /// What picking the result at `index` does.
    pub fn pick(&self, index: usize) -> Outcome {
        let session = self.close_confirm.as_ref().map(|c| c.session.clone()).unwrap_or_default();
        let target = self.close_confirm.as_ref().map(|c| c.target.clone());
        match self.results().get(index) {
            Some(Item::Command(c)) => Outcome::Run(c.id),
            Some(Item::Tab(id, _, _)) => Outcome::JumpToTab(session, *id),
            Some(Item::CloseSession) => target.map_or(Outcome::Handled, Outcome::ConfirmClose),
            Some(Item::BlankSession) => Outcome::NewSession(None),
            Some(Item::Project(project)) => Outcome::NewSession(Some((*project).clone())),
            Some(Item::NewHost) => Outcome::NewRemoteSession(None),
            Some(Item::SavedHost(host)) => Outcome::NewRemoteSession(Some(host.address.clone())),
            Some(Item::NewRemoteSession) => {
                let remote = self.remote_sessions.as_ref();
                let taken = match remote.map(|r| &r.sessions) {
                    Some(RemoteListing::Loaded(s)) => s.iter().map(|(n, _)| n.clone()).collect(),
                    _ => vec![],
                };
                Outcome::CreateRemoteSession { host: remote.map(|r| r.host.clone()).unwrap_or_default(), taken }
            }
            Some(Item::RemoteSession(name, _)) => Outcome::AttachRemoteSession {
                host: self.remote_sessions.as_ref().map(|r| r.host.clone()).unwrap_or_default(),
                name: name.to_string(),
            },
            Some(Item::Setting(s)) => Outcome::OpenPicker(*s),
            Some(Item::Choice(c)) => Outcome::Choose(c.clone()),
            None => Outcome::Handled,
        }
    }

    /// What deleting the result at `index` does: only saved hosts can be.
    pub fn delete(&self, index: usize) -> Outcome {
        match self.results().get(index) {
            Some(Item::SavedHost(host)) => Outcome::DeleteHost(host.name.clone()),
            _ => Outcome::Handled,
        }
    }

    /// Drop a deleted host from the host picker.
    pub fn remove_host(&mut self, name: &str) {
        if let Some(hosts) = &mut self.hosts {
            hosts.retain(|h| h.name != name);
        }
        self.selected = self.selected.min(self.results().len().saturating_sub(1));
    }

    pub fn on_key_down(&mut self, event: &KeyDownEvent) -> Outcome {
        let ks = &event.keystroke;
        let m = &ks.modifiers;
        let all_selected = std::mem::take(&mut self.all_selected);
        let results = self.results();
        match ks.key.as_str() {
            "a" if m.platform && !m.control && !m.alt && !m.shift => self.all_selected = !self.query.is_empty(),
            "backspace" if all_selected => self.set_query(String::new()),
            "escape" => {
                return match self.menu {
                    Some(Menu::Picker(s)) => Outcome::Back(s),
                    _ => Outcome::Close,
                };
            }
            "enter" if self.rename.is_some() => {
                let name = self.query.trim();
                return match (&self.rename, name.is_empty()) {
                    (Some(target), false) => Outcome::Rename(target.clone(), name.to_string()),
                    _ => Outcome::Handled,
                };
            }
            "enter" => return self.pick(self.selected),
            "delete" if self.hosts.is_some() => return self.delete(self.selected),
            "up" if !results.is_empty() => {
                self.selected = (self.selected + results.len() - 1) % results.len();
                self.browsing = true;
                self.scroll.scroll_to_item(self.selected);
            }
            "down" if !results.is_empty() => {
                self.selected = (self.selected + 1) % results.len();
                self.browsing = true;
                self.scroll.scroll_to_item(self.selected);
            }
            "backspace" if m.platform => self.set_query(String::new()),
            "backspace" if m.alt => {
                // Like macOS text fields: skip trailing punctuation and
                // spaces, then delete the word before them.
                let q = self.query.trim_end_matches(|c: char| !c.is_alphanumeric());
                let q = q.trim_end_matches(char::is_alphanumeric).to_string();
                self.set_query(q);
            }
            "backspace" => {
                let mut q = self.query.clone();
                q.pop();
                self.set_query(q);
            }
            _ if m.platform || m.control => {
                match commands::for_keystroke(ks) {
                    Some(CommandId::CommandPalette) => return Outcome::Close,
                    Some(CommandId::Settings) if self.menu.is_some() => return Outcome::Close,
                    _ => {}
                }
            }
            _ => {
                if let Some(text) = &ks.key_char
                    && !text.chars().any(char::is_control)
                {
                    let q = if all_selected { text.clone() } else { format!("{}{text}", self.query) };
                    self.set_query(q);
                }
            }
        }
        Outcome::Handled
    }

    fn set_query(&mut self, query: String) {
        self.query = query;
        self.browsing = false;
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        if self.close_confirm.is_some() && self.query.is_empty() {
            self.selected = self.results().len() - 1;
        }
    }
}

/// The palette panel. `on_hover`, `on_click` and `on_delete` receive a
/// result index. It's drawn like a floating pane, under `title`, cut off
/// at `max_height` if given. The full height of its content is written to
/// `content_height` as it's laid out.
pub fn render(
    palette: &Palette,
    title: AnyElement,
    max_height: Option<f32>,
    content_height: std::rc::Rc<std::cell::Cell<f32>>,
    on_hover: impl Fn(usize, &mut gpui::Window, &mut gpui::App) + 'static,
    on_click: impl Fn(usize, &mut gpui::Window, &mut gpui::App) + 'static,
    on_delete: impl Fn(usize, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let on_hover = std::rc::Rc::new(on_hover);
    let on_click = std::rc::Rc::new(on_click);
    let on_delete = std::rc::Rc::new(on_delete);
    let results = palette.results();

    let input = div()
        .id("palette-input")
        .map(|d| match palette.rename {
            Some(_) => d.role(Role::TextInput).aria_label(palette.header().1),
            None => d
                .role(Role::EditableComboBox)
                .aria_label(palette.header().1)
                .aria_expanded(true)
                .aria_description(match results.len() {
                    1 => "1 result".to_string(),
                    n => format!("{n} results"),
                }),
        })
        .aria_placeholder(input_label(palette))
        .aria_value(palette.query.clone())
        // Screen readers are on the input until the arrow keys move them
        // to the selected result.
        .when(palette.rename.is_some() || results.is_empty() || !palette.browsing, |d| d.aria_active_descendant())
        .flex()
        .items_center()
        .px_4()
        .py_3()
        .text_sm()
        .when(palette.rename.is_none(), |d| d.border_b_1().border_color(rgb(crate::config::theme().panel_border)))
        .when(palette.query.is_empty(), |d| {
            let placeholder = input_label(palette);
            d.child(caret()).child(div().text_color(rgb(crate::config::theme().muted_text)).child(placeholder))
        })
        .when(!palette.query.is_empty(), |d| {
            let text = div().text_color(rgb(crate::config::theme().tab_text_bright)).child(palette.query.clone());
            if palette.all_selected {
                d.child(text.bg(rgb(crate::config::theme().panel_selected_bg)))
            } else {
                d.child(text).child(caret())
            }
        });

    let mut list = div()
        .id("palette-results")
        .role(Role::ListBox)
        .aria_label(palette.header().1)
        .max_h(px(320.0))
        .overflow_y_scroll()
        .track_scroll(&palette.scroll)
        .p_1p5()
        .flex()
        .flex_col()
        .gap_0p5();
    if results.is_empty() {
        let empty = match palette.menu {
            Some(Menu::Settings) => "No matching settings",
            Some(Menu::Picker(Setting::Font)) if palette.fonts.is_empty() => "Loading fonts…",
            Some(Menu::Picker(Setting::Font)) => "No matching monospace fonts",
            Some(Menu::Picker(_)) => "No matches",
            None if palette.projects.is_some() => "No matching sessions",
            None if palette.hosts.is_some() => "No matching hosts",
            None if palette.remote_sessions.is_some() => "No matching sessions",
            None => "No matching commands",
        };
        list = list.child(div().px_3().py_2().text_sm().text_color(rgb(crate::config::theme().muted_text)).child(gpui::text!(id = "palette-empty", empty)));
    }
    for (i, item) in results.iter().enumerate() {
        let selected = i == palette.selected;
        let theme = crate::config::theme();
        let muted = rgb(if selected { theme.panel_selected_muted } else { theme.muted_text });
        let accent = rgb(if selected { theme.panel_selected_match } else { theme.panel_match });
        let (hover, click) = (on_hover.clone(), on_click.clone());
        let row = div()
            .id(SharedString::from(format!("palette-{i}")))
            .role(Role::ListBoxOption)
            .aria_label(item_label(palette, item))
            .when_some(item_description(palette, item), |d, s| d.aria_description(s))
            .aria_selected(selected)
            .aria_position_in_set(i + 1)
            .aria_size_of_set(results.len())
            .when(selected && palette.browsing, |d| d.aria_active_descendant())
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_3()
            .py_1p5()
            .rounded_lg()
            .text_sm()
            .text_color(rgb(theme.tab_text_bright))
            .when(selected, |d| d.bg(rgb(theme.panel_selected_bg)));
        let row = match item {
            Item::Command(command) => {
                let name = command.name_when(palette.sidebar_visible, palette.pane_zoomed, palette.debug_view);
                row.child(highlighted(name, commands::match_ranges(&palette.query, name), accent)).children(
                    command.shortcut.map(|s| div().text_xs().text_color(muted).child(s.label())),
                )
            }
            Item::Tab(_, name, reason) => row
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(
                    highlighted(name, substring_range(&palette.query, name).into_iter().collect(), accent),
                ))
                .child(div().flex_none().text_xs().text_color(muted).child(match reason {
                    Reason::Unseen => "Unseen output",
                    Reason::Working => "Working",
                    Reason::Suspended => "Suspended",
                    Reason::Command => "Command",
                })),
            Item::CloseSession => row
                .text_color(rgb(theme.error))
                .child(palette.close_confirm.as_ref().map_or("Close Session", |c| c.target.label())),
            Item::BlankSession => {
                row.child(highlighted("Blank Session", substring_range(&palette.query, "Blank Session").into_iter().collect(), accent))
            }
            Item::Project(project) => {
                row.child(highlighted(&project.name, substring_range(&palette.query, &project.name).into_iter().collect(), accent))
            }
            Item::NewHost => row.child(highlighted("New Host", substring_range(&palette.query, "New Host").into_iter().collect(), accent)),
            Item::NewRemoteSession => {
                row.child(highlighted("New Session", substring_range(&palette.query, "New Session").into_iter().collect(), accent))
            }
            Item::RemoteSession(name, shown) => row
                .child(highlighted(name, substring_range(&palette.query, name).into_iter().collect(), accent))
                .when(*shown, |d| d.child(div().text_xs().text_color(muted).child("Open"))),
            Item::SavedHost(host) => {
                let group = SharedString::from(format!("palette-host-{i}"));
                let delete = on_delete.clone();
                row.group(group.clone())
                    .child(highlighted(&host.name, substring_range(&palette.query, &host.name).into_iter().collect(), accent))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().text_xs().text_color(muted).child(host.address.clone()))
                            .child(
                                div().invisible().group_hover(group, |s| s.visible()).child(
                                    crate::nerd_icon_button(format!("palette-delete-{i}"), crate::CLOSE_ICON, "Delete Host", None)
                                        .aria_label(format!("Delete {}", host.name))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(move |_, window, cx| {
                                            cx.stop_propagation();
                                            delete(i, window, cx);
                                        }),
                                ),
                            ),
                    )
            }
            Item::Setting(setting) => row
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(highlighted(setting.label(), substring_range(&palette.query, setting.label()).into_iter().collect(), accent))
                        .when(*setting == Setting::Theme(config::mode()), |d| d.child(div().text_color(muted).child("(active)"))),
                )
                .child(div().text_xs().text_color(muted).child(format!("{}  ›", setting.value()))),
            Item::Choice(choice) => {
                let label = choice.label();
                let ranges = substring_range(&palette.query, &label).into_iter().collect();
                row.when_some(if let Choice::Font(f) = choice { Some(f.clone()) } else { None }, |d, f| d.font_family(f))
                    .child(highlighted(&label, ranges, accent))
                    .when(palette.current.as_ref() == Some(choice), |d| d.child(div().text_xs().text_color(muted).child("✓")))
            }
        };
        let separate = matches!(item, Item::CloseSession) && i > 0;
        let row = row
            .on_hover(move |hovered, window, cx| {
                if *hovered {
                    hover(i, window, cx);
                }
            })
            .on_click(move |_, window, cx| click(i, window, cx));
        // One child per result, so scroll_to_item indices stay aligned.
        list = list.child(
            div().when(separate, |d| d.mt_1().pt_1p5().border_t_1().border_color(rgb(theme.panel_border))).child(row),
        );
    }
    let note = match palette.remote_sessions.as_ref().map(|r| &r.sessions) {
        Some(RemoteListing::Loading) => Some("Looking for sessions…".to_string()),
        Some(RemoteListing::Failed(e)) => Some(format!("Couldn't list sessions: {e}")),
        _ => None,
    };
    if let Some(note) = note {
        list = list.child(div().px_3().py_2().text_xs().text_color(rgb(crate::config::theme().muted_text)).child(gpui::text!(id = "palette-note", note)));
    }

    let theme = crate::config::theme();
    let measure = gpui::canvas(
        move |bounds, _, _| content_height.set(f32::from(bounds.size.height)),
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0();
    let content = div()
        .flex_none()
        .flex()
        .flex_col()
        .relative()
        .child(measure)
        .child(title)
        .child(input)
        .when(palette.rename.is_none(), |d| d.child(list));
    div()
        .id("palette")
        .role(Role::Group)
        .aria_label(palette.header().1)
        .w(px(500.0))
        .flex()
        .flex_col()
        .bg(rgb(theme.pane_bg))
        .border_1()
        .border_color(rgb(theme.focused_pane_border))
        .rounded(px(crate::PANE_CHROME_RADIUS))
        .shadow_lg()
        .overflow_hidden()
        .when_some(max_height, |d, h| d.max_h(px(h)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(content)
}

/// What the palette's input is for, shown in it while it's empty and
/// used as its accessible name.
fn input_label(palette: &Palette) -> String {
    match (&palette.rename, &palette.close_confirm) {
        (Some(RenameTarget::RemoteHost), _) => "ssh://user@host".to_string(),
        (Some(RenameTarget::SaveHost { .. }), _) => "Host name".to_string(),
        (Some(_), _) => "New name".to_string(),
        (_, Some(c)) => c.target.question(),
        _ if palette.projects.is_some() => "New session".to_string(),
        _ if palette.hosts.is_some() => "Search hosts".to_string(),
        _ if palette.remote_sessions.is_some() => {
            format!("Sessions on {}", palette.remote_sessions.as_ref().map_or("", |r| r.host.as_str()))
        }
        _ if palette.menu == Some(Menu::Settings) => "Search settings".to_string(),
        _ if matches!(palette.menu, Some(Menu::Picker(Setting::Theme(_)))) => "Search themes".to_string(),
        _ if palette.menu == Some(Menu::Picker(Setting::Font)) => "Search fonts".to_string(),
        _ if palette.menu == Some(Menu::Picker(Setting::FontSize)) => "Font size".to_string(),
        _ => "Search commands".to_string(),
    }
}

/// A result's name, as a screen reader should announce it.
fn item_label(palette: &Palette, item: &Item) -> String {
    match item {
        Item::Command(command) => command.name_when(palette.sidebar_visible, palette.pane_zoomed, palette.debug_view).to_string(),
        Item::Tab(_, name, _) => name.to_string(),
        Item::CloseSession => palette.close_confirm.as_ref().map_or("Close Session", |c| c.target.label()).to_string(),
        Item::BlankSession => "Blank Session".to_string(),
        Item::Project(project) => project.name.clone(),
        Item::NewHost => "New Host".to_string(),
        Item::NewRemoteSession => "New Session".to_string(),
        Item::RemoteSession(name, _) => name.to_string(),
        Item::SavedHost(host) => host.name.clone(),
        Item::Setting(setting) => setting.label().to_string(),
        Item::Choice(choice) => choice.label(),
    }
}

/// The secondary text shown beside a result, for screen readers.
fn item_description(palette: &Palette, item: &Item) -> Option<String> {
    match item {
        Item::Command(command) => command.shortcut.map(|s| s.label()),
        Item::Tab(_, _, reason) => Some(
            match reason {
                Reason::Unseen => "Unseen output",
                Reason::Working => "Working",
                Reason::Suspended => "Suspended",
                Reason::Command => "Command",
            }
            .to_string(),
        ),
        Item::RemoteSession(_, true) => Some("Open".to_string()),
        Item::SavedHost(host) => Some(host.address.clone()),
        Item::Setting(setting) if *setting == Setting::Theme(config::mode()) => Some(format!("{}, active", setting.value())),
        Item::Setting(setting) => Some(setting.value()),
        Item::Choice(choice) if palette.current.as_ref() == Some(choice) => Some("current".to_string()),
        _ => None,
    }
}

/// `text` with the byte `ranges` drawn in `color`.
fn highlighted(text: &str, ranges: Vec<std::ops::Range<usize>>, color: gpui::Rgba) -> gpui::StyledText {
    let style = gpui::HighlightStyle { color: Some(color.into()), ..Default::default() };
    gpui::StyledText::new(text.to_string()).with_highlights(ranges.into_iter().map(|r| (r, style)))
}

/// Where `query` first appears in `name`, ignoring case.
fn substring_range(query: &str, name: &str) -> Option<std::ops::Range<usize>> {
    if query.is_empty() {
        return None;
    }
    let lower = name.to_lowercase();
    // Lowercasing can change byte lengths, which would misalign offsets.
    if lower.len() != name.len() {
        return None;
    }
    let start = lower.find(&query.to_lowercase())?;
    Some(start..start + query.len()).filter(|r| name.is_char_boundary(r.end))
}

fn caret() -> Div {
    div().w(px(2.0)).h(px(16.0)).bg(rgb(crate::config::theme().accent))
}
