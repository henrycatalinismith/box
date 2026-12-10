//! The settings panel (⌘,), which edits ~/.config/box/config.kdl.

use std::rc::Rc;

use gpui::{Div, KeyDownEvent, MouseButton, SharedString, div, prelude::*, px, rgb};
use kdl::KdlValue;

use crate::config::{self, MAX_FONT_SIZE, MIN_FONT_SIZE};
use crate::theme::THEMES;

const ROWS: usize = 3;
const THEME_ROW: usize = 0;
const FAMILY_ROW: usize = 1;
const SIZE_ROW: usize = 2;

pub struct Settings {
    pub selected: usize,
    /// Installed monospace font families, sorted by name.
    pub fonts: Vec<SharedString>,
    /// The open font family dropdown.
    pub dropdown: Option<Dropdown>,
    pub error: Option<String>,
}

pub struct Dropdown {
    pub query: String,
    /// Index into `matches()`.
    pub highlighted: usize,
    pub scroll: gpui::ScrollHandle,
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

pub enum Outcome {
    Handled,
    Close,
}

/// Something the panel can change, from the keyboard or a click.
#[derive(Clone, Copy)]
pub enum Change {
    Select(usize),
    OpenDropdown,
    Highlight(usize),
    FontFamily(usize),
    Theme(&'static str),
    FontSize(f32),
}

impl Settings {
    pub fn new(fonts: Vec<SharedString>) -> Self {
        Self { selected: THEME_ROW, fonts, dropdown: None, error: None }
    }

    /// Fonts matching the dropdown's query, by name.
    pub fn matches(&self) -> Vec<SharedString> {
        let query = self.dropdown.as_ref().map_or("", |d| d.query.as_str()).to_lowercase();
        self.fonts.iter().filter(|f| f.to_lowercase().contains(&query)).cloned().collect()
    }

    fn open_dropdown(&mut self, query: String) {
        let current = config::get().font_family;
        let mut dropdown = Dropdown { query, highlighted: 0, scroll: gpui::ScrollHandle::new() };
        self.selected = FAMILY_ROW;
        if dropdown.query.is_empty() {
            dropdown.highlighted = self.fonts.iter().position(|f| *f == current).unwrap_or(0);
        }
        dropdown.scroll.scroll_to_item(dropdown.highlighted);
        self.dropdown = Some(dropdown);
    }

    fn on_dropdown_key(&mut self, event: &KeyDownEvent) {
        let ks = &event.keystroke;
        let count = self.matches().len();
        let Some(dropdown) = &mut self.dropdown else { return };
        match ks.key.as_str() {
            "escape" => self.dropdown = None,
            "enter" => {
                let i = dropdown.highlighted;
                self.apply(Change::FontFamily(i));
            }
            "up" | "down" if count > 0 => {
                let step = if ks.key == "up" { count - 1 } else { 1 };
                dropdown.highlighted = (dropdown.highlighted + step) % count;
                dropdown.scroll.scroll_to_item(dropdown.highlighted);
            }
            "backspace" => {
                if ks.modifiers.platform {
                    dropdown.query.clear();
                } else {
                    dropdown.query.pop();
                }
                dropdown.highlighted = 0;
                dropdown.scroll.scroll_to_item(0);
            }
            _ if ks.modifiers.platform || ks.modifiers.control => {}
            _ => {
                if let Some(text) = &ks.key_char
                    && !text.chars().any(char::is_control)
                {
                    dropdown.query.push_str(text);
                    dropdown.highlighted = 0;
                    dropdown.scroll.scroll_to_item(0);
                }
            }
        }
    }

