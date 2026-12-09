mod keys;
mod terminal_view;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Application, Bounds, Context, FocusHandle, Focusable, KeyDownEvent, SharedString,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size,
};
use terminal::{Command, Terminal};
use zellij::Session;

const SIDEBAR_WIDTH: f32 = 240.0;
const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const SPINNER_INTERVAL: Duration = Duration::from_millis(80);

struct Workspace {
    focus: FocusHandle,
    sessions: Vec<Session>,
    active: Option<String>,
    collapsed: HashSet<String>,
    terminals: HashMap<String, Arc<Terminal>>,
    error: Option<String>,
    started: Instant,
    spinner_frame: usize,
}

impl Workspace {
    fn new(cx: &mut Context<Self>) -> Self {
        // Repaint when the visible terminal has new output.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let Ok(()) = this.update(cx, |this, cx| {
                    let mut dirty = this.active_terminal().is_some_and(|t| t.take_dirty());
                    let frame = (this.started.elapsed().as_millis() / SPINNER_INTERVAL.as_millis()) as usize;
                    if frame != this.spinner_frame {
                        this.spinner_frame = frame;
                        dirty |= this.any_visible_busy();
                    }
                    if dirty {
                        cx.notify();
                    }
                }) else {
                    break;
                };
            }
        })
        .detach();

        // Poll the session list until the zellij plugin feed exists.
        cx.spawn(async move |this, cx| {
            loop {
                let result = cx.background_executor().spawn(async { zellij::list_sessions() }).await;
                let Ok(()) = this.update(cx, |this, cx| this.apply_sessions(result, cx)) else {
                    break;
                };
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        })
        .detach();

        Self {
            focus: cx.focus_handle(),
            sessions: vec![],
            active: None,
            collapsed: HashSet::new(),
            terminals: HashMap::new(),
            error: None,
            started: Instant::now(),
            spinner_frame: 0,
        }
    }

    fn apply_sessions(&mut self, result: anyhow::Result<Vec<Session>>, cx: &mut Context<Self>) {
        match result {
            Ok(sessions) => {
                self.error = None;
                self.sessions = sessions;
                if self.active.is_none()
                    && let Some(first) = self.sessions.iter().find(|s| !s.exited)
                {
                    let name = first.name.clone();
                    self.activate(&name, cx);
                }
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        cx.notify();
    }

    /// Run a zellij action in the background, then refresh the sidebar.
    fn run_action(&mut self, session: &str, args: Vec<String>, cx: &mut Context<Self>) {
        let session = session.to_string();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let args: Vec<&str> = args.iter().map(String::as_str).collect();
                    zellij::action(&session, &args)?;
                    zellij::list_sessions()
                })
                .await;
            let _ = this.update(cx, |this, cx| this.apply_sessions(result, cx));
        })
        .detach();
    }

    fn new_tab(&mut self, session: &str, cx: &mut Context<Self>) {
        self.collapsed.remove(session);
        self.activate(session, cx);
        self.run_action(session, vec!["new-tab".into()], cx);
    }

    fn close_tab(&mut self, session: &str, tab_id: u64, cx: &mut Context<Self>) {
        if let Some(s) = self.sessions.iter_mut().find(|s| s.name == session) {
            s.tabs.retain(|t| t.id != tab_id);
        }
        cx.notify();
        self.run_action(session, vec!["close-tab-by-id".into(), tab_id.to_string()], cx);
    }

    fn any_visible_busy(&self) -> bool {
        self.sessions
            .iter()
            .filter(|s| !self.collapsed.contains(&s.name))
            .any(|s| s.tabs.iter().any(|t| t.is_busy()))
    }

    fn active_terminal(&self) -> Option<&Arc<Terminal>> {
        self.terminals.get(self.active.as_ref()?)
    }

    fn activate(&mut self, name: &str, cx: &mut Context<Self>) {
        let dead = self.terminals.get(name).is_some_and(|t| t.has_exited());
        if dead || !self.terminals.contains_key(name) {
            let argv = zellij::attach_command(name);
            let mut cmd = Command::new(&argv[0]);
            cmd.args(&argv[1..]);
            cmd.env("TERM", "xterm-256color");
            cmd.env("COLORTERM", "truecolor");
            cmd.env_remove("ZELLIJ");
            cmd.env_remove("ZELLIJ_SESSION_NAME");
            if let Some(home) = std::env::var_os("HOME") {
                cmd.cwd(home);
            }
            match Terminal::spawn(cmd, 80, 24) {
                Ok(t) => {
                    self.terminals.insert(name.to_string(), Arc::new(t));
                }
                Err(e) => {
                    self.error = Some(format!("attach {name}: {e}"));
                    return;
                }
            }
        }
        self.active = Some(name.to_string());
        cx.notify();
    }

    fn select_tab(&mut self, session: &str, tab_id: u64, cx: &mut Context<Self>) {
        self.activate(session, cx);
        // Optimistically mark the tab active until the next poll confirms it.
        if let Some(s) = self.sessions.iter_mut().find(|s| s.name == session) {
            for tab in &mut s.tabs {
                tab.active = tab.id == tab_id;
            }
        }
        let session = session.to_string();
        cx.background_executor()
            .spawn(async move {
                let _ = zellij::go_to_tab(&session, tab_id);
            })
            .detach();
    }

    fn toggle_collapsed(&mut self, session: &str, cx: &mut Context<Self>) {
        if !self.collapsed.remove(session) {
            self.collapsed.insert(session.to_string());
        }
        cx.notify();
    }

    /// Tabs reachable with ctrl-tab: every tab of every live, expanded session.
    fn nav_order(&self) -> Vec<(String, u64)> {
        self.sessions
            .iter()
            .filter(|s| !s.exited && !self.collapsed.contains(&s.name))
            .flat_map(|s| s.tabs.iter().map(|t| (s.name.clone(), t.id)))
            .collect()
    }

    fn cycle_tab(&mut self, forward: bool, cx: &mut Context<Self>) {
        let order = self.nav_order();
        if order.is_empty() {
            return;
        }
        let current = self.active.as_ref().and_then(|name| {
            let session = self.sessions.iter().find(|s| &s.name == name)?;
            let tab = session.tabs.iter().find(|t| t.active)?;
            order.iter().position(|(s, id)| s == name && *id == tab.id)
        });
        let len = order.len();
        let next = match (current, forward) {
            (Some(i), true) => (i + 1) % len,
            (Some(i), false) => (i + len - 1) % len,
            (None, true) => self.first_index_after_active(&order).unwrap_or(0),
            (None, false) => self
                .first_index_after_active(&order)
                .map_or(len - 1, |i| (i + len - 1) % len),
        };
        let (session, tab_id) = order[next].clone();
        self.select_tab(&session, tab_id, cx);
    }

    /// When the active session is collapsed, the first nav entry belonging to
    /// a session listed after it.
    fn first_index_after_active(&self, order: &[(String, u64)]) -> Option<usize> {
        let active = self.active.as_ref()?;
        let pos = self.sessions.iter().position(|s| &s.name == active)?;
        let later: HashSet<&str> =
            self.sessions[pos + 1..].iter().map(|s| s.name.as_str()).collect();
        order.iter().position(|(s, _)| later.contains(s.as_str()))
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        if ks.key == "tab" && ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform {
            self.cycle_tab(!ks.modifiers.shift, cx);
            cx.stop_propagation();
            return;
        }
        let Some(term) = self.active_terminal() else { return };
        if let Some(bytes) = keys::to_bytes(&event.keystroke, term.app_cursor()) {
            term.write(&bytes);
            cx.stop_propagation();
        }
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div().flex().flex_col().gap_1().p_2();
        for session in &self.sessions {
            let is_active = self.active.as_deref() == Some(&session.name);
            let collapsed = self.collapsed.contains(&session.name);
            let name = session.name.clone();
            let toggle_name = session.name.clone();
            list = list.child(
                div()
                    .id(SharedString::from(format!("session-{name}")))
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(if session.exited { rgb(0x6b6b73) } else { rgb(0xe4e4e7) })
                    .when(is_active, |d| d.bg(rgb(0x27272a)))
                    .hover(|d| d.bg(rgb(0x2f2f33)))
                    .group(SharedString::from(format!("session-row-{name}")))
                    .child(session.name.clone())
                    .when(!session.exited, |row| {
                        let group = SharedString::from(format!("session-row-{name}"));
                        let new_tab_name = session.name.clone();
                        row.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_0p5()
                                .invisible()
                                .group_hover(group, |s| s.visible())
                                .child(
                                    icon_button(format!("new-tab-{name}"), "+")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.new_tab(&new_tab_name, cx);
                                        })),
                                )
                                .child(
                                    icon_button(
                                        format!("collapse-{name}"),
                                        if collapsed { "›" } else { "⌄" },
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.toggle_collapsed(&toggle_name, cx);
                                    })),
                                ),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.activate(&name, cx))),
            );
            if collapsed {
                continue;
            }
            for tab in &session.tabs {
                let name = session.name.clone();
                let tab_id = tab.id;
                let selected = is_active && tab.active;
                let look = tab_presentation(tab);
                list = list.child(
                    div()
                        .id(SharedString::from(format!("tab-{}-{tab_id}", session.name)))
                        .flex()
                        .items_center()
                        .gap_2()
                        .ml_3()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .text_sm()
                        .text_color(rgb(0xa1a1aa))
                        .when(selected, |d| d.bg(rgb(0x27272a)).text_color(rgb(0xf4f4f5)))
                        .hover(|d| d.bg(rgb(0x2f2f33)))
                        .group(SharedString::from(format!("tab-row-{}-{tab_id}", session.name)))
                        .child(if tab.is_busy() {
                            div()
                                .flex_none()
                                .w(px(20.0))
                                .flex()
                                .justify_center()
                                .text_color(rgb(0x60a5fa))
                                .child(SPINNER[self.spinner_frame % SPINNER.len()])
                        } else {
                            div().flex_none().w(px(20.0)).flex().justify_center().child(look.icon)
                        })
                        .child(div().flex_1().overflow_hidden().text_ellipsis().whitespace_nowrap().child(look.name))
                        .child({
                            let name = session.name.clone();
                            icon_button(format!("close-{}-{tab_id}", session.name), "×")
                                .invisible()
                                .group_hover(
                                    SharedString::from(format!("tab-row-{}-{tab_id}", session.name)),
                                    |s| s.visible(),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.close_tab(&name, tab_id, cx);
                                }))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.select_tab(&name, tab_id, cx))),
                );
            }
        }
        if let Some(err) = &self.error {
            list = list.child(div().p_2().text_xs().text_color(rgb(0xf87171)).child(err.clone()));
        }

        div()
            .id("sidebar")
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_none()
            .pt(px(32.0))
            .bg(rgb(0x111113))
            .border_r_1()
            .border_color(rgb(0x27272a))
            .overflow_y_scroll()
            .child(list)
    }
}

