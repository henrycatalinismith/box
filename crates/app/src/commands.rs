//! The app's commands, their keyboard shortcuts and fuzzy matching for the
//! command palette.

use gpui::Keystroke;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandId {
    NewTab,
    NewSession,
    NewRemoteSession,
    SaveRemoteHost,
    CloseSession,
    DetachSession,
    DeleteSession,
    Paste,
    ClearScreen,
    ResetTerminal,
    Find,
    FindNext,
    FindPrevious,
    CloseTab,
    ToggleSuspended,
    SplitRight,
    SplitLeft,
    SplitDown,
    SplitUp,
    ToggleZoom,
    FocusLeft,
    FocusRight,
    FocusUp,
    FocusDown,
    NextTab,
    PreviousTab,
    RenameSession,
    RenameTab,
    RenamePane,
    ToggleSidebar,
    ToggleActivity,
    ToggleDebugView,
    ToggleAnnounceOutput,
    CommandPalette,
    Settings,
    IncreaseFontSize,
    DecreaseFontSize,
    ResetFontSize,
    Restart,
    CopyVersionInfo,
}

#[derive(Clone, Copy, Debug)]
pub struct Shortcut {
    pub key: &'static str,
    pub cmd: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

const fn cmd(key: &'static str) -> Shortcut {
    Shortcut { key, cmd: true, shift: false, ctrl: false, alt: false }
}

const fn cmd_shift(key: &'static str) -> Shortcut {
    Shortcut { key, cmd: true, shift: true, ctrl: false, alt: false }
}

const fn cmd_alt(key: &'static str) -> Shortcut {
    Shortcut { key, cmd: true, shift: false, ctrl: false, alt: true }
}

const fn ctrl(key: &'static str) -> Shortcut {
    Shortcut { key, cmd: false, shift: false, ctrl: true, alt: false }
}

const fn ctrl_shift(key: &'static str) -> Shortcut {
    Shortcut { key, cmd: false, shift: true, ctrl: true, alt: false }
}

impl Shortcut {
    pub fn matches(&self, ks: &Keystroke) -> bool {
        let m = &ks.modifiers;
        // macOS reports ⌘⇧] as "}" with shift cleared.
        let (key, shift) = match ks.key.as_str() {
            "}" => ("]", true),
            "{" => ("[", true),
            k => (k, m.shift),
        };
        key.eq_ignore_ascii_case(self.key)
            && m.platform == self.cmd
            && shift == self.shift
            && m.control == self.ctrl
            && m.alt == self.alt
    }

    /// macOS-style label, e.g. "⌃⇧⇥" or "⌘⇧→".
    pub fn label(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push('⌃');
        }
        if self.alt {
            s.push('⌥');
        }
        if self.shift {
            s.push('⇧');
        }
        if self.cmd {
            s.push('⌘');
        }
        match self.key {
            "tab" => s.push('⇥'),
            "enter" => s.push('↩'),
            "left" => s.push('←'),
            "right" => s.push('→'),
            "up" => s.push('↑'),
            "down" => s.push('↓'),
            "=" => s.push('+'),
            "-" => s.push('−'),
            k => s.push_str(&k.to_uppercase()),
        }
        s
    }
}

pub struct Command {
    pub id: CommandId,
    pub name: &'static str,
    pub shortcut: Option<Shortcut>,
    /// A second shortcut that also triggers the command but isn't displayed.
    pub alt: Option<Shortcut>,
}