    pub fn on_key_down(&mut self, event: &KeyDownEvent) -> Outcome {
        let ks = &event.keystroke;
        let m = &ks.modifiers;
        if self.dropdown.is_some() && !(m.platform && ks.key == ",") {
            self.on_dropdown_key(event);
            return Outcome::Handled;
        }
        match ks.key.as_str() {
            "escape" => return Outcome::Close,
            "," if m.platform => return Outcome::Close,
            "enter" | "space" if self.selected == FAMILY_ROW => self.open_dropdown(String::new()),
            "up" => self.apply(Change::Select((self.selected + ROWS - 1) % ROWS)),
            "down" | "tab" if !m.shift => self.apply(Change::Select((self.selected + 1) % ROWS)),
            "tab" => self.apply(Change::Select((self.selected + ROWS - 1) % ROWS)),
            "left" | "right" => {
                let step = if ks.key == "left" { -1 } else { 1 };
                match self.selected {
                    THEME_ROW => {
                        let current = THEMES.iter().position(|t| t.name == config::theme().name).unwrap_or(0) as isize;
                        let next = (current + step).rem_euclid(THEMES.len() as isize) as usize;
                        self.apply(Change::Theme(THEMES[next].name));
                    }
                    SIZE_ROW => self.apply(Change::FontSize(config::get().font_size + step as f32)),
                    _ => {}
                }
            }
            _ if m.platform || m.control => {}
            _ if self.selected == FAMILY_ROW => {
                if let Some(text) = &ks.key_char
                    && !text.chars().any(char::is_control)
                {
                    self.open_dropdown(text.clone());
                }
            }
            _ => {}
        }
        Outcome::Handled
    }

    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Select(row) => {
                if row != FAMILY_ROW {
                    self.dropdown = None;
                }
                self.selected = row;
            }
            Change::OpenDropdown => match self.dropdown {
                Some(_) => self.dropdown = None,
                None => self.open_dropdown(String::new()),
            },
            Change::Highlight(i) => {
                if let Some(d) = &mut self.dropdown {
                    d.highlighted = i;
                }
            }
            Change::FontFamily(i) => {
                if let Some(family) = self.matches().get(i) {
                    self.write("font-family", KdlValue::String(family.to_string()));
                }
                self.dropdown = None;
            }
            Change::Theme(name) => self.write("theme", KdlValue::String(name.into())),
            Change::FontSize(size) => {
                let size = size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
                let value = if size.fract() == 0.0 {
                    KdlValue::Integer(size as i128)
                } else {
                    KdlValue::Float(size as f64)
                };
                self.write("font-size", value);
            }
        }
    }

    fn write(&mut self, key: &str, value: KdlValue) {
        self.error = config::set(key, value).err();
    }
}

