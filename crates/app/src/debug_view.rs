//! `box:debug`: what Box has asked zellij since it started and how long
//! zellij took, shown in the sidebar as if it were a session. Turned on
//! with the Enable Debug View command (⇧⌘D). It's drawn from `zellij::debug`'s records,
//! which are kept whether or not it's shown.

use std::time::Duration;

use gpui::{Bounds, Context, Hsla, Pixels, Role, SharedString, Toggled, div, point, prelude::*, px, rgb, size};
use zellij::debug::{Entry, Outcome};

use crate::Workspace;

/// The name `box:debug` goes by in the sidebar and in `tab_bounds`.
pub const SESSION: &str = "box:debug";

/// How often the view is redrawn while it's shown.
pub const REFRESH: Duration = Duration::from_secs(1);

/// The latency graph's intervals: 300 of 2 s, the 10 minutes of calls
/// `zellij::debug` keeps.
const INTERVALS: usize = 300;
const INTERVAL: Duration = Duration::from_secs(2);
/// The graph's y axis, in ms, on a log scale.
const MIN_MS: f32 = 1.0;
const MAX_MS: f32 = 10_000.0;
/// Calls slower than this count as slow, as in `zellij::debug`.
const SLOW_MS: u64 = 1_000;
const LOG_LIMIT: usize = 1_000;
/// Each log line's height. Lines don't wrap, so the rows are all this tall.
const LOG_ROW: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DebugTab {
    Logs,
    Latency,
}

pub const TABS: [DebugTab; 2] = [DebugTab::Logs, DebugTab::Latency];

impl DebugTab {
    /// Its key in `tab_bounds`, alongside `SESSION`.
    pub fn id(self) -> u64 {
        match self {
            DebugTab::Logs => 0,
            DebugTab::Latency => 1,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            DebugTab::Logs => "Logs",
            DebugTab::Latency => "Latency",
        }
    }

    /// Every box:debug tab has the same icon: nf-md-tire.
    pub fn icon(self) -> &'static str {
        "\u{f1896}"
    }

    pub fn badge(self) -> procinfo::Badge {
        procinfo::Badge::Gray
    }
}

/// What the log shows. Sessions and types are listed by what's hidden, so
/// a session that appears later is shown.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LogFilter {
    pub hidden_sessions: std::collections::BTreeSet<String>,
    pub hidden_types: std::collections::BTreeSet<&'static str>,
    /// Only calls that took `SLOW_MS` or more.
    pub slow: bool,
}

/// The log's dropdowns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LogMenu {
    Sessions,
    Types,
}

const TYPES: [&str; 5] = ["box-action", "zellij-cmd", "zellij-action", "event", "problem"];
/// How lines with no session are listed in the Session column and menu.
const NO_SESSION: &str = "—";

fn entry_type(entry: &Entry) -> &'static str {
    match entry {
        Entry::Call(_) => "zellij-action",
        Entry::Event(e) => TYPES.into_iter().find(|t| *t == e.kind && *t != "zellij-action").unwrap_or("event"),
    }
}

/// The colour a log type is shown in.
fn type_color(ty: &str) -> u32 {
    let theme = crate::config::theme();
    match ty {
        "box-action" => theme.terminal.ansi[15],
        "zellij-cmd" => theme.terminal.ansi[14],
        "zellij-action" => theme.terminal.ansi[10],
        "problem" => theme.error,
        _ => theme.terminal.ansi[12],
    }
}

/// How many lines of each type the log holds, with their colours, in
/// `TYPES` order.
pub fn type_counts() -> Vec<(usize, u32)> {
    let counts: [usize; TYPES.len()] =
        zellij::debug::log_counts(|e| TYPES.iter().position(|t| *t == entry_type(e)).unwrap_or(0));
    TYPES.iter().zip(counts).map(|(t, n)| (n, type_color(t))).collect()
}

fn entry_session(entry: &Entry) -> &str {
    let session = match entry {
        Entry::Call(c) => &c.session,
        Entry::Event(e) => &e.session,
    };
    session.as_deref().unwrap_or(NO_SESSION)
}