pub const COMMANDS: &[Command] = &[
    Command { id: CommandId::NewTab, name: "New Tab", shortcut: Some(cmd("t")), alt: None },
    Command { id: CommandId::NewSession, name: "New Session", shortcut: Some(cmd("n")), alt: None },
    Command { id: CommandId::NewRemoteSession, name: "New Remote Session", shortcut: None, alt: None },
    Command { id: CommandId::SaveRemoteHost, name: "Save Remote Host", shortcut: None, alt: None },
    // Closes the focused pane, and the tab with it if that was its last pane.
    Command { id: CommandId::CloseTab, name: "Close Tab", shortcut: Some(cmd("w")), alt: None },
    Command { id: CommandId::ToggleSuspended, name: "Run or Suspend Commands", shortcut: None, alt: None },
    Command { id: CommandId::CloseSession, name: "Close Session", shortcut: None, alt: None },
    // Remote sessions are detached (left running on the host) or deleted.
    Command { id: CommandId::DetachSession, name: "Detach Session", shortcut: None, alt: None },
    Command { id: CommandId::DeleteSession, name: "Delete Session", shortcut: None, alt: None },
    Command { id: CommandId::Paste, name: "Paste", shortcut: Some(cmd("v")), alt: None },
    Command { id: CommandId::ClearScreen, name: "Clear Terminal", shortcut: Some(cmd("k")), alt: None },
    Command { id: CommandId::ResetTerminal, name: "Reset Terminal", shortcut: None, alt: None },
    Command { id: CommandId::Find, name: "Find in Pane", shortcut: Some(cmd("f")), alt: None },
    Command { id: CommandId::FindNext, name: "Find Next", shortcut: Some(cmd("g")), alt: None },
    Command { id: CommandId::FindPrevious, name: "Find Previous", shortcut: Some(cmd_shift("g")), alt: None },
    Command { id: CommandId::SplitRight, name: "Split Pane Right", shortcut: Some(cmd_shift("right")), alt: None },
    Command { id: CommandId::SplitLeft, name: "Split Pane Left", shortcut: Some(cmd_shift("left")), alt: None },
    Command { id: CommandId::SplitDown, name: "Split Pane Down", shortcut: Some(cmd_shift("down")), alt: None },
    Command { id: CommandId::SplitUp, name: "Split Pane Up", shortcut: Some(cmd_shift("up")), alt: None },
    // Named for what it does now; see Command::name_when.
    Command { id: CommandId::ToggleZoom, name: "Zoom Pane", shortcut: Some(cmd_shift("enter")), alt: None },
    Command { id: CommandId::FocusLeft, name: "Focus Pane Left", shortcut: Some(cmd_alt("left")), alt: None },
    Command { id: CommandId::FocusRight, name: "Focus Pane Right", shortcut: Some(cmd_alt("right")), alt: None },
    Command { id: CommandId::FocusUp, name: "Focus Pane Up", shortcut: Some(cmd_alt("up")), alt: None },
    Command { id: CommandId::FocusDown, name: "Focus Pane Down", shortcut: Some(cmd_alt("down")), alt: None },
    Command { id: CommandId::NextTab, name: "Next Tab", shortcut: Some(ctrl("tab")), alt: Some(cmd_shift("]")) },
    Command { id: CommandId::PreviousTab, name: "Previous Tab", shortcut: Some(ctrl_shift("tab")), alt: Some(cmd_shift("[")) },
    Command { id: CommandId::RenameSession, name: "Rename Session", shortcut: None, alt: None },
    Command { id: CommandId::RenameTab, name: "Rename Tab", shortcut: None, alt: None },
    Command { id: CommandId::RenamePane, name: "Rename Pane", shortcut: None, alt: None },
    // Named for what it does now; see Command::name_when.
    Command { id: CommandId::ToggleSidebar, name: "Hide Sidebar", shortcut: Some(cmd("/")), alt: None },
    Command { id: CommandId::ToggleActivity, name: "Toggle Activity View", shortcut: Some(cmd(".")), alt: None },
    // Named for what it does now; see Command::name_when.
    Command { id: CommandId::ToggleDebugView, name: "Enable Debug View", shortcut: Some(cmd_shift("d")), alt: None },
    // Reads new output in the focused pane aloud while VoiceOver is on.
    Command { id: CommandId::ToggleAnnounceOutput, name: "Announce Output", shortcut: None, alt: None },
    Command { id: CommandId::CommandPalette, name: "Command Palette", shortcut: Some(cmd_shift("p")), alt: None },
    Command { id: CommandId::Settings, name: "Settings", shortcut: Some(cmd(",")), alt: None },
    // Per tab, as an offset from the font-size setting.
    Command { id: CommandId::IncreaseFontSize, name: "Increase Font Size", shortcut: Some(cmd("=")), alt: Some(cmd_shift("=")) },
    Command { id: CommandId::DecreaseFontSize, name: "Decrease Font Size", shortcut: Some(cmd("-")), alt: None },
    Command { id: CommandId::ResetFontSize, name: "Reset Font Size", shortcut: Some(cmd("0")), alt: None },
    Command { id: CommandId::Restart, name: "Restart Box", shortcut: None, alt: None },
    Command { id: CommandId::CopyVersionInfo, name: "Copy Version Info", shortcut: None, alt: None },
];