/// The settings panel. `on_change` gets each change made by clicking.
pub fn render(settings: &Settings, close: gpui::AnyElement, on_change: impl Fn(Change, &mut gpui::Window, &mut gpui::App) + 'static) -> Div {
    let theme = config::theme();
    let config = config::get();
    let on_change = Rc::new(on_change);

    let row = |i: usize, label: &'static str, control: gpui::AnyElement| {
        let select = on_change.clone();
        div()
            .id(SharedString::from(format!("settings-row-{i}")))
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .px_3()
            .py_2()
            .rounded_lg()
            .when(settings.selected == i, |d| d.bg(rgb(theme.selected_tab_bg)))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| select(Change::Select(i), window, cx))
            .child(div().text_color(rgb(theme.tab_text)).child(label))
            .child(control)
    };

    let button = |id: String, label: String, active: bool, change: Change| {
        let pick = on_change.clone();
        div()
            .id(SharedString::from(id))
            .px_2p5()
            .py_0p5()
            .rounded_md()
            .border_1()
            .border_color(rgb(if active { theme.focused_pane_border } else { theme.panel_border }))
            .when(active, |d| d.bg(rgb(theme.panel_selected_bg)).text_color(rgb(theme.tab_text_bright)))
            .when(!active, |d| d.text_color(rgb(theme.muted_text)))
            .hover(|d| d.text_color(rgb(theme.tab_text_bright)))
            .on_click(move |_, window, cx| pick(change, window, cx))
            .child(label)
    };

    let mut themes = div().flex().gap_1();
    for t in THEMES {
        themes = themes.child(button(format!("settings-theme-{}", t.name), t.name.into(), t.name == theme.name, Change::Theme(t.name)));
    }

    let open = on_change.clone();
    let family = div()
        .id("settings-family")
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .min_w(px(180.0))
        .px_2()
        .py_0p5()
        .rounded_md()
        .border_1()
        .border_color(rgb(if settings.dropdown.is_some() { theme.focused_pane_border } else { theme.panel_border }))
        .text_color(rgb(theme.tab_text_bright))
        .on_click(move |_, window, cx| open(Change::OpenDropdown, window, cx))
        .child(match &settings.dropdown {
            Some(d) if !d.query.is_empty() => div()
                .flex()
                .items_center()
                .child(d.query.clone())
                .child(div().w(px(1.5)).h(px(14.0)).bg(rgb(theme.tab_text_bright))),
            _ => div().font_family(config.font_family.clone()).child(config.font_family.clone()),
        })
        .child(div().text_xs().text_color(rgb(theme.muted_text)).child("▾"));

    let dropdown = settings.dropdown.as_ref().map(|d| {
        let matches = settings.matches();
        let mut list = div()
            .id("settings-fonts")
            .mx_3()
            .mb_1p5()
            .max_h(px(240.0))
            .overflow_y_scroll()
            .track_scroll(&d.scroll)
            .p_1()
            .flex()
            .flex_col()
            .rounded_lg()
            .border_1()
            .border_color(rgb(theme.panel_border))
            .bg(rgb(theme.window_bg));
        if matches.is_empty() {
            list = list.child(div().px_2().py_1().text_color(rgb(theme.muted_text)).child("No matching monospace fonts"));
        }
        for (i, name) in matches.into_iter().enumerate() {
            let (hover, pick) = (on_change.clone(), on_change.clone());
            let current = name == config.font_family;
            list = list.child(
                div()
                    .id(SharedString::from(format!("settings-font-{i}")))
                    .flex()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .font_family(name.clone())
                    .text_color(rgb(theme.tab_text_bright))
                    .when(i == d.highlighted, |d| d.bg(rgb(theme.panel_selected_bg)))
                    .on_hover(move |hovered, window, cx| {
                        if *hovered {
                            hover(Change::Highlight(i), window, cx);
                        }
                    })
                    .on_click(move |_, window, cx| pick(Change::FontFamily(i), window, cx))
                    .child(name)
                    .when(current, |d| d.child(div().text_color(rgb(theme.muted_text)).child("✓"))),
            );
        }
        list
    });

    let size = config.font_size;
    let sizes = div()
        .flex()
        .items_center()
        .gap_2()
        .child(button("settings-size-down".into(), "−".into(), false, Change::FontSize(size - 1.0)))
        .child(div().min_w(px(32.0)).flex().justify_center().text_color(rgb(theme.tab_text_bright)).child(format!("{size}")))
        .child(button("settings-size-up".into(), "+".into(), false, Change::FontSize(size + 1.0)));

    div()
        .w(px(420.0))
        .flex()
        .flex_col()
        .bg(rgb(theme.panel_bg))
        .border_1()
        .border_color(rgb(theme.panel_border))
        .rounded_xl()
        .shadow_lg()
        .overflow_hidden()
        .text_sm()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .pl_4()
                .pr_3()
                .py_3()
                .border_b_1()
                .border_color(rgb(theme.panel_border))
                .text_color(rgb(theme.tab_text_bright))
                .child("Settings")
                .child(close),
        )
        .child(
            div()
                .p_1p5()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(row(THEME_ROW, "Theme", themes.into_any_element()))
                .child(row(FAMILY_ROW, "Font family", family.into_any_element()))
                .children(dropdown)
                .child(row(SIZE_ROW, "Font size", sizes.into_any_element())),
        )
        .child(
            div()
                .px_4()
                .py_2()
                .border_t_1()
                .border_color(rgb(theme.panel_border))
                .text_xs()
                .text_color(rgb(if settings.error.is_some() { theme.error } else { theme.muted_text }))
                .child(settings.error.clone().unwrap_or_else(|| "Saved to ~/.config/box/config.kdl".into())),
        )
}