impl LogFilter {
    fn keeps(&self, entry: &Entry) -> bool {
        !self.hidden_types.contains(entry_type(entry))
            && !self.hidden_sessions.contains(entry_session(entry))
            && (!self.slow || matches!(entry, Entry::Call(c) if c.took_ms >= SLOW_MS))
    }
}


/// A Unix time in ms as a UTC timestamp, `YYYY-MM-DDTHH:MM:SSZ`.
fn clock(ms: u64) -> String {
    let secs = (ms / 1000) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: gmtime_r fills in the struct it's given.
    unsafe { libc::gmtime_r(&secs, &mut tm) };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

fn outcome_label(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Ok => "ok",
        Outcome::Failed => "failed",
        Outcome::TimedOut => "timed out",
        Outcome::SpawnFailed => "couldn't start",
    }
}

/// The log's columns: heading, width (`None` takes the rest), and
/// whether it's right-aligned.
const COLUMNS: [(&str, Option<f32>, bool); 5] = [
    ("Time", Some(140.0), false),
    ("Duration", Some(64.0), true),
    ("Session", Some(110.0), false),
    ("Type", Some(100.0), false),
    ("What", None, false),
];

/// A log line's cells, one per column, and its colour.
fn cells(entry: &Entry) -> ([String; 5], u32) {
    let theme = crate::config::theme();
    let session = |s: &Option<String>| s.clone().unwrap_or_else(|| "—".into());
    match entry {
        Entry::Call(c) => {
            let color = match c.outcome {
                Outcome::Ok if c.took_ms >= SLOW_MS => theme.terminal.ansi[11],
                Outcome::Ok => type_color("zellij-action"),
                _ => theme.error,
            };
            let mut what = c.command.clone();
            if c.outcome != Outcome::Ok {
                what.push_str(&format!(" — {}", outcome_label(c.outcome)));
            }
            if let Some(fault) = &c.fault {
                what.push_str(&format!(" [fault {fault}]"));
            }
            if let Some(detail) = &c.detail {
                what.push_str(&format!(": {}", detail.lines().next().unwrap_or("")));
            }
            let cells = [clock(c.at), format!("{} ms", c.took_ms), session(&c.session), "zellij-action".into(), what];
            (cells, color)
        }
        Entry::Event(e) => {
            let ty = entry_type(entry);
            let what = match ty {
                "event" if !e.detail.is_empty() => format!("{} ({})", e.kind, e.detail),
                "event" => e.kind.clone(),
                _ => e.detail.clone(),
            };
            ([clock(e.at), String::new(), session(&e.session), ty.into(), what], type_color(ty))
        }
    }
}

/// A button in the bar above the log, highlighted while it's filtering.
fn filter_button(id: &str, active: bool) -> gpui::Stateful<gpui::Div> {
    let theme = crate::config::theme();
    div()
        .id(SharedString::from(id.to_string()))
        .flex()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .rounded(px(5.0))
        .border_1()
        .border_color(rgb(theme.panel_border))
        .text_xs()
        .cursor_pointer()
        .when(active, |d| d.bg(rgb(theme.selected_tab_bg)).text_color(rgb(theme.tab_text_bright)))
        .when(!active, |d| d.hover(|d| d.bg(rgb(theme.button_hover_bg))))
}

/// A checkbox: nf-md-checkbox_marked or nf-md-checkbox_blank_outline.
fn nerd_check(on: bool) -> gpui::Div {
    crate::nerd_icon(if on { "\u{f0132}" } else { "\u{f0131}" })
}

/// A row of cells laid out in the log's columns.
fn columns(texts: [gpui::AnyElement; 5]) -> gpui::Div {
    let mut row = div().flex().gap_3().whitespace_nowrap();
    for ((_, width, right), text) in COLUMNS.iter().zip(texts) {
        let cell = match width {
            Some(w) => div().flex_none().w(px(*w)).overflow_hidden(),
            None => div().flex_1().min_w_0(),
        };
        row = row.child(cell.when(*right, |d| d.flex().justify_end()).child(text));
    }
    row
}

