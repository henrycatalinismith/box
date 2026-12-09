//! The user's settings from ~/.config/box/config.kdl, reloaded whenever
//! the file changes.
//!
//! ```kdl
//! font-family "Menlo"
//! font-size 13
//! theme "darkstar"
//! ```

use std::path::PathBuf;
use std::sync::RwLock;
use std::time::SystemTime;

use gpui::SharedString;
use kdl::{KdlDocument, KdlEntry, KdlNode, KdlValue};

use crate::theme::{self, Theme};

#[derive(Clone)]
pub struct Config {
    pub font_family: SharedString,
    pub font_size: f32,
    pub theme: &'static Theme,
}

impl Default for Config {
    fn default() -> Self {
        Self { font_family: "Menlo".into(), font_size: 13.0, theme: &theme::BLACK }
    }
}

static CURRENT: RwLock<Option<Config>> = RwLock::new(None);

pub fn get() -> Config {
    CURRENT.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

pub fn theme() -> &'static Theme {
    get().theme
}

pub fn path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config/box/config.kdl"))
}

/// When the file was last changed, or None if it doesn't exist.
pub fn modified() -> Option<SystemTime> {
    std::fs::metadata(path()?).and_then(|m| m.modified()).ok()
}

/// Read the file and apply it. Missing settings keep their defaults.
pub fn load() {
    let config = match path().map(std::fs::read_to_string) {
        Some(Ok(text)) => parse(&text).unwrap_or_else(|e| {
            eprintln!("couldn't read ~/.config/box/config.kdl: {e}");
            Config::default()
        }),
        _ => Config::default(),
    };
    terminal::set_colors(config.theme.terminal);
    if let Err(e) = zellij::set_theme(config.theme.name) {
        eprintln!("couldn't set the zellij theme: {e}");
    }
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = Some(config);
}

/// Change one setting in the file, keeping the rest of it (comments
/// included) as it was, and apply the result.
pub fn set(key: &str, value: KdlValue) -> Result<(), String> {
    let path = path().ok_or("HOME isn't set")?;
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let out = edit(&text, key, value)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, out).map_err(|e| e.to_string())?;
    load();
    Ok(())
}

fn edit(text: &str, key: &str, value: KdlValue) -> Result<String, String> {
    let mut doc: KdlDocument = text.parse().map_err(|e: kdl::KdlError| e.to_string())?;
    match doc.get_mut(key) {
        Some(node) => {
            node.entries_mut().clear();
            node.push(KdlEntry::new(value));
        }
        None => {
            let mut node = KdlNode::new(key);
            node.push(KdlEntry::new(value));
            node.autoformat();
            doc.nodes_mut().push(node);
        }
    }
    let mut out = doc.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

fn parse(text: &str) -> Result<Config, String> {
    let doc: KdlDocument = text.parse().map_err(|e: kdl::KdlError| e.to_string())?;
    let mut config = Config::default();
    if let Some(v) = doc.get_arg("font-family") {
        config.font_family = v.as_string().ok_or("font-family should be a string")?.to_string().into();
    }
    if let Some(v) = doc.get_arg("font-size") {
        let size = v.as_float().or_else(|| v.as_integer().map(|i| i as f64)).ok_or("font-size should be a number")?;
        config.font_size = size as f32;
    }
    if let Some(v) = doc.get_arg("theme") {
        let name = v.as_string().ok_or("theme should be a string")?;
        config.theme = theme::by_name(name).ok_or_else(|| format!("there's no theme called {name:?}"))?;
    }
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_keep_the_rest_of_the_file() {
        let text = "// mine\nfont-size 13\ntheme \"black\"\n";
        let out = edit(text, "theme", KdlValue::String("darkstar".into())).unwrap();
        assert_eq!(out, "// mine\nfont-size 13\ntheme darkstar\n");
        let out = edit(&out, "font-family", KdlValue::String("SF Mono".into())).unwrap();
        assert_eq!(out, "// mine\nfont-size 13\ntheme darkstar\nfont-family \"SF Mono\"\n");
        assert_eq!(edit("", "font-size", KdlValue::Integer(14)).unwrap(), "font-size 14\n");
    }
}
