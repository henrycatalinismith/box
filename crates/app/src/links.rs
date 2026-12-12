//! Finds URLs and file paths in the terminal grid for Cmd-click.
//!
//! zellij positions every character itself, so the grid has no record of
//! which lines were soft-wrapped. A URL is taken to continue onto the next
//! row when it runs right up to the pane's last column and the next row
//! carries on from the pane's first column.

use std::ops::Range;

use terminal::Snapshot;

use crate::terminal_view::CellRect;

const SCHEMES: &[&str] = &["https://", "http://", "file://", "mailto:"];
/// Most rows one URL is followed across.
const MAX_ROWS: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub target: Target,
    /// The grid cells the link covers: a row and its columns, per row.
    pub spans: Vec<(usize, Range<usize>)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Url(String),
    /// Text that may be a file path, not yet checked to exist, and the
    /// line number written after it, as in `src/main.rs:12:5`.
    Path { path: String, line: Option<u32> },
}

fn is_url_char(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_graphic() && !matches!(c, '"' | '\'' | '<' | '>' | '`' | '{' | '}' | '|' | '\\' | '^')
    } else {
        c.is_alphanumeric()
    }
}

/// The URL under the cell (`col`, `row`) of the pane `rect`, or else the
/// word there as a possible file path.
pub fn link_at(snap: &Snapshot, rect: CellRect, col: usize, row: usize) -> Option<Link> {
    let left = rect.x;
    let right = (rect.x + rect.cols).min(snap.cols);
    let bottom = (rect.y + rect.rows).min(snap.rows);
    if !rect.contains(col, row) || col >= right || row >= bottom || left >= right {
        return None;
    }
    let ch = |r: usize, c: usize| -> char { snap.cells[r][c].as_ref().map_or('\0', |cell| cell.ch) };
    if !is_url_char(ch(row, col)) {
        return None;
    }

    // The run of URL characters on a row around a column.
    let run = |r: usize, c: usize| -> Range<usize> {
        let mut start = c;
        while start > left && is_url_char(ch(r, start - 1)) {
            start -= 1;
        }
        let mut end = c;
        while end < right && is_url_char(ch(r, end)) {
            end += 1;
        }
        start..end
    };

    let mut rows = std::collections::VecDeque::from([(row, run(row, col))]);
    while rows.len() < MAX_ROWS {
        let (r, cols) = rows.front().unwrap();
        if cols.start != left || *r <= rect.y || !is_url_char(ch(r - 1, right - 1)) {
            break;
        }
        let prev = r - 1;
        rows.push_front((prev, run(prev, right - 1)));
    }
    while rows.len() < MAX_ROWS {
        let (r, cols) = rows.back().unwrap();
        if cols.end != right || r + 1 >= bottom || !is_url_char(ch(r + 1, left)) {
            break;
        }
        let next = r + 1;
        rows.push_back((next, run(next, left)));
    }

    let cells: Vec<(usize, usize, char)> =
        rows.iter().flat_map(|(r, cols)| cols.clone().map(move |c| (*r, c))).map(|(r, c)| (r, c, ch(r, c))).collect();
    let chars: Vec<char> = cells.iter().map(|&(_, _, c)| c).collect();
    let clicked = cells.iter().position(|&(r, c, _)| r == row && c == col)?;

    // The last scheme starting at or before the click.
    let scheme_at = |i: usize| SCHEMES.iter().find(|s| chars[i..].iter().take(s.len()).copied().eq(s.chars()));
    let url = (0..=clicked).rev().find(|&i| scheme_at(i).is_some()).and_then(|start| {
        let end = start + trimmed_len(&chars[start..]);
        (end > start + scheme_at(start)?.len() && clicked < end).then_some(start..end)
    });
    let (range, target) = match url {
        Some(range) => {
            let url = chars[range.clone()].iter().collect();
            (range, Target::Url(url))
        }
        None => {
            let start = chars.iter().take_while(|c| matches!(c, '(' | '[' | '<')).count();
            let end = start + trimmed_len(&chars[start..]);
            if clicked < start || clicked >= end {
                return None;
            }
            let (path, line) = split_line(&chars[start..end].iter().collect::<String>());
            if path.is_empty() || path.contains("://") {
                return None;
            }
            (start..end, Target::Path { path, line })
        }
    };

    let mut spans: Vec<(usize, Range<usize>)> = Vec::new();
    for &(r, c, _) in &cells[range] {
        match spans.last_mut() {
            Some((last, cols)) if *last == r && cols.end == c => cols.end = c + 1,
            _ => spans.push((r, c..c + 1)),
        }
    }
    Some(Link { target, spans })
}

