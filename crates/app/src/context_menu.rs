//! Right-click menus for the sidebar and pane title.

use std::rc::Rc;

use gpui::{AnyElement, MouseButton, Pixels, Point, SharedString, anchored, deferred, div, prelude::*, px, rgb};


#[derive(Clone, Debug)]
pub enum MenuAction {
    NewTab(String),
    NewSession,
    RenameSession(String),
    CloseSession(String),
    SaveRemoteHost(String),
    RenameTab { session: String, tab_id: u64 },
    CloseTab { session: String, tab_id: u64 },
    ToggleSuspended { session: String, tab_id: u64 },
    RenamePane,
    ClosePane,
}

pub struct ContextMenu {
    pub position: Point<Pixels>,
    pub items: Vec<(&'static str, MenuAction)>,
}

/// The menu at its position over a full-window backdrop. `on_pick` gets the
/// chosen action, or `None` when the menu is dismissed.
pub fn render(
    menu: &ContextMenu,
    on_pick: impl Fn(Option<MenuAction>, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let on_pick = Rc::new(on_pick);
    let mut list = div()
        .id("context-menu")
        .min_w(px(180.0))
        .p_1()
        .flex()
        .flex_col()
        .bg(rgb(crate::config::theme().panel_bg))
        .border_1()
        .border_color(rgb(crate::config::theme().panel_border))
        .rounded_lg()
        .shadow_lg()
        .text_sm()
        .text_color(rgb(crate::config::theme().tab_text_bright))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
    for (i, (label, action)) in menu.items.iter().enumerate() {
        let (pick, action) = (on_pick.clone(), action.clone());
        list = list.child(
            div()
                .id(SharedString::from(format!("context-menu-{i}")))
                .px_3()
                .py_1()
                .rounded_md()
                .hover(|d| d.bg(rgb(crate::config::theme().panel_selected_bg)))
                .child(*label)
                .on_click(move |_, window, cx| pick(Some(action.clone()), window, cx)),
        );
    }
    let (left, right) = (on_pick.clone(), on_pick);
    deferred(
        div()
            .id("context-menu-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| left(None, window, cx))
            .on_mouse_down(MouseButton::Right, move |_, window, cx| right(None, window, cx))
            .child(anchored().position(menu.position).snap_to_window().child(list)),
    )
    .with_priority(1)
    .into_any_element()
}