fn tab_presentation(tab: &zellij::Tab) -> procinfo::Presentation {
    match tab.focused_pane() {
        Some(pane) => procinfo::present(&procinfo::PaneInfo {
            command: pane.pane_command.as_deref(),
            title: &pane.title,
            cwd: pane.pane_cwd.as_deref(),
        }),
        None => procinfo::Presentation { icon: "⚙️", name: tab.name.clone() },
    }
}

fn icon_button(id: String, label: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .justify_center()
        .size(px(20.0))
        .rounded_sm()
        .text_color(rgb(0x8b8b94))
        .hover(|d| d.bg(rgb(0x3f3f46)).text_color(rgb(0xf4f4f5)))
        .child(label)
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let main = match self.active_terminal() {
            Some(term) => div()
                .size_full()
                .p_1()
                .bg(rgb(0x18181b))
                .child(terminal_view::terminal_element(term.clone(), focused))
                .into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(0x71717a))
                .child("No zellij session")
                .into_any_element(),
        };

        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .flex()
            .size_full()
            .bg(rgb(0x18181b))
            .font_family(".SystemUIFont")
            .child(self.render_sidebar(cx))
            .child(div().flex_1().h_full().pt(px(28.0)).child(main))
    }
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1200.0), px(800.0)), cx);
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("box".into()),
                        appears_transparent: true,
                        traffic_light_position: Some(gpui::point(px(12.0), px(12.0))),
                    }),
                    ..Default::default()
                },
                |window, cx| {
                    let view = cx.new(Workspace::new);
                    window.focus(&view.focus_handle(cx));
                    view
                },
            )
            .unwrap();
        let _ = window;
        cx.activate(true);
    });
}