/// Colours as far apart in hue as there are lines to tell apart.
fn series_colors(count: usize) -> Vec<Hsla> {
    let theme = crate::config::theme();
    let dark = Hsla::from(rgb(theme.window_bg)).l < 0.5;
    let lightness = if dark { 0.65 } else { 0.45 };
    (0..count).map(|i| gpui::hsla((0.58 + i as f32 / count.max(1) as f32) % 1.0, 0.8, lightness, 1.0)).collect()
}

/// How far up the graph `ms` is, from 0 at the bottom to 1 at the top.
fn height_of(ms: f32) -> f32 {
    let (lo, hi) = (MIN_MS.log10(), MAX_MS.log10());
    ((ms.max(MIN_MS).log10() - lo) / (hi - lo)).clamp(0.0, 1.0)
}

impl Workspace {
    /// Keep the log at the bottom as lines arrive, unless it's been
    /// scrolled up. Then keep the line at the top where it is, even as old
    /// lines are dropped above it.
    fn follow_log(&mut self, entries: &[(u64, Entry)]) {
        let scroll = &self.debug_log_scroll;
        let scrolled = -f32::from(scroll.offset().y);
        let max = f32::from(scroll.max_offset().y);
        if self.debug_log_shown.is_empty() || scrolled >= max - LOG_ROW / 2.0 {
            scroll.scroll_to_bottom();
        } else {
            let top = (scrolled / LOG_ROW) as usize;
            let within = scrolled - top as f32 * LOG_ROW;
            if let Some(&anchor) = self.debug_log_shown.get(top) {
                let at = entries.partition_point(|(seq, _)| *seq < anchor);
                let x = scroll.offset().x;
                scroll.set_offset(point(x, px(-(at as f32 * LOG_ROW + within))));
            }
        }
        self.debug_log_shown = entries.iter().map(|(seq, _)| *seq).collect();
    }

