//! Works out what is running in a pane and how to present it.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub icon: &'static str,
    pub badge: Badge,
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

/// Background colour of the badge behind an icon, resolved by the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Red,
    Orange,
    Yellow,
    Green,
    Teal,
    Blue,
    Purple,
    Pink,
    Gray,
}

/// How a program looks in the sidebar. `name` replaces the raw command for
/// apps and REPLs whose command is an abbreviation of what you're "in".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub icon: &'static str,
    pub badge: Badge,
    pub name: Option<&'static str>,
}

pub const DEFAULT_LOOK: Look = Look { icon: DEFAULT_ICON, badge: Badge::Gray, name: None };

pub fn look_for(program: &str) -> Look {
    use Badge::*;
    let (icon, badge, name) = match program {
        // Shells and multiplexers
        "fish" => ("\u{f023a}", Teal, None),
        "nu" => ("\u{e795}", Teal, None),
        "tmux" => ("\u{e94c}", Green, None),
        "zellij" => ("\u{ebc8}", Green, Some("Zellij")),
        // Editors
        "vim" | "vi" => ("\u{e7c5}", Green, Some("Vim")),
        "nvim" => ("\u{e6ae}", Green, Some("Neovim")),
        "hx" | "helix" => ("\u{f0684}", Purple, Some("Helix")),
        "emacs" => ("\u{e632}", Purple, Some("Emacs")),
        "kak" => ("\u{f11e7}", Yellow, Some("Kakoune")),
        "nano" => ("\u{f11e7}", Gray, Some("Nano")),
        "micro" => ("\u{f11e7}", Gray, Some("Micro")),
        "code" => ("\u{e8da}", Blue, Some("VS Code")),
        // Agents
        "opencode" => ("\u{f167a}", Blue, Some("OpenCode")),
        "claude" => ("\u{ec82}", Orange, Some("Claude")),
        "codex" => ("\u{ec81}", Gray, Some("Codex")),
        "aider" | "gemini" | "ollama" => ("\u{f167a}", Blue, None),
        // Git
        "lazygit" | "lg" | "gitui" | "tig" => ("\u{e725}", Green, Some("Git")),
        "git" => ("\u{e702}", Orange, None),
        "gh" => ("\u{f09b}", Gray, None),
        // Ruby
        "ruby" | "irb" | "pry" => ("\u{e739}", Red, Some("Ruby")),
        "bundle" | "gem" | "rake" => ("\u{e739}", Red, None),
        "rails" => ("\u{e73b}", Red, None),
        // JavaScript
        "node" => ("\u{e718}", Green, Some("Node")),
        "npm" | "npx" => ("\u{e71e}", Red, None),
        "pnpm" => ("\u{e865}", Yellow, None),
        "yarn" => ("\u{e6a7}", Blue, None),
        "bun" | "bunx" => ("\u{e76f}", Pink, Some("Bun")),
        "deno" => ("\u{e7c0}", Gray, Some("Deno")),
        "vite" => ("\u{e718}", Purple, None),
        // Other languages
        "python" | "python3" | "ipython" => ("\u{e73c}", Yellow, Some("Python")),
        "uv" | "pip" | "pip3" => ("\u{e73c}", Yellow, None),
        "cargo" | "rustc" | "bacon" => ("\u{e7a8}", Orange, None),
        "go" => ("\u{e627}", Teal, None),
        "dotnet" | "csi" => ("\u{f0aae}", Purple, Some(".NET")),
        "perl" => ("\u{e769}", Blue, Some("Perl")),
        "php" => ("\u{e73d}", Purple, Some("PHP")),
        "composer" => ("\u{e73d}", Purple, None),
        "java" | "jshell" => ("\u{e738}", Red, Some("Java")),
        "gradle" => ("\u{e7f2}", Teal, None),
        "mvn" => ("\u{e82c}", Red, None),
        "kotlin" | "kotlinc" => ("\u{e634}", Purple, Some("Kotlin")),
        "scala" => ("\u{e737}", Red, Some("Scala")),
        "sbt" => ("\u{e737}", Red, None),
        "clj" | "clojure" => ("\u{e768}", Green, Some("Clojure")),
        "lein" => ("\u{e768}", Green, None),
        "iex" => ("\u{e62d}", Purple, Some("Elixir")),
        "elixir" | "mix" => ("\u{e62d}", Purple, None),
        "erl" => ("\u{e7b1}", Red, Some("Erlang")),
        "ghci" => ("\u{e777}", Purple, Some("Haskell")),
        "ghc" | "stack" | "cabal" => ("\u{e777}", Purple, None),
        "swift" => ("\u{e755}", Orange, Some("Swift")),
        "lua" | "luajit" => ("\u{e826}", Blue, Some("Lua")),
        "julia" => ("\u{e624}", Purple, Some("Julia")),
        "R" => ("\u{f07d4}", Blue, Some("R")),
        // Build tools
        "make" | "just" => ("\u{e673}", Gray, None),
        "cmake" => ("\u{e794}", Gray, None),
        "gcc" | "clang" | "cc" => ("\u{e61e}", Blue, None),
        // Infrastructure
        "docker" => ("\u{f308}", Blue, None),
        "lazydocker" => ("\u{f308}", Blue, Some("Docker")),
        "kubectl" => ("\u{f10fe}", Blue, None),
        "k9s" => ("\u{f10fe}", Blue, None),
        "terraform" => ("\u{f1062}", Purple, None),
        "aws" => ("\u{e7ad}", Orange, None),
        // Databases
        "psql" | "pgcli" => ("\u{e76e}", Blue, Some("Postgres")),
        "mysql" => ("\u{e704}", Blue, Some("MySQL")),
        "redis-cli" => ("\u{e76d}", Red, Some("Redis")),
        "sqlite3" => ("\u{e7c4}", Blue, Some("SQLite")),
        "mongosh" => ("\u{e7a4}", Green, Some("MongoDB")),
        // Monitors, pagers and file managers
        "htop" | "btop" | "top" | "btm" => ("\u{f0128}", Teal, None),
        "glow" => ("\u{f05da}", Pink, Some("Glow")),
        "less" | "more" | "man" | "bat" => ("\u{f05da}", Gray, None),
        "yazi" => ("\u{f024b}", Yellow, Some("Yazi")),
        "ranger" => ("\u{f024b}", Yellow, Some("Ranger")),
        "lf" | "nnn" | "broot" => ("\u{f024b}", Yellow, None),
        // Network
        "ssh" | "mosh" => ("\u{e8b1}", Teal, None),
        "curl" | "wget" | "http" | "xh" => ("\u{f01da}", Teal, None),
        p if p.contains("dashboard") => ("\u{f02dc}", Pink, None),
        p if SHELLS.contains(&p) => ("\u{e795}", Gray, None),
        _ => return DEFAULT_LOOK,
    };
    Look { icon, badge, name }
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
        return Presentation { icon: DEFAULT_ICON, badge: Badge::Gray, name: pane.title.to_string(), detail: None };
    };
    let look = look_for(&program);
    let (icon, badge) = (look.icon, look.badge);
    let dir = pane.cwd.map(short_dir);

    match program.as_str() {
        // Agents put their thread title in the pane title, e.g. "OC | Fix the build".
        "opencode" | "claude" | "codex" => {
            let name = pane
                .title
                .split_once(" | ")
                .map(|(_, t)| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| look.name.unwrap_or(&program).to_string());
            Presentation { icon, badge, name, detail: None }
        }
        _ => Presentation { icon, badge, name: look.name.map_or(program, str::to_string), detail: dir },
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
        assert_eq!((lg.name.as_str(), lg.detail.as_deref(), lg.badge), ("Git", Some("dotfiles"), Badge::Green));
        let zsh = p(Some("/bin/zsh"), "zsh: ~/.config", Some("/a/.config"));
        assert_eq!((zsh.name.as_str(), zsh.detail.as_deref()), ("zsh", Some(".config")));
        let oc = p(Some("opencode"), "OC | Zellij session template setup", None);
        assert_eq!((oc.icon, oc.name.as_str(), oc.detail), ("\u{f167a}", "Zellij session template setup", None));
        assert_eq!(p(Some("opencode"), "opencode", None).name, "OpenCode");
        let nvim = p(None, "nvim: main.rs", None);
        assert_eq!((nvim.icon, nvim.name.as_str()), ("\u{e6ae}", "Neovim"));
        assert_eq!(p(Some("hx"), "hx", None).name, "Helix");
        assert_eq!(p(Some("irb"), "irb", None).name, "Ruby");
        assert_eq!(p(Some("curl"), "curl", None).name, "curl");
    }

    #[test]
    fn icons_exist_in_bundled_font() {
        let font = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../app/assets/fonts/SymbolsNerdFontMono-Regular.ttf"))
            .unwrap();
        let src = include_str!("lib.rs");
        let mut checked = 0;
        for chunk in src.split("\"\\u{").skip(1) {
            let hex = &chunk[..chunk.find('}').unwrap()];
            let c = char::from_u32(u32::from_str_radix(hex, 16).unwrap()).unwrap();
            assert!(has_glyph(&font, c), "U+{hex} missing from bundled font");
            checked += 1;
        }
        assert!(checked > 50);
    }

    /// Looks `c` up in the font's format 12 cmap subtable.
    fn has_glyph(font: &[u8], c: char) -> bool {
        let u16_at = |o: usize| u16::from_be_bytes([font[o], font[o + 1]]) as usize;
        let u32_at = |o: usize| u32::from_be_bytes(font[o..o + 4].try_into().unwrap()) as usize;
        let tables = (0..u16_at(4)).map(|i| 12 + i * 16);
        let cmap = tables.into_iter().find(|&t| &font[t..t + 4] == b"cmap").map(|t| u32_at(t + 8)).unwrap();
        for i in 0..u16_at(cmap + 2) {
            let sub = cmap + u32_at(cmap + 4 + i * 8 + 4);
            if u16_at(sub) != 12 {
                continue;
            }
            let c = c as usize;
            return (0..u32_at(sub + 12)).any(|g| {
                let g = sub + 16 + g * 12;
                u32_at(g) <= c && c <= u32_at(g + 4)
            });
        }
        panic!("no format 12 cmap");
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