impl Command {
    /// The name shown in the palette, which for a toggle depends on the
    /// current state.
    pub fn name_when(&self, sidebar_visible: bool, pane_zoomed: bool, debug_view: bool) -> &'static str {
        match self.id {
            CommandId::ToggleSidebar if !sidebar_visible => "Show Sidebar",
            CommandId::ToggleZoom if pane_zoomed => "Restore Pane",
            CommandId::ToggleDebugView if debug_view => "Disable Debug View",
            _ => self.name,
        }
    }
}

pub fn for_keystroke(ks: &Keystroke) -> Option<CommandId> {
    COMMANDS
        .iter()
        .find(|c| c.shortcut.into_iter().chain(c.alt).any(|s| s.matches(ks)))
        .map(|c| c.id)
}

/// The tab ⌘1 to ⌘9 jumps to, counting from 1 in sidebar order.
pub fn tab_number(ks: &Keystroke) -> Option<usize> {
    let m = &ks.modifiers;
    if !m.platform || m.shift || m.alt || m.control {
        return None;
    }
    match ks.key.parse::<usize>() {
        Ok(n @ 1..=9) => Some(n),
        _ => None,
    }
}

/// Score `name` against `query`: every query character must appear in
/// order (ignoring case). Matches at word starts and runs of consecutive
/// matches score higher; gaps between matches score lower.
pub fn score(query: &str, name: &str) -> Option<i32> {
    let query: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
    if query.is_empty() {
        return Some(0);
    }
    let name: Vec<char> = name.chars().flat_map(char::to_lowercase).collect();
    let mut score = 0;
    let mut qi = 0;
    let mut last: Option<usize> = None;
    for (i, &c) in name.iter().enumerate() {
        if qi == query.len() {
            break;
        }
        if c != query[qi] {
            continue;
        }
        let word_start = i == 0 || !name[i - 1].is_alphanumeric();
        score += if word_start { 10 } else { 1 };
        match last {
            Some(l) if l + 1 == i => score += 5,
            Some(l) => score -= (i - l - 1).min(5) as i32,
            None => {}
        }
        last = Some(i);
        qi += 1;
    }
    (qi == query.len()).then_some(score)
}

/// Byte ranges of `name` matched by `query`, picked the same way as in
/// `score`, with adjacent matches merged into one range.
pub fn match_ranges(query: &str, name: &str) -> Vec<std::ops::Range<usize>> {
    let query: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut qi = 0;
    for (i, c) in name.char_indices() {
        if qi == query.len() {
            break;
        }
        let lower: Vec<char> = c.to_lowercase().collect();
        if !query[qi..].starts_with(&lower) {
            continue;
        }
        qi += lower.len();
        let end = i + c.len_utf8();
        match ranges.last_mut() {
            Some(r) if r.end == i => r.end = end,
            _ => ranges.push(i..end),
        }
    }
    if qi == query.len() { ranges } else { Vec::new() }
}

/// Which font size commands would change anything, for the palette to
/// leave out the rest.
#[derive(Clone, Copy, Debug, Default)]
pub struct FontSizeChanges {
    pub increase: bool,
    pub decrease: bool,
    pub reset: bool,
}

impl FontSizeChanges {
    pub const ALL: Self = Self { increase: true, decrease: true, reset: true };

    fn allows(&self, id: CommandId) -> bool {
        match id {
            CommandId::IncreaseFontSize => self.increase,
            CommandId::DecreaseFontSize => self.decrease,
            CommandId::ResetFontSize => self.reset,
            _ => true,
        }
    }
}

