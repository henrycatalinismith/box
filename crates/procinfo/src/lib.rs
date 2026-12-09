//! Works out what is running in a pane and how to present it.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub icon: &'static str,
    pub name: String,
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

pub fn icon_for(program: &str) -> &'static str {
    match program {
        "nvim" | "vim" | "vi" | "hx" | "helix" | "nano" | "emacs" | "micro" | "kak" => "📝",
        "opencode" | "claude" | "codex" | "aider" | "gemini" => "🤖",
        "lazygit" | "lg" | "git" | "tig" | "gitui" => "🌿",
        "cargo" | "rustc" | "bacon" => "🦀",
        "npm" | "pnpm" | "yarn" | "bun" | "deno" | "node" | "vite" => "📦",
        "python" | "python3" | "ipython" => "🐍",
        "htop" | "btop" | "top" | "btm" => "📊",
        "glow" | "less" | "more" | "man" | "bat" => "📖",
        "ssh" | "mosh" => "🌐",
        "docker" | "lazydocker" => "🐳",
        "yazi" | "lf" | "ranger" | "nnn" | "broot" => "📁",
        p if p.contains("dashboard") => "🏠",
        p if SHELLS.contains(&p) => "🐚",
        _ => "⚙️",
    }
}

fn short_dir(cwd: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    if !home.is_empty() && cwd == home {
        return "~".into();
    }
    basename(cwd.trim_end_matches('/')).to_string()
}

pub fn present(pane: &PaneInfo<'_>) -> Presentation {
    let program = pane.command.and_then(program).or_else(|| {
        // Fall back to the title, which shells commonly set to "prog: detail".
        let head = pane.title.split([':', ' ']).next()?;
        (!head.is_empty()).then(|| head.to_string())
    });
    let Some(program) = program else {
        return Presentation { icon: "⚙️", name: pane.title.to_string() };
    };
    let icon = icon_for(&program);
    let dir = pane.cwd.map(short_dir);

    let name = match program.as_str() {
        // Agents put their thread title in the pane title, e.g. "OC | Fix the build".
        "opencode" | "claude" | "codex" => pane
            .title
            .split_once(" | ")
            .map(|(_, t)| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or(program.clone()),
        p if SHELLS.contains(&p) => dir.unwrap_or(program.clone()),
        _ => match dir {
            Some(dir) => format!("{program} · {dir}"),
            None => program.clone(),
        },
    };
    Presentation { icon, name }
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
        assert_eq!(p(Some("lazygit"), "lg", Some("/a/dotfiles")).name, "lazygit · dotfiles");
        assert_eq!(p(Some("/bin/zsh"), "zsh: ~/.config", Some("/a/.config")).name, ".config");
        let oc = p(Some("opencode"), "OC | Zellij session template setup", None);
        assert_eq!((oc.icon, oc.name.as_str()), ("🤖", "Zellij session template setup"));
        assert_eq!(p(None, "nvim: main.rs", None).icon, "📝");
    }
}
