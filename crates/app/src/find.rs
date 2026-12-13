//! The find bar: a native search field over the focused pane that drives
//! zellij's own scrollback search, so matches are highlighted by zellij
//! across the pane's whole scrollback.
//!
//! Box's zellij config (see `zellij::config_text`) binds the keys used
//! here. The bar enters zellij's EnterSearch mode with the CLI, then
//! drives everything else with keystrokes written to Box's zellij client:
//! Ctrl-E goes back from Search to EnterSearch, NUL clears the search
//! term, Enter goes to Search mode, w/c/o toggle wrap, case and whole
//! words (zellij resets them whenever the term changes), n/p move between
//! matches and Ctrl-C scrolls back down and returns to locked mode.

use std::sync::Arc;

use gpui::Keystroke;
use terminal::Terminal;

use crate::commands::{self, CommandId};

pub struct Find {
    /// Tells this bar apart from one opened later, when zellij replies.
    pub id: u64,
    /// Box's client for the session being searched, which keystrokes for
    /// zellij are written to.
    pub term: Arc<Terminal>,
    pub session: String,
    /// The pane being searched, to close the bar if focus moves away.
    pub pane: Option<u64>,
    pub query: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    /// Whether the whole query is selected, so typing replaces it.
    pub all_selected: bool,
    /// Whether zellij has switched to EnterSearch, so keystrokes can go.
    pub ready: bool,
    /// Whether zellij is in Search mode, having had a term sent.
    in_search: bool,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Handled,
    /// The query or options changed, so search again.
    Changed,
    Older,
    Newer,
    Close,
    /// A command other than the find bar's own, for the app to run.
    Command(CommandId),
}

impl Find {
    pub fn new(term: Arc<Terminal>, session: String, pane: Option<u64>) -> Self {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        Self {
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            term,
            session,
            pane,
            query: String::new(),
            case_sensitive: false,
            whole_word: false,
            all_selected: false,
            ready: false,
            in_search: false,
        }
    }

    pub fn on_key_down(&mut self, ks: &Keystroke) -> Outcome {
        let m = &ks.modifiers;
        let all_selected = std::mem::take(&mut self.all_selected);
        let plain = !m.platform && !m.control && !m.alt;
        match ks.key.as_str() {
            "escape" => Outcome::Close,
            "enter" if plain && m.shift => Outcome::Newer,
            "enter" if plain => Outcome::Older,
            "a" if m.platform && !m.control && !m.alt && !m.shift => {
                self.all_selected = !self.query.is_empty();
                Outcome::Handled
            }
            "backspace" if all_selected || m.platform => self.set_query(String::new()),
            "backspace" if m.alt => {
                let q = self.query.trim_end_matches(|c: char| !c.is_alphanumeric());
                let q = q.trim_end_matches(char::is_alphanumeric).to_string();
                self.set_query(q)
            }
            "backspace" => {
                let mut q = self.query.clone();
                q.pop();
                self.set_query(q)
            }
            "c" if m.alt && m.platform => {
                self.case_sensitive = !self.case_sensitive;
                Outcome::Changed
            }
            "w" if m.alt && m.platform => {
                self.whole_word = !self.whole_word;
                Outcome::Changed
            }
            _ if m.platform || m.control => match commands::for_keystroke(ks) {
                Some(CommandId::Find) => {
                    self.all_selected = !self.query.is_empty();
                    Outcome::Handled
                }
                Some(CommandId::FindNext) => Outcome::Older,
                Some(CommandId::FindPrevious) => Outcome::Newer,
                Some(id) => Outcome::Command(id),
                None => Outcome::Handled,
            },
            _ => match &ks.key_char {
                Some(text) if !text.chars().any(char::is_control) => {
                    let q = if all_selected { text.clone() } else { format!("{}{text}", self.query) };
                    self.set_query(q)
                }
                _ => Outcome::Handled,
            },
        }
    }

    /// Add pasted text to the query, as one line.
    pub fn paste(&mut self, text: &str) -> Outcome {
        let text: String = text.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).collect();
        let q = if std::mem::take(&mut self.all_selected) { text } else { format!("{}{text}", self.query) };
        self.set_query(q)
    }

    fn set_query(&mut self, query: String) -> Outcome {
        if query == self.query {
            return Outcome::Handled;
        }
        self.query = query;
        Outcome::Changed
    }

    /// Search again for the whole query from the bottom of the pane.
    pub fn search(&mut self) {
        if self.ready {
            let bytes = search_bytes(&self.query, self.case_sensitive, self.whole_word, self.in_search);
            self.term.write(&bytes);
            self.in_search = true;
        }
    }

    /// Move to the next match up (older) or down (newer).
    pub fn step(&mut self, older: bool) {
        if !self.ready {
            return;
        }
        if !self.in_search {
            self.search();
        } else {
            self.term.write(if older { b"p" } else { b"n" });
        }
    }

    /// Leave zellij's search, back at the bottom of the pane.
    pub fn close(&self) {
        if self.ready {
            self.term.write(CLOSE);
        }
    }
}

/// Ctrl-C, bound in Box's zellij config to scroll to the bottom and lock.
pub const CLOSE: &[u8] = b"\x03";

/// The keystrokes that replace zellij's search term with `query`, set the
/// options and jump to the nearest match above.
fn search_bytes(query: &str, case_sensitive: bool, whole_word: bool, in_search: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    if in_search {
        bytes.push(0x05);
    }
    bytes.push(0);
    bytes.extend(query.chars().filter(|c| !c.is_control()).collect::<String>().bytes());
    bytes.extend(b"\rw");
    if !case_sensitive {
        bytes.push(b'c');
    }
    if whole_word {
        bytes.push(b'o');
    }
    bytes.push(b'p');
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_bytes_reset_the_term_and_reapply_options() {
        assert_eq!(search_bytes("ab", false, false, false), b"\0ab\rwcp");
        assert_eq!(search_bytes("ab", true, true, true), b"\x05\0ab\rwop");
        assert_eq!(search_bytes("a\nb", true, false, false), b"\0ab\rwp");
    }
}