    /// The selected log lines as text, tab-separated, for copying.
    pub(crate) fn copy_debug_log(&self, cx: &mut Context<Self>) {
        let Some((a, b)) = self.debug_log_selection else { return };
        let (from, to) = (a.min(b), a.max(b));
        let filter = self.debug_filter.clone();
        let lines: Vec<String> = zellij::debug::log(|e| filter.keeps(e), LOG_LIMIT)
            .into_iter()
            .filter(|(seq, _)| (from..=to).contains(seq))
            .map(|(_, e)| cells(&e).0.join("\t").trim_end().to_string())
            .collect();
        if !lines.is_empty() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(lines.join("\n") + "\n"));
        }
    }

    fn filter_changed(&mut self, cx: &mut Context<Self>) {
        self.debug_log_shown.clear();
        self.debug_log_selection = None;
        cx.notify();
    }

    /// A dropdown of checkboxes for showing and hiding sessions or types.
    fn render_log_menu(&self, menu: LogMenu, options: Vec<String>, cx: &mut Context<Self>) -> gpui::Div {
        let theme = crate::config::theme();
        let hidden = |o: &str| match menu {
            LogMenu::Sessions => self.debug_filter.hidden_sessions.contains(o),
            LogMenu::Types => self.debug_filter.hidden_types.contains(o),
        };
        let hidden_count = options.iter().filter(|o| hidden(o)).count();
        let label = match menu {
            LogMenu::Sessions => "Sessions",
            LogMenu::Types => "Types",
        };
        let shown: Vec<&String> = options.iter().filter(|o| !hidden(o)).collect();
        let summary = match shown.as_slice() {
            _ if hidden_count == 0 => "All".to_string(),
            [only] => only.to_string(),
            _ => format!("{} of {}", shown.len(), options.len()),
        };
        let open = self.debug_log_menu == Some(menu);
        let button = filter_button(&format!("debug-menu-{label}"), hidden_count > 0)
            .role(Role::Button).map(crate::a11y_focusable)
            .aria_label(format!("{label}: {summary}"))
            .aria_expanded(open)
            .child(format!("{label}: {summary}"))
            .child(crate::nerd_icon(crate::CHEVRON_DOWN_ICON))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    // The click that closed the menu by landing outside it
                    // shouldn't open it again.
                    let just_closed = this.debug_log_menu_closed.is_some_and(|(m, at)| m == menu && at.elapsed() < Duration::from_millis(50));
                    this.debug_log_menu = if this.debug_log_menu == Some(menu) || just_closed { None } else { Some(menu) };
                    cx.notify();
                }),
            );
        let all = options.clone();
        let items = options.into_iter().map(|option| {
            let all = all.clone();
            let shown = !hidden(&option);
            let id = SharedString::from(format!("debug-menu-{label}-{option}"));
            div()
                .id(id)
                .role(Role::MenuItemCheckBox).map(crate::a11y_focusable)
                .aria_label(option.clone())
                .aria_toggled(if shown { Toggled::True } else { Toggled::False })
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_0p5()
                .rounded(px(4.0))
                .cursor_pointer()
                .whitespace_nowrap()
                .hover(|d| d.bg(rgb(theme.panel_selected_bg)))
                .child(nerd_check(shown))
                .child(option.clone())
                .on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                    let only = e.modifiers().platform;
                    let f = &mut this.debug_filter;
                    match menu {
                        // ⌘-click shows just this one.
                        LogMenu::Sessions if only => {
                            f.hidden_sessions = all.iter().filter(|o| **o != option).cloned().collect();
                        }
                        LogMenu::Types if only => {
                            f.hidden_types = TYPES.into_iter().filter(|t| *t != option).collect();
                        }
                        LogMenu::Sessions => {
                            if !f.hidden_sessions.remove(&option) {
                                f.hidden_sessions.insert(option.clone());
                            }
                        }
                        LogMenu::Types => {
                            if let Some(t) = TYPES.iter().find(|t| **t == option)
                                && !f.hidden_types.remove(t)
                            {
                                f.hidden_types.insert(t);
                            }
                        }
                    }
                    this.filter_changed(cx);
                }))
        });
        div().relative().child(button).when(open, |d| {
            d.child(gpui::deferred(
                div()
                    .id(SharedString::from(format!("debug-menu-list-{label}")))
                    .role(Role::Menu).map(crate::a11y_focusable)
                    .aria_label(label)
                    .occlude()
                    .absolute()
                    .top_full()
                    .left_0()
                    .mt_1()
                    .min_w(px(160.0))
                    .max_h(px(320.0))
                    .overflow_y_scroll()
                    .p_1()
                    .flex()
                    .flex_col()
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(rgb(theme.panel_border))
                    .bg(rgb(theme.panel_bg))
                    .shadow_lg()
                    .text_xs()
                    .text_color(rgb(theme.tab_text_bright))
                    .children(items)
                    .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                        if this.debug_log_menu == Some(menu) {
                            this.debug_log_menu = None;
                            this.debug_log_menu_closed = Some((menu, std::time::Instant::now()));
                            cx.notify();
                        }
                    })),
            ))
        })
    }

    /// Select every log line shown.
    pub(crate) fn select_all_debug_log(&mut self, cx: &mut Context<Self>) {
        if let (Some(&first), Some(&last)) = (self.debug_log_shown.first(), self.debug_log_shown.last()) {
            self.debug_log_selection = Some((first, last));
            cx.notify();
        }
    }

    pub(crate) fn render_debug(&mut self, tab: DebugTab, cx: &mut Context<Self>) -> gpui::AnyElement {
        let body = match tab {
            DebugTab::Logs => self.render_debug_logs(cx),
            DebugTab::Latency => render_latency(),
        };
        div().size_full().flex().flex_col().text_color(rgb(crate::config::theme().tab_text)).child(body).into_any_element()
    }

    fn render_debug_logs(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let theme = crate::config::theme();
        let filter = self.debug_filter.clone();
        let entries = zellij::debug::log(|e| filter.keeps(e), LOG_LIMIT);
        self.follow_log(&entries);
        let font = crate::config::get().font_family;
        let mut sessions: Vec<String> =
            zellij::debug::log_sessions().into_iter().map(|s| s.unwrap_or_else(|| NO_SESSION.into())).collect();
        sessions.sort();
        let filters = div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .flex_none()
            .child(self.render_log_menu(LogMenu::Sessions, sessions, cx))
            .child(self.render_log_menu(LogMenu::Types, TYPES.map(String::from).to_vec(), cx))
            .child(
                filter_button("debug-slow", filter.slow)
                    .role(Role::CheckBox).map(crate::a11y_focusable)
                    .aria_label("Slow")
                    .aria_toggled(if filter.slow { Toggled::True } else { Toggled::False })
                    .child(nerd_check(filter.slow))
                    .child("Slow")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.debug_filter.slow = !this.debug_filter.slow;
                        this.filter_changed(cx);
                    })),
            );
        let selection = self.debug_log_selection.map(|(a, b)| a.min(b)..=a.max(b));
        let rows = entries.into_iter().map(|(seq, entry)| {
            let (texts, color) = cells(&entry);
            let selected = selection.as_ref().is_some_and(|s| s.contains(&seq));
            columns(texts.map(|t| t.into_any_element()))
                .px_3()
                .text_color(rgb(color))
                .when(selected, |d| d.bg(rgb(theme.selected_tab_bg)))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                        let anchor = match this.debug_log_selection {
                            Some((anchor, _)) if e.modifiers.shift => anchor,
                            _ => seq,
                        };
                        this.debug_log_selection = Some((anchor, seq));
                        this.debug_log_dragging = true;
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(move |this, _: &gpui::MouseMoveEvent, _, cx| {
                    if this.debug_log_dragging
                        && let Some((anchor, head)) = this.debug_log_selection
                        && head != seq
                    {
                        this.debug_log_selection = Some((anchor, seq));
                        cx.notify();
                    }
                }))
        });
        let headings = columns(COLUMNS.map(|(name, _, _)| name.into_any_element()))
            .flex_none()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(rgb(theme.pane_border))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(rgb(theme.muted_text));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(filters)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .font_family(font)
                    .text_size(px(11.0))
                    .line_height(px(LOG_ROW))
                    .child(headings)
                    .child(
                        div()
                            .id("debug-log")
                            .track_scroll(&self.debug_log_scroll)
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .pb_2()
                            .cursor(gpui::CursorStyle::IBeam)
                            .on_mouse_up(gpui::MouseButton::Left, cx.listener(|this, _, _, _| this.debug_log_dragging = false))
                            .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(|this, _, _, _| this.debug_log_dragging = false))
                            .children(rows),
                    ),
            )
            .into_any_element()
    }
}

