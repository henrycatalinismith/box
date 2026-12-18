//! Finding new output in a pane for screen readers to announce.
//!
//! Box's terminal shows zellij, which redraws the screen rather than
//! streaming the shell's output, so new output is found by comparing a
//! pane's lines with what they were when output was last announced.

use std::time::{Duration, Instant};

/// How long output must stop for before it's announced.
pub const QUIET: Duration = Duration::from_millis(200);
/// The longest output is held back while it keeps coming.
pub const MAX_WAIT: Duration = Duration::from_millis(1500);
/// Announcements longer than this are cut short.
const MAX_CHARS: usize = 2000;

/// A pane's text: one string per row, trailing spaces trimmed, and the
/// row the cursor is on, if it's in the pane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screen {
    pub lines: Vec<String>,
    pub cursor_row: Option<usize>,
}

/// How far `cur` has scrolled up from `prev`, and the rows of `cur` that
/// are new: scrolled in, or changed in place. The cursor's row (in either
/// screen) is left out, so typing at a prompt isn't read back.
pub fn changed_rows(prev: &Screen, cur: &Screen) -> (usize, Vec<usize>) {
    let n = cur.lines.len();
    if prev.lines.len() != n {
        return (0, Vec::new());
    }
    // The line being typed at can be read once it's been added to, but
    // not for what was already typed on it.
    let same = |shift: usize, i: usize| {
        let Some(old) = prev.lines.get(i + shift) else { return false };
        let new = &cur.lines[i];
        old == new || prev.cursor_row == Some(i + shift) && !old.trim().is_empty() && new.starts_with(old.as_str())
    };
    let mut best: Option<(usize, Vec<usize>)> = None;
    for shift in 0..n {
        let mut kept = 0;
        let mut rows = Vec::new();
        for i in 0..n {
            if cur.cursor_row == Some(i) || cur.lines[i].is_empty() {
                continue;
            }
            if same(shift, i) {
                kept += 1;
            } else {
                rows.push(i);
            }
        }
        // A scroll only counts if some text actually moved with it.
        if shift > 0 && kept == 0 {
            continue;
        }
        if best.as_ref().is_none_or(|(_, b)| rows.len() < b.len()) {
            best = Some((shift, rows));
        }
    }
    best.unwrap_or_default()
}

/// The new text in `cur`, one line per new row.
pub fn new_output(prev: &Screen, cur: &Screen) -> String {
    text_of(cur, &changed_rows(prev, cur).1)
}

