//! Works out what is running in a pane and how to present it.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub icon: &'static str,
    pub name: String,
    /// Secondary detail shown after the name, e.g. the working directory.
    pub detail: Option<String>,
}

/// What a pane is running, as reported by zellij.
pub struct PaneInfo<'a> {
    pub command: Option<&'a str>,
    pub title: &'a str,
    pub cwd: Option<&'a str>,
}

const SHELLS: &[&str] = &["zsh", "bash", "fish", "sh", "nu", "dash"];

/// The program name in a command line: `"/bin/sh /path/to/script"` is `script`,
/// `"/usr/bin/nvim foo"` is `nvim`.
pub fn program(command: &str) -> Option<String> {
    let mut words = command.split_whitespace();
    let first = basename(words.next()?);
    if matches!(first, "sh" | "bash" | "zsh" | "env" | "node" | "python" | "python3")
        && let Some(arg) = words.find(|w| !w.starts_with('-'))
    {
        return Some(basename(arg).to_string());
    }
    Some(first.to_string())
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Nerd Font glyph for programs with no specific icon.
pub const DEFAULT_ICON: &str = "\u{f0493}";

pub fn icon_for(program: &str) -> &'static str {
    match program {
        "nvim" | "vim" | "vi" | "hx" | "helix" | "nano" | "emacs" | "micro" | "kak" => "\u{f11e7}",
        "opencode" | "claude" | "codex" | "aider" | "gemini" => "\u{f06a9}",
        "lazygit" | "lg" | "git" | "tig" | "gitui" => "\u{e725}",
        "cargo" | "rustc" | "bacon" => "\u{e7a8}",
        "npm" | "pnpm" | "yarn" | "bun" | "deno" | "node" | "vite" => "\u{e718}",
        "python" | "python3" | "ipython" => "\u{e73c}",
        "htop" | "btop" | "top" | "btm" => "\u{f0128}",
        "glow" | "less" | "more" | "man" | "bat" => "\u{f05da}",
        "ssh" | "mosh" => "\u{f059f}",
        "docker" | "lazydocker" => "\u{e7b0}",
        "yazi" | "lf" | "ranger" | "nnn" | "broot" => "\u{f024b}",
        p if p.contains("dashboard") => "\u{f02dc}",
        p if SHELLS.contains(&p) => "\u{e795}",
        _ => DEFAULT_ICON,
    }
}

fn short_dir(cwd: &str) -> String {
    let cwd = cwd.trim_end_matches('/');
    let home = std::env::var("HOME").unwrap_or_default();
    let home = home.trim_end_matches('/');
    if !home.is_empty() {
        if cwd == home {
            return "~".into();
        }
        if let Some(rest) = cwd.strip_prefix(home).and_then(|r| r.strip_prefix('/')) {
            return format!("~/{rest}");
        }
    }
    basename(cwd).to_string()
}

pub fn present(pane: &PaneInfo<'_>) -> Presentation {
    let program = pane.command.and_then(program).or_else(|| {
        // Fall back to the title, which shells commonly set to "prog: detail".
        let head = pane.title.split([':', ' ']).next()?;
        (!head.is_empty()).then(|| head.to_string())
    });
    let Some(program) = program else {
        return Presentation { icon: DEFAULT_ICON, name: pane.title.to_string(), detail: None };
    };
    let icon = icon_for(&program);
    let dir = pane.cwd.map(short_dir);

    match program.as_str() {
        // Agents put their thread title in the pane title, e.g. "OC | Fix the build".
        "opencode" | "claude" | "codex" => {
            let name = pane
                .title
                .split_once(" | ")
                .map(|(_, t)| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .unwrap_or(program.clone());
            Presentation { icon, name, detail: None }
        }
        _ => Presentation { icon, name: program, detail: dir },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(command: Option<&str>, title: &str, cwd: Option<&str>) -> Presentation {
        present(&PaneInfo { command, title, cwd })
    }

    #[test]
    fn programs() {
        assert_eq!(program("/bin/zsh").as_deref(), Some("zsh"));
        assert_eq!(program("/bin/sh /home/x/.local/bin/dashboard-splash").as_deref(), Some("dashboard-splash"));
        assert_eq!(program("lazygit").as_deref(), Some("lazygit"));
    }

    #[test]
    fn presentations() {
        let lg = p(Some("lazygit"), "lg", Some("/a/dotfiles"));
        assert_eq!((lg.name.as_str(), lg.detail.as_deref()), ("lazygit", Some("dotfiles")));
        let zsh = p(Some("/bin/zsh"), "zsh: ~/.config", Some("/a/.config"));
        assert_eq!((zsh.name.as_str(), zsh.detail.as_deref()), ("zsh", Some(".config")));
        let oc = p(Some("opencode"), "OC | Zellij session template setup", None);
        assert_eq!((oc.icon, oc.name.as_str(), oc.detail), ("\u{f06a9}", "Zellij session template setup", None));
        assert_eq!(p(None, "nvim: main.rs", None).icon, "\u{f11e7}");
    }

    #[test]
    fn dirs() {
        let home = std::env::var("HOME").unwrap();
        assert_eq!(short_dir(&home), "~");
        assert_eq!(short_dir(&format!("{home}/dotfiles")), "~/dotfiles");
        assert_eq!(short_dir(&format!("{home}/zellij/crates/")), "~/zellij/crates");
        assert!(!short_dir(&format!("{home}other")).starts_with('~'));
        assert_eq!(short_dir("/tmp/build"), "build");
    }
}
