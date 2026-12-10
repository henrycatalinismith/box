//! Command palette state, keyboard handling and rendering.

use gpui::{Div, KeyDownEvent, MouseButton, SharedString, div, prelude::*, px, rgb};

use crate::commands::{self, Command, CommandId};


#[derive(Default)]
pub struct Palette {
    pub query: String,
    pub selected: usize,
    /// When set, the palette is a prompt for a new name instead of a
    /// command search.
    pub rename: Option<RenameTarget>,
    /// Whether the sidebar was showing when the palette opened, which
    /// decides whether its toggle reads Hide or Show.
    pub sidebar_visible: bool,
    pub scroll: gpui::ScrollHandle,
    /// When set, the palette asks whether to close a session whose tabs
    /// still need attention.
    pub close_confirm: Option<CloseConfirm>,
    /// Whether the whole query is selected, so typing replaces it.
    pub all_selected: bool,
    /// When set, the palette picks the session template for a new session.
    pub templates: Option<Vec<zellij::SessionTemplate>>,
}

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
            CloseTarget::Session(_) => "Close Session",
            CloseTarget::Tab { .. } => "Close Tab",
            CloseTarget::Pane { .. } => "Close Pane",
        }
    }

    fn question(&self) -> String {
        match self {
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
    Template(&'a zellij::SessionTemplate),
}

#[derive(Clone, Debug)]
pub enum RenameTarget {
    Session(String),
    Tab { session: String, tab_id: u64 },
    Pane { session: String, pane_id: String },
}

pub enum Outcome {
    /// The key was used by the palette.
    Handled,
    Close,
    Run(CommandId),
    Rename(RenameTarget, String),
    JumpToTab(String, u64),
    ConfirmClose(CloseTarget),
    NewSession(Option<zellij::SessionTemplate>),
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

    /// Picks the template for a new session, starting on Blank Session.
    pub fn session_picker(templates: Vec<zellij::SessionTemplate>) -> Self {
        Self { templates: Some(templates), ..Default::default() }
    }

    pub fn results(&self) -> Vec<Item<'_>> {
        if self.rename.is_some() {
            return vec![];
        }
        if let Some(templates) = &self.templates {
            let q = self.query.to_lowercase();
            let blank = "blank session".contains(&q).then_some(Item::BlankSession);
            return blank
                .into_iter()
                .chain(templates.iter().filter(|t| t.name.to_lowercase().contains(&q)).map(Item::Template))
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
        commands::filter(&self.query, self.sidebar_visible).into_iter().map(Item::Command).collect()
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
            Some(Item::Template(template)) => Outcome::NewSession(Some((*template).clone())),
            None => Outcome::Handled,
        }
    }

    pub fn on_key_down(&mut self, event: &KeyDownEvent) -> Outcome {
        let ks = &event.keystroke;
        let m = &ks.modifiers;
        let all_selected = std::mem::take(&mut self.all_selected);
        let results = self.results();
        match ks.key.as_str() {
            "a" if m.platform && !m.control && !m.alt && !m.shift => self.all_selected = !self.query.is_empty(),
            "backspace" if all_selected => self.set_query(String::new()),
            "escape" => return Outcome::Close,
            "enter" if self.rename.is_some() => {
                let name = self.query.trim();
                return match (&self.rename, name.is_empty()) {
                    (Some(target), false) => Outcome::Rename(target.clone(), name.to_string()),
                    _ => Outcome::Handled,
                };
            }
            "enter" => return self.pick(self.selected),
            "up" if !results.is_empty() => {
                self.selected = (self.selected + results.len() - 1) % results.len();
                self.scroll.scroll_to_item(self.selected);
            }
            "down" if !results.is_empty() => {
                self.selected = (self.selected + 1) % results.len();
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
                if commands::for_keystroke(ks) == Some(CommandId::CommandPalette) {
                    return Outcome::Close;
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
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        if self.close_confirm.is_some() && self.query.is_empty() {
            self.selected = self.results().len() - 1;
        }
    }
}

/// The palette panel. `on_hover` and `on_click` receive a result index.
pub fn render(
    palette: &Palette,
    on_hover: impl Fn(usize, &mut gpui::Window, &mut gpui::App) + 'static,
    on_click: impl Fn(usize, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Div {
    let on_hover = std::rc::Rc::new(on_hover);
    let on_click = std::rc::Rc::new(on_click);

    let input = div()
        .flex()
        .items_center()
        .px_4()
        .py_3()
        .text_sm()
        .when(palette.rename.is_none(), |d| d.border_b_1().border_color(rgb(crate::config::theme().panel_border)))
        .when(palette.query.is_empty(), |d| {
            let placeholder = match (&palette.rename, &palette.close_confirm) {
                (Some(_), _) => "New name".to_string(),
                (_, Some(c)) => c.target.question(),
                _ if palette.templates.is_some() => "New session".to_string(),
                _ => "Search commands".to_string(),
            };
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

    let results = palette.results();
    let mut list = div()
        .id("palette-results")
        .max_h(px(320.0))
        .overflow_y_scroll()
        .track_scroll(&palette.scroll)
        .p_1p5()
        .flex()
        .flex_col()
        .gap_0p5();
    if results.is_empty() {
        let empty = if palette.templates.is_some() { "No matching sessions" } else { "No matching commands" };
        list = list.child(div().px_3().py_2().text_sm().text_color(rgb(crate::config::theme().muted_text)).child(empty));
    }
    for (i, item) in results.iter().enumerate() {
        let selected = i == palette.selected;
        let theme = crate::config::theme();
        let muted = rgb(if selected { theme.panel_selected_muted } else { theme.muted_text });
        let accent = rgb(if selected { theme.panel_selected_match } else { theme.panel_match });
        let (hover, click) = (on_hover.clone(), on_click.clone());
        let row = div()
            .id(SharedString::from(format!("palette-{i}")))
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
                let name = command.name_when(palette.sidebar_visible);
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
            Item::Template(template) => {
                row.child(highlighted(&template.name, substring_range(&palette.query, &template.name).into_iter().collect(), accent))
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

    div()
        .w(px(500.0))
        .flex()
        .flex_col()
        .bg(rgb(crate::config::theme().panel_bg))
        .border_1()
        .border_color(rgb(crate::config::theme().panel_border))
        .rounded_xl()
        .shadow_lg()
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(input)
        .when(palette.rename.is_none(), |d| d.child(list))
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
    div().w(px(1.5)).h(px(16.0)).bg(rgb(crate::config::theme().panel_selected_bg))
}
