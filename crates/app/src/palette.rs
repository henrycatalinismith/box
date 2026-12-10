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
}

impl Palette {
    /// A rename prompt, starting with the current name.
    pub fn rename(target: RenameTarget, current: String) -> Self {
        Self { query: current, selected: 0, rename: Some(target), sidebar_visible: true, scroll: Default::default() }
    }

    pub fn results(&self) -> Vec<&'static Command> {
        if self.rename.is_some() {
            return vec![];
        }
        commands::filter(&self.query, self.sidebar_visible)
    }

    pub fn on_key_down(&mut self, event: &KeyDownEvent) -> Outcome {
        let ks = &event.keystroke;
        let m = &ks.modifiers;
        let results = self.results();
        match ks.key.as_str() {
            "escape" => return Outcome::Close,
            "enter" if self.rename.is_some() => {
                let name = self.query.trim();
                return match (&self.rename, name.is_empty()) {
                    (Some(target), false) => Outcome::Rename(target.clone(), name.to_string()),
                    _ => Outcome::Handled,
                };
            }
            "enter" => {
                return match results.get(self.selected) {
                    Some(c) => Outcome::Run(c.id),
                    None => Outcome::Handled,
                };
            }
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
                    let q = format!("{}{text}", self.query);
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
            let placeholder = if palette.rename.is_some() { "New name" } else { "Search commands" };
            d.child(caret()).child(div().text_color(rgb(crate::config::theme().muted_text)).child(placeholder))
        })
        .when(!palette.query.is_empty(), |d| {
            d.child(div().text_color(rgb(crate::config::theme().tab_text_bright)).child(palette.query.clone())).child(caret())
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
        list = list.child(div().px_3().py_2().text_sm().text_color(rgb(crate::config::theme().muted_text)).child("No matching commands"));
    }
    for (i, command) in results.iter().enumerate() {
        let selected = i == palette.selected;
        let (hover, click) = (on_hover.clone(), on_click.clone());
        list = list.child(
            div()
                .id(SharedString::from(format!("palette-{i}")))
                .flex()
                .items_center()
                .justify_between()
                .px_3()
                .py_1p5()
                .rounded_lg()
                .text_sm()
                .text_color(rgb(crate::config::theme().tab_text_bright))
                .when(selected, |d| d.bg(rgb(crate::config::theme().panel_selected_bg)))
                .child(command.name_when(palette.sidebar_visible))
                .children(command.shortcut.map(|s| {
                    div()
                        .text_xs()
                        .text_color(rgb(if selected { crate::config::theme().panel_selected_muted } else { crate::config::theme().muted_text }))
                        .child(s.label())
                }))
                .on_hover(move |hovered, window, cx| {
                    if *hovered {
                        hover(i, window, cx);
                    }
                })
                .on_click(move |_, window, cx| click(i, window, cx)),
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

fn caret() -> Div {
    div().w(px(1.5)).h(px(16.0)).bg(rgb(crate::config::theme().panel_selected_bg))
}
