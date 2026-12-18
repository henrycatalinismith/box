//! The About Box window, opened from the app menu.

use std::sync::Arc;

use gpui::{
    App, Bounds, ClipboardItem, Context, FocusHandle, Focusable, Image, ImageFormat, KeyDownEvent, Role, TitlebarOptions,
    Window, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, img, prelude::*, px, rgb, size,
};

const ICON: &[u8] = include_bytes!("../../../assets/about-icon.png");

pub struct AboutWindow {
    focus: FocusHandle,
    icon: Arc<Image>,
    /// `None` until `zellij --version` has run.
    zellij: Option<Option<String>>,
    copied: bool,
}

impl Focusable for AboutWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

thread_local! {
    static OPEN: std::cell::RefCell<Option<WindowHandle<AboutWindow>>> = const { std::cell::RefCell::new(None) };
}

/// Opens the About window, or brings the open one to the front.
pub fn open(cx: &mut App) {
    if let Some(handle) = OPEN.with_borrow(|h| *h)
        && handle.update(cx, |_, window, _| window.activate_window()).is_ok()
    {
        return;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(300.0), px(300.0)), cx))),
        titlebar: Some(TitlebarOptions { title: Some("About Box".into()), appears_transparent: true, ..Default::default() }),
        is_resizable: false,
        is_minimizable: false,
        kind: WindowKind::Normal,
        ..Default::default()
    };
    let handle = cx.open_window(options, |window, cx| {
        cx.new(|cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            cx.spawn(async move |this, cx| {
                let version = cx.background_executor().spawn(async { zellij_version() }).await;
                let _ = this.update(cx, |this: &mut AboutWindow, cx| {
                    this.zellij = Some(version);
                    cx.notify();
                });
            })
            .detach();
            AboutWindow { focus, icon: Arc::new(Image::from_bytes(ImageFormat::Png, ICON.to_vec())), zellij: None, copied: false }
        })
    });
    cx.spawn(async move |_| {
        if let Ok(handle) = handle.await {
            OPEN.with_borrow_mut(|h| *h = Some(handle));
        }
    })
    .detach();
}

fn version_info(zellij: Option<&str>) -> String {
    format!(
        "Box {} ({})\nzellij {}",
        env!("CARGO_PKG_VERSION"),
        env!("BOX_COMMIT"),
        zellij.unwrap_or("not found")
    )
}

/// Copies the version info to the clipboard, for the command palette.
pub fn copy_version_info(cx: &mut App) {
    cx.spawn(async move |cx| {
        let zellij = cx.background_executor().spawn(async { zellij_version() }).await;
        let _ = cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(version_info(zellij.as_deref()))));
    })
    .detach();
}

fn zellij_version() -> Option<String> {
    let out = std::process::Command::new(zellij::binary()).arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    Some(text.trim().trim_start_matches("zellij").trim().to_string()).filter(|s| !s.is_empty())
}

impl Render for AboutWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = crate::config::theme();
        let version = format!("Version {} ({})", env!("CARGO_PKG_VERSION"), env!("BOX_COMMIT"));
        let zellij = match &self.zellij {
            None => "zellij …".to_string(),
            Some(v) => format!("zellij {}", v.as_deref().unwrap_or("not found")),
        };
        div()
            .id("about")
            .role(Role::Group)
            .aria_label("About Box")
            .track_focus(&self.focus)
            .on_key_down(|e: &KeyDownEvent, window, _| {
                let k = &e.keystroke;
                if k.key == "escape" || (k.modifiers.platform && k.key == "w") {
                    window.remove_window();
                }
            })
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_1()
            .bg(rgb(theme.window_bg))
            .font_family(".SystemUIFont")
            .text_sm()
            .text_color(rgb(theme.muted_text))
            .child(img(self.icon.clone()).size(px(96.0)).mb_2())
            .child(div().text_lg().font_weight(gpui::FontWeight::BOLD).text_color(rgb(theme.tab_text_bright)).child(gpui::text!(id = "about-name", "Box")))
            .child(gpui::text!(id = "about-version", version))
            .child(gpui::text!(id = "about-zellij", zellij))
            .child(
                div()
                    .id("copy-version-info")
                    .role(Role::Button)
                    .aria_label(if self.copied { "Copied" } else { "Copy Version Info" })
                    .mt_3()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(theme.panel_border))
                    .bg(rgb(theme.panel_bg))
                    .text_color(rgb(theme.tab_text_bright))
                    .hover(|d| d.bg(rgb(theme.panel_selected_bg)))
                    .child(if self.copied { "Copied" } else { "Copy Version Info" })
                    .on_click(cx.listener(|this, _, _, cx| {
                        let Some(zellij) = &this.zellij else { return };
                        cx.write_to_clipboard(ClipboardItem::new_string(version_info(zellij.as_deref())));
                        this.copied = true;
                        cx.notify();
                    })),
            )
    }
}
