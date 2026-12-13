//! Window geometry, sidebar width and the debug view, remembered across
//! restarts in ~/Library/Application Support/Box/window.kdl.
//!
//! ```kdl
//! x 120
//! y 80
//! width 1400
//! height 900
//! state "windowed"
//! sidebar-width 240
//! debug-view #true
//! ```

use std::path::PathBuf;

use gpui::{Bounds, Pixels, WindowBounds, point, px, size};
use kdl::{KdlDocument, KdlValue};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowState {
    pub bounds: WindowBounds,
    pub sidebar_width: Option<f32>,
    pub debug_view: bool,
}

fn path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/Box/window.kdl"))
}

pub fn load() -> Option<WindowState> {
    parse(&std::fs::read_to_string(path()?).ok()?)
}

pub fn save(state: WindowState) {
    let Some(path) = path() else { return };
    let result = (|| {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("kdl.tmp");
        std::fs::write(&tmp, serialize(state))?;
        std::fs::rename(&tmp, &path)
    })();
    if let Err(e) = result {
        eprintln!("couldn't save window state: {e}");
    }
}

fn serialize(state: WindowState) -> String {
    let (kind, b) = match state.bounds {
        WindowBounds::Windowed(b) => ("windowed", b),
        WindowBounds::Maximized(b) => ("maximized", b),
        WindowBounds::Fullscreen(b) => ("fullscreen", b),
    };
    let mut out = format!(
        "x {}\ny {}\nwidth {}\nheight {}\nstate \"{kind}\"\n",
        f32::from(b.origin.x).round(),
        f32::from(b.origin.y).round(),
        f32::from(b.size.width).round(),
        f32::from(b.size.height).round(),
    );
    if let Some(w) = state.sidebar_width {
        out.push_str(&format!("sidebar-width {}\n", w.round()));
    }
    if state.debug_view {
        out.push_str("debug-view #true\n");
    }
    out
}

fn number(v: &KdlValue) -> Option<f32> {
    let n = v.as_float().or_else(|| v.as_integer().map(|i| i as f64))?;
    n.is_finite().then_some(n as f32)
}

fn parse(text: &str) -> Option<WindowState> {
    let doc: KdlDocument = text.parse().ok()?;
    let get = |key| doc.get_arg(key).and_then(number);
    let (w, h) = (get("width")?, get("height")?);
    if w < 100.0 || h < 100.0 {
        return None;
    }
    let b = Bounds::new(point(px(get("x")?), px(get("y")?)), size(px(w), px(h)));
    let bounds = match doc.get_arg("state").and_then(|v| v.as_string()) {
        Some("maximized") => WindowBounds::Maximized(b),
        Some("fullscreen") => WindowBounds::Fullscreen(b),
        _ => WindowBounds::Windowed(b),
    };
    let debug_view = doc.get_arg("debug-view").and_then(|v| v.as_bool()).unwrap_or(false);
    Some(WindowState { bounds, sidebar_width: get("sidebar-width"), debug_view })
}

/// Whether enough of `b` is on one of `displays` to grab the title bar.
pub fn visible_on(b: Bounds<Pixels>, displays: &[Bounds<Pixels>]) -> bool {
    displays.iter().any(|d| {
        let i = d.intersect(&b);
        f32::from(i.size.width) >= 100.0 && f32::from(i.size.height) >= 40.0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let b = Bounds::new(point(px(120.0), px(80.0)), size(px(1400.0), px(900.0)));
        for bounds in [WindowBounds::Windowed(b), WindowBounds::Maximized(b), WindowBounds::Fullscreen(b)] {
            let state = WindowState { bounds, sidebar_width: Some(300.0), debug_view: true };
            assert_eq!(parse(&serialize(state)), Some(state));
        }
        let state = WindowState { bounds: WindowBounds::Windowed(b), sidebar_width: None, debug_view: false };
        assert_eq!(parse(&serialize(state)), Some(state));
    }

    #[test]
    fn rejects_junk() {
        assert_eq!(parse("width 10\nheight 10\nx 0\ny 0"), None);
        assert_eq!(parse("nonsense {"), None);
    }

    #[test]
    fn offscreen_windows_are_noticed() {
        let screen = Bounds::new(point(px(0.0), px(0.0)), size(px(1440.0), px(900.0)));
        let on = Bounds::new(point(px(100.0), px(100.0)), size(px(800.0), px(600.0)));
        let off = Bounds::new(point(px(3000.0), px(100.0)), size(px(800.0), px(600.0)));
        assert!(visible_on(on, &[screen]));
        assert!(!visible_on(off, &[screen]));
    }
}