/// Palette commands matching `query`, best first. Ties keep table order.
/// Save Remote Host, Detach Session and Delete Session are only offered
/// when the active session is remote, and Close Session when it isn't;
/// Find Next and Find Previous only work from the find bar, and font size
/// commands are left out when they wouldn't change the size.
pub fn filter(query: &str, sidebar_visible: bool, pane_zoomed: bool, debug_view: bool, remote: bool, font: FontSizeChanges) -> Vec<&'static Command> {
    let mut matches: Vec<(i32, &Command)> = COMMANDS
        .iter()
        .filter(|c| !matches!(c.id, CommandId::CommandPalette | CommandId::FindNext | CommandId::FindPrevious))
        .filter(|c| match c.id {
            CommandId::SaveRemoteHost | CommandId::DetachSession | CommandId::DeleteSession => remote,
            CommandId::CloseSession => !remote,
            _ => true,
        })
        .filter(|c| font.allows(c.id))
        .filter_map(|c| Some((score(query, c.name_when(sidebar_visible, pane_zoomed, debug_view))?, c)))
        .collect();
    matches.sort_by_key(|(s, _)| -s);
    matches.into_iter().map(|(_, c)| c).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmd_digits_pick_tabs() {
        let ks = |s: &str| Keystroke::parse(s.to_string().leak()).unwrap();
        assert_eq!(tab_number(&ks("cmd-1")), Some(1));
        assert_eq!(tab_number(&ks("cmd-9")), Some(9));
        assert_eq!(tab_number(&ks("cmd-0")), None);
        assert_eq!(tab_number(&ks("cmd-shift-1")), None);
        assert_eq!(tab_number(&ks("1")), None);
        for n in 1..=9 {
            assert_eq!(for_keystroke(&ks(&format!("cmd-{n}"))), None);
        }
    }

    fn names(query: &str) -> Vec<&'static str> {
        filter(query, true, false, false, true, FontSizeChanges::ALL).iter().map(|c| c.name).collect()
    }

    #[test]
    fn sidebar_toggle_is_named_for_what_it_does() {
        assert_eq!(names("sidebar"), vec!["Hide Sidebar"]);
        let hidden: Vec<_> = filter("sidebar", false, false, false, true, FontSizeChanges::ALL).iter().map(|c| c.name_when(false, false, false)).collect();
        assert_eq!(hidden, vec!["Show Sidebar"]);
        assert!(filter("show", true, false, false, true, FontSizeChanges::ALL).iter().all(|c| c.id != CommandId::ToggleSidebar));
    }

    #[test]
    fn zoom_toggle_is_named_for_what_it_does() {
        assert_eq!(names("zoom pane")[0], "Zoom Pane");
        let zoomed: Vec<_> = filter("restore pane", true, true, false, true, FontSizeChanges::ALL).iter().map(|c| c.name_when(true, true, false)).collect();
        assert_eq!(zoomed[0], "Restore Pane");
        assert_eq!(for_keystroke(&Keystroke::parse("cmd-shift-enter").unwrap()), Some(CommandId::ToggleZoom));
        assert_eq!(cmd_shift("enter").label(), "⇧⌘↩");
    }

    #[test]
    fn debug_view_toggle_is_named_for_what_it_does() {
        assert_eq!(names("debug view"), vec!["Enable Debug View"]);
        let on: Vec<_> = filter("debug view", true, false, true, true, FontSizeChanges::ALL).iter().map(|c| c.name_when(true, false, true)).collect();
        assert_eq!(on, vec!["Disable Debug View"]);
        assert_eq!(for_keystroke(&Keystroke::parse("cmd-shift-d").unwrap()), Some(CommandId::ToggleDebugView));
    }

    #[test]
    fn save_remote_host_needs_a_remote_session() {
        assert!(filter("save remote host", true, false, false, false, FontSizeChanges::ALL).iter().all(|c| c.id != CommandId::SaveRemoteHost));
        assert_eq!(names("save remote host")[0], "Save Remote Host");
    }

    #[test]
    fn remote_sessions_detach_or_delete_instead_of_close() {
        let ids = |remote| filter("session", true, false, false, remote, FontSizeChanges::ALL).iter().map(|c| c.id).collect::<Vec<_>>();
        let local = ids(false);
        assert!(local.contains(&CommandId::CloseSession));
        assert!(!local.contains(&CommandId::DetachSession) && !local.contains(&CommandId::DeleteSession));
        let remote = ids(true);
        assert!(!remote.contains(&CommandId::CloseSession));
        assert!(remote.contains(&CommandId::DetachSession) && remote.contains(&CommandId::DeleteSession));
    }

    #[test]
    fn empty_query_lists_everything_but_the_palette_and_find_steps() {
        // With a remote session, Close Session is left out too.
        assert_eq!(names("").len(), COMMANDS.len() - 4);
        assert_eq!(names("")[0], "New Tab");
    }

    #[test]
    fn match_ranges_cover_matched_characters() {
        assert_eq!(match_ranges("sr", "Split Pane Right"), vec![0..1, 11..12]);
        assert_eq!(match_ranges("split", "Split Pane Right"), vec![0..5]);
        assert_eq!(match_ranges("", "Split Pane Right"), Vec::<std::ops::Range<usize>>::new());
        assert_eq!(match_ranges("xyz", "Split Pane Right"), Vec::<std::ops::Range<usize>>::new());
    }

    #[test]
    fn subsequence_matching() {
        assert!(names("sr").contains(&"Split Pane Right"));
        assert!(names("xyz").is_empty());
        assert_eq!(names("close tab"), vec!["Close Tab"]);
        assert_eq!(names("restart"), vec!["Restart Box"]);
    }

    #[test]
    fn word_starts_rank_first() {
        assert_eq!(names("spr")[0], "Split Pane Right");
        assert_eq!(names("nt")[0], "New Tab");
        assert_eq!(names("pt")[0], "Previous Tab");
        assert_eq!(names("ns")[0], "New Session");
    }

    #[test]
    fn cmd_shift_brackets_cycle_tabs() {
        for (k, id) in [
            ("cmd-shift-]", CommandId::NextTab),
            ("cmd-}", CommandId::NextTab),
            ("cmd-shift-[", CommandId::PreviousTab),
            ("cmd-{", CommandId::PreviousTab),
        ] {
            assert_eq!(for_keystroke(&Keystroke::parse(k).unwrap()), Some(id), "{k}");
        }
    }

    #[test]
    fn cmd_alt_arrows_move_focus() {
        for (k, id) in [
            ("cmd-alt-left", CommandId::FocusLeft),
            ("cmd-alt-right", CommandId::FocusRight),
            ("cmd-alt-up", CommandId::FocusUp),
            ("cmd-alt-down", CommandId::FocusDown),
            ("cmd-shift-left", CommandId::SplitLeft),
        ] {
            assert_eq!(for_keystroke(&Keystroke::parse(k).unwrap()), Some(id), "{k}");
        }
    }

    #[test]
    fn cmd_k_clears_screen() {
        assert_eq!(for_keystroke(&Keystroke::parse("cmd-k").unwrap()), Some(CommandId::ClearScreen));
    }

    #[test]
    fn labels() {
        assert_eq!(cmd("t").label(), "⌘T");
        assert_eq!(cmd_shift("right").label(), "⇧⌘→");
        assert_eq!(ctrl_shift("tab").label(), "⌃⇧⇥");
        assert_eq!(cmd("/").label(), "⌘/");
        assert_eq!(cmd(".").label(), "⌘.");
        assert_eq!(cmd_alt("left").label(), "⌥⌘←");
        assert_eq!(cmd("=").label(), "⌘+");
        assert_eq!(cmd("-").label(), "⌘−");
    }

    #[test]
    fn font_size_commands() {
        assert_eq!(names("font size"), vec!["Increase Font Size", "Decrease Font Size", "Reset Font Size"]);
        let unchanged = FontSizeChanges { increase: true, decrease: true, reset: false };
        let at_max = FontSizeChanges { increase: false, decrease: true, reset: true };
        let names_with = |font| filter("font size", true, false, false, true, font).iter().map(|c| c.name).collect::<Vec<_>>();
        assert_eq!(names_with(unchanged), vec!["Increase Font Size", "Decrease Font Size"]);
        assert_eq!(names_with(at_max), vec!["Decrease Font Size", "Reset Font Size"]);
        for (k, id) in [
            ("cmd-=", CommandId::IncreaseFontSize),
            ("cmd-shift-=", CommandId::IncreaseFontSize),
            ("cmd--", CommandId::DecreaseFontSize),
            ("cmd-0", CommandId::ResetFontSize),
        ] {
            assert_eq!(for_keystroke(&Keystroke::parse(k).unwrap()), Some(id), "{k}");
        }
    }
}