fn text_of(cur: &Screen, rows: &[usize]) -> String {
    let mut text = String::new();
    for &i in rows {
        let line = cur.lines[i].trim();
        if line.is_empty() || !line.chars().any(char::is_alphanumeric) && line.chars().count() < 2 {
            continue;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(line);
    }
    if text.chars().count() > MAX_CHARS {
        text = text.chars().take(MAX_CHARS).collect();
    }
    text
}

/// Batches a pane's output into announcements.
#[derive(Default)]
pub struct Announcer {
    /// Which pane `base` is for; a different key starts over silently.
    key: Option<(String, usize, usize, usize, usize)>,
    /// The screen as of the last announcement (or as typed since).
    base: Option<Screen>,
    /// When unannounced output started and last arrived.
    pending: Option<(Instant, Instant)>,
    /// The rows last announced, if they were rewritten in place.
    last_rows: Vec<usize>,
}

impl Announcer {
    /// Notes the pane's screen after a redraw. `key` names the pane and
    /// its place; when it changes, the screen is taken as already read.
    pub fn observe(&mut self, key: (String, usize, usize, usize, usize), screen: Screen, now: Instant) {
        if self.key.as_ref() != Some(&key) {
            self.reset();
            self.key = Some(key);
            self.base = Some(screen);
            return;
        }
        let Some(base) = &self.base else {
            self.base = Some(screen);
            return;
        };
        if changed_rows(base, &screen).1.is_empty() {
            // Only the cursor's line changed (typing): nothing to read,
            // but the line is now known, so it isn't read after Enter.
            if self.pending.is_none() {
                self.base = Some(screen);
            }
            return;
        }
        self.pending = Some(match self.pending {
            Some((start, _)) => (start, now),
            None => (now, now),
        });
    }

    /// When `take` should next be called, if output is waiting.
    pub fn due(&self) -> Option<Instant> {
        let (start, last) = self.pending?;
        Some((last + QUIET).min(start + MAX_WAIT))
    }

    /// The announcement for output that's waited long enough, given the
    /// pane's screen now.
    pub fn take(&mut self, screen: Screen, now: Instant) -> Option<String> {
        if self.due().is_none_or(|due| now < due) {
            return None;
        }
        self.pending = None;
        let (shift, rows) = self.base.as_ref().map(|b| changed_rows(b, &screen)).unwrap_or_default();
        let text = text_of(&screen, &rows);
        self.base = Some(screen);
        // A progress bar or spinner rewriting the same lines in place is
        // read once, until something else is output.
        let in_place = shift == 0 && !rows.is_empty() && rows.iter().all(|r| self.last_rows.contains(r));
        // Zellij doesn't pass on the alternate screen, so a pane redrawn
        // almost entirely in place is taken to be a full-screen program
        // (vim, htop, less) rather than output.
        let full_screen = shift == 0 && rows.len() >= 8 && rows.len() * 4 >= self.base.as_ref().map_or(0, |b| b.lines.len()) * 3;
        if shift > 0 {
            self.last_rows.clear();
        } else if !rows.is_empty() {
            self.last_rows = rows;
        }
        if text.is_empty() || in_place || full_screen {
            return None;
        }
        Some(text)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(lines: &[&str], cursor_row: Option<usize>) -> Screen {
        Screen { lines: lines.iter().map(|s| s.to_string()).collect(), cursor_row }
    }

    #[test]
    fn output_below_the_prompt_is_new() {
        let prev = screen(&["$ ls", "", "", ""], Some(0));
        let cur = screen(&["$ ls", "a.txt", "b.txt", "$"], Some(3));
        assert_eq!(new_output(&prev, &cur), "a.txt\nb.txt");
    }

    #[test]
    fn the_cursor_line_is_not_read() {
        let prev = screen(&["$ ", ""], Some(0));
        let cur = screen(&["$ ech", ""], Some(0));
        assert!(changed_rows(&prev, &cur).1.is_empty());
    }

    #[test]
    fn scrolled_lines_are_not_read_again() {
        let prev = screen(&["one", "two", "three", "$ cmd"], Some(3));
        let cur = screen(&["three", "$ cmd", "four", "$"], Some(3));
        assert_eq!(new_output(&prev, &cur), "four");
    }

    #[test]
    fn output_where_the_cursor_was_is_read() {
        let prev = screen(&["$ ls", "", "", ""], Some(1));
        let cur = screen(&["$ ls", "a.txt", "b.txt", "$"], Some(3));
        assert_eq!(new_output(&prev, &cur), "a.txt\nb.txt");
    }

    #[test]
    fn the_rest_of_a_typed_command_is_not_read() {
        let prev = screen(&["$ l", "", ""], Some(0));
        let cur = screen(&["$ ls", "a.txt", "$"], Some(2));
        assert_eq!(new_output(&prev, &cur), "a.txt");
    }

    #[test]
    fn clearing_says_nothing() {
        let prev = screen(&["one", "two", "$ clear"], Some(2));
        let cur = screen(&["$", "", ""], Some(0));
        assert_eq!(new_output(&prev, &cur), "");
    }

    #[test]
    fn lines_rewritten_in_place_are_read() {
        let prev = screen(&["status: old", "$"], Some(1));
        let cur = screen(&["status: new", "$"], Some(1));
        assert_eq!(new_output(&prev, &cur), "status: new");
    }

    fn key() -> (String, usize, usize, usize, usize) {
        ("s".into(), 1, 0, 0, 4)
    }

    #[test]
    fn output_is_batched_until_quiet() {
        let t0 = Instant::now();
        let mut a = Announcer::default();
        a.observe(key(), screen(&["$ ", "", "", ""], Some(0)), t0);
        a.observe(key(), screen(&["$ ls", "", "", ""], Some(0)), t0);
        assert_eq!(a.due(), None);
        let s1 = screen(&["$ ls", "a", "", ""], Some(2));
        a.observe(key(), s1.clone(), t0);
        let t1 = t0 + Duration::from_millis(100);
        let s2 = screen(&["$ ls", "a", "b", "$"], Some(3));
        a.observe(key(), s2.clone(), t1);
        assert_eq!(a.take(s2.clone(), t1), None);
        assert_eq!(a.take(s2, t1 + QUIET).as_deref(), Some("a\nb"));
        assert_eq!(a.due(), None);
    }

    #[test]
    fn repeated_rewrites_are_announced_once() {
        let t = Instant::now();
        let mut a = Announcer::default();
        let spin = |c: &str| screen(&[&format!("working {c}"), "$"], Some(1));
        a.observe(key(), spin("0"), t);
        a.observe(key(), spin("1"), t);
        assert_eq!(a.take(spin("1"), t + MAX_WAIT).as_deref(), Some("working 1"));
        for c in ["2", "3", "4"] {
            a.observe(key(), spin(c), t);
            assert_eq!(a.take(spin(c), t + MAX_WAIT), None);
        }
    }

    #[test]
    fn full_screen_redraws_are_not_read() {
        let t = Instant::now();
        let mut a = Announcer::default();
        let old: Vec<String> = (0..10).map(|i| format!("old {i}")).collect();
        let new: Vec<String> = (0..10).map(|i| format!("vim {i}")).collect();
        let s = |l: &Vec<String>| Screen { lines: l.clone(), cursor_row: Some(0) };
        a.observe(key(), s(&old), t);
        a.observe(key(), s(&new), t);
        assert_eq!(a.take(s(&new), t + MAX_WAIT), None);
    }

    #[test]
    fn switching_panes_reads_nothing() {
        let t = Instant::now();
        let mut a = Announcer::default();
        a.observe(key(), screen(&["x", "$"], Some(1)), t);
        let other = ("s".into(), 2, 0, 0, 4);
        a.observe(other, screen(&["y", "$"], Some(1)), t);
        assert_eq!(a.due(), None);
    }
}