fn render_latency() -> gpui::AnyElement {
    let theme = crate::config::theme();
    let graph = zellij::debug::latency(INTERVALS, INTERVAL);
    let colors = series_colors(graph.series.len());
    // The last minute, for the legend.
    let recent = (60 / INTERVAL.as_secs() as usize).min(INTERVALS);
    let legend: Vec<_> = graph
        .series
        .iter()
        .zip(&colors)
        .map(|(s, color)| {
            let tail = INTERVALS - recent;
            let worst = s.p95_ms[tail..].iter().flatten().max().copied();
            let calls: usize = s.calls[tail..].iter().sum();
            let failed: usize = s.failed[tail..].iter().sum();
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(div().size(px(8.0)).rounded_full().bg(*color))
                .child(div().text_color(rgb(theme.tab_text_bright)).child(s.session.clone().unwrap_or_else(|| "no session".into())))
                .child(div().text_color(rgb(theme.muted_text)).child(match worst {
                    Some(ms) => format!("p95 up to {ms} ms, {calls} calls in the last minute"),
                    None => "no calls in the last minute".into(),
                }))
                .when(failed > 0, |d| d.child(div().text_color(rgb(theme.error)).child(format!("{failed} failed"))))
        })
        .collect();
    let gridlines = [1.0, 10.0, 100.0, 1000.0, 10_000.0];
    let labels = gridlines.map(|ms: f32| {
        let label = if ms >= 1000.0 { format!("{} s", ms / 1000.0) } else { format!("{ms} ms") };
        div()
            .absolute()
            .right_full()
            .mr_2()
            .top(gpui::relative(1.0 - height_of(ms)))
            .mt(px(-7.0))
            .text_size(px(10.0))
            .text_color(rgb(theme.muted_text))
            .whitespace_nowrap()
            .child(label)
    });
    let green: Hsla = rgb(theme.terminal.ansi[10]).into();
    let red: Hsla = rgb(theme.error).into();
    let chart = gpui::canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let theme = crate::config::theme();
            let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let span = graph.end.saturating_sub(graph.start).max(1) as f32;
            let x_of = |ms: u64| x0 + w * (ms.saturating_sub(graph.start) as f32 / span);
            // Each point sits in the middle of its interval.
            let at = |i: usize, ms: f32| point(px(x0 + w * (i as f32 + 0.5) / INTERVALS as f32), px(y0 + h * (1.0 - height_of(ms))));
            let grid: Hsla = rgb(theme.muted_text).into();
            for ms in gridlines {
                let y = y0 + h * (1.0 - height_of(ms));
                window.paint_quad(gpui::fill(Bounds::new(point(px(x0), px(y)), size(px(w), px(1.0))), grid.opacity(0.2)));
            }
            let slow = y0 + h * (1.0 - height_of(SLOW_MS as f32));
            window.paint_quad(gpui::fill(Bounds::new(point(px(x0), px(slow)), size(px(w), px(1.0))), red.opacity(0.5)));
            for marker in &graph.markers {
                let color = match marker.kind {
                    zellij::debug::MarkerKind::Started => green,
                    zellij::debug::MarkerKind::Stopped => red,
                };
                let x = x_of(marker.at);
                let mut y = y0;
                while y < y0 + h {
                    window.paint_quad(gpui::fill(Bounds::new(point(px(x - 0.75), px(y)), size(px(1.5), px(3.0))), color));
                    y += 6.0;
                }
            }
            for (s, &color) in graph.series.iter().zip(&colors) {
                let mut path: Option<gpui::PathBuilder> = None;
                let mut drawn = 0;
                let flush = |path: &mut Option<gpui::PathBuilder>, drawn: &mut usize, window: &mut gpui::Window| {
                    if let Some(p) = path.take()
                        && *drawn > 1
                        && let Ok(p) = p.build()
                    {
                        window.paint_path(p, color);
                    }
                    *drawn = 0;
                };
                for (i, p95) in s.p95_ms.iter().enumerate() {
                    match p95 {
                        Some(ms) => {
                            let pt = at(i, *ms as f32);
                            match path.as_mut() {
                                Some(p) => p.line_to(pt),
                                None => {
                                    let mut p = gpui::PathBuilder::stroke(px(1.5));
                                    p.move_to(pt);
                                    path = Some(p);
                                }
                            }
                            drawn += 1;
                            // A lone point would otherwise not show.
                            window.paint_quad(gpui::fill(Bounds::centered_at(pt, size(px(3.0), px(3.0))), color).corner_radii(px(1.5)));
                        }
                        None => flush(&mut path, &mut drawn, window),
                    }
                }
                flush(&mut path, &mut drawn, window);
                for (i, &failed) in s.failed.iter().enumerate() {
                    if failed > 0 {
                        let pt = at(i, s.p95_ms[i].unwrap_or(MAX_MS as u64) as f32);
                        window.paint_quad(gpui::fill(Bounds::centered_at(pt, size(px(7.0), px(7.0))), red).corner_radii(px(3.5)));
                    }
                }
            }
        },
    )
    .size_full();
    div()
        .size_full()
        .flex()
        .flex_col()
        .p_3()
        .gap_3()
        .child(div().text_xs().text_color(rgb(theme.tab_text_bright)).child("Zellij call latency p95"))
        .child(div().flex_1().min_h_0().ml(px(44.0)).mr_2().my_2().relative().child(chart).children(labels))
        .child(
            div()
                .flex()
                .justify_between()
                .ml(px(44.0))
                .mr_2()
                .text_size(px(10.0))
                .text_color(rgb(theme.muted_text))
                .child("10 min ago")
                .child("now"),
        )
        .child(div().flex().flex_col().gap_1().text_xs().children(legend))
        .into_any_element()
}