/// Splits a line number off the end of a path: `a.rs:12`, `a.rs:12:5` or
/// `a.rs(12,5)`. A column is dropped, since editors disagree on how to
/// take one.
fn split_line(text: &str) -> (String, Option<u32>) {
    let number = |s: &str| (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten();
    if let Some(inner) = text.strip_suffix(')')
        && let Some((path, nums)) = inner.rsplit_once('(')
        && let Some(line) = number(nums.split(',').next().unwrap_or_default())
    {
        return (path.to_string(), Some(line));
    }
    let mut parts: Vec<&str> = text.rsplitn(3, ':').collect();
    parts.reverse();
    match parts.as_slice() {
        [path, line, col] if number(line).is_some() && number(col).is_some() => (path.to_string(), number(line)),
        [rest @ .., line] if number(line).is_some() => (rest.join(":"), number(line)),
        _ => (text.to_string(), None),
    }
}

/// The length of `url` without trailing punctuation that is more likely
/// prose than URL, or closing brackets without an opening one in the URL.
fn trimmed_len(url: &[char]) -> usize {
    let mut len = url.len();
    while let Some(&last) = url[..len].last() {
        let body = &url[..len];
        let count = |ch: char| body.iter().filter(|&&c| c == ch).count();
        let unbalanced = |open: char, close: char| last == close && count(close) > count(open);
        if !(matches!(last, '.' | ',' | ';' | ':' | '!' | '?') || unbalanced('(', ')') || unbalanced('[', ']')) {
            break;
        }
        len -= 1;
    }
    len
}

#[cfg(test)]
mod tests {
    use super::*;
    use terminal::{Cell, Rgb8, Style, Underline};

    fn grid(lines: &[&str]) -> Snapshot {
        let cols = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let black = Rgb8 { r: 0, g: 0, b: 0 };
        let style = Style {
            fg: black,
            bg: black,
            bold: false,
            italic: false,
            underline: Underline::None,
            underline_color: None,
            strikeout: false,
        };
        let cells = lines
            .iter()
            .map(|l| {
                let mut row: Vec<Option<Cell>> =
                    l.chars().map(|ch| Some(Cell { ch, combining: None, style, wide: false })).collect();
                row.resize(cols, Some(Cell { ch: ' ', combining: None, style, wide: false }));
                row
            })
            .collect();
        Snapshot { cols, rows: lines.len(), cells, cursor: None, cursor_color: None, default_bg: black }
    }

    fn whole(s: &Snapshot) -> CellRect {
        CellRect { x: 0, y: 0, cols: s.cols, rows: s.rows }
    }

    fn url(s: &Snapshot, rect: CellRect, col: usize, row: usize) -> Option<String> {
        link_at(s, rect, col, row).and_then(|l| match l.target {
            Target::Url(url) => Some(url),
            Target::Path { .. } => None,
        })
    }

    fn path(s: &Snapshot, col: usize) -> Option<(String, Option<u32>)> {
        link_at(s, whole(s), col, 0).and_then(|l| match l.target {
            Target::Path { path, line } => Some((path, line)),
            Target::Url(_) => None,
        })
    }

    #[test]
    fn finds_paths_and_their_line_numbers() {
        let s = grid(&["at src/main.rs:12:5, (lib.rs:3) and x.rs(7,2)."]);
        assert_eq!(path(&s, 5), Some(("src/main.rs".into(), Some(12))));
        assert_eq!(path(&s, 23), Some(("lib.rs".into(), Some(3))));
        assert_eq!(path(&s, 38), Some(("x.rs".into(), Some(7))));
        assert_eq!(path(&s, 1), Some(("at".into(), None)));
        assert_eq!(path(&s, 2), None);
        let s = grid(&["https://example.com"]);
        assert_eq!(path(&s, 3), None);
    }

    #[test]
    fn finds_a_url_on_one_line() {
        let s = grid(&["see https://example.com/a for more"]);
        assert_eq!(url(&s, whole(&s), 10, 0).as_deref(), Some("https://example.com/a"));
        assert_eq!(url(&s, whole(&s), 1, 0), None);
        assert_eq!(url(&s, whole(&s), 30, 0), None);
    }

    #[test]
    fn trims_prose_punctuation() {
        let s = grid(&["(see https://x.com/foo). and https://en.wikipedia.org/wiki/Rust_(language)."]);
        assert_eq!(url(&s, whole(&s), 10, 0).as_deref(), Some("https://x.com/foo"));
        assert_eq!(url(&s, whole(&s), 40, 0).as_deref(), Some("https://en.wikipedia.org/wiki/Rust_(language)"));
        let s = grid(&["'https://quoted.com/x' <https://angle.com/y>"]);
        assert_eq!(url(&s, whole(&s), 5, 0).as_deref(), Some("https://quoted.com/x"));
        assert_eq!(url(&s, whole(&s), 30, 0).as_deref(), Some("https://angle.com/y"));
    }

    #[test]
    fn follows_a_url_across_wrapped_rows() {
        let s = grid(&["go https://exa", "mple.com/a/b/c", "/d done"]);
        let link = link_at(&s, whole(&s), 5, 0).unwrap();
        assert_eq!(link.target, Target::Url("https://example.com/a/b/c/d".into()));
        assert_eq!(link.spans, vec![(0, 3..14), (1, 0..14), (2, 0..2)]);
        assert_eq!(url(&s, whole(&s), 4, 1).as_deref(), Some("https://example.com/a/b/c/d"));
        assert_eq!(url(&s, whole(&s), 1, 2).as_deref(), Some("https://example.com/a/b/c/d"));
    }

    #[test]
    fn a_url_filling_a_row_exactly_can_still_join_the_next() {
        // The ambiguous case: text that fills the row and a next row that
        // starts with URL characters are taken to be one URL.
        let s = grid(&["https://a.com/", "next line"]);
        assert_eq!(url(&s, whole(&s), 0, 0).as_deref(), Some("https://a.com/next"));
        // A space at the start of the next row keeps them apart.
        let s = grid(&["https://a.com/", " next line"]);
        assert_eq!(url(&s, whole(&s), 0, 0).as_deref(), Some("https://a.com/"));
    }

    #[test]
    fn stays_inside_its_pane() {
        // Two panes side by side: columns 0..10 and 11..20, with a border
        // at column 10.
        let s = grid(&["https://ab│xxxxxxxxx", "cd.com/ ok│yyyyyyyyy"]);
        let left = CellRect { x: 0, y: 0, cols: 10, rows: 2 };
        let right = CellRect { x: 11, y: 0, cols: 9, rows: 2 };
        assert_eq!(url(&s, left, 2, 0).as_deref(), Some("https://abcd.com/"));
        assert_eq!(url(&s, right, 12, 0), None);
        assert_eq!(url(&s, left, 12, 0), None);
    }

    #[test]
    fn needs_a_scheme_and_something_after_it() {
        let s = grid(&["example.com https:// mailto:me@x.org"]);
        assert_eq!(url(&s, whole(&s), 3, 0), None);
        assert_eq!(url(&s, whole(&s), 14, 0), None);
        assert_eq!(url(&s, whole(&s), 25, 0).as_deref(), Some("mailto:me@x.org"));
    }
}
