//! Encodes mouse events as the escape sequences terminal programs expect.

use terminal::{MouseMode, MouseReport};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

impl Button {
    fn code(self) -> u8 {
        match self {
            Button::Left => 0,
            Button::Middle => 1,
            Button::Right => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Press(Button),
    Release(Button),
    /// Movement, with the button held down if any.
    Move(Option<Button>),
    ScrollUp,
    ScrollDown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

/// Bytes reporting `event` at the 0-based cell (`col`, `row`), or `None`
/// if the program hasn't asked for this kind of event.
pub fn encode(event: Event, col: usize, row: usize, mods: Mods, mode: MouseMode) -> Option<Vec<u8>> {
    let report = mode.report?;
    let wanted = match event {
        Event::Move(Some(_)) => report != MouseReport::Click,
        Event::Move(None) => report == MouseReport::Motion,
        _ => true,
    };
    if !wanted {
        return None;
    }

    let mut code = match event {
        Event::Press(b) => b.code(),
        // Legacy encodings can't say which button was released.
        Event::Release(b) => if mode.sgr { b.code() } else { 3 },
        Event::Move(b) => 32 + b.map_or(3, Button::code),
        Event::ScrollUp => 64,
        Event::ScrollDown => 65,
    };
    if mods.shift {
        code += 4;
    }
    if mods.alt {
        code += 8;
    }
    if mods.ctrl {
        code += 16;
    }
    let (x, y) = (col + 1, row + 1);

    if mode.sgr {
        let suffix = if matches!(event, Event::Release(_)) { 'm' } else { 'M' };
        return Some(format!("\x1b[<{code};{x};{y}{suffix}").into_bytes());
    }

    let mut out = b"\x1b[M".to_vec();
    for value in [code as usize, x, y] {
        let v = 32 + value;
        if mode.utf8 {
            out.extend(char::from_u32(v as u32)?.to_string().as_bytes());
        } else if v <= 255 {
            out.push(v as u8);
        } else {
            // Out of range for the default encoding.
            return None;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SGR: MouseMode = MouseMode { report: Some(MouseReport::Drag), sgr: true, utf8: false };
    const LEGACY: MouseMode = MouseMode { report: Some(MouseReport::Click), sgr: false, utf8: false };

    fn s(bytes: Option<Vec<u8>>) -> Option<String> {
        bytes.map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    #[test]
    fn sgr() {
        let m = Mods::default();
        assert_eq!(s(encode(Event::Press(Button::Left), 0, 0, m, SGR)).as_deref(), Some("\x1b[<0;1;1M"));
        assert_eq!(s(encode(Event::Release(Button::Right), 9, 4, m, SGR)).as_deref(), Some("\x1b[<2;10;5m"));
        assert_eq!(s(encode(Event::ScrollUp, 2, 3, m, SGR)).as_deref(), Some("\x1b[<64;3;4M"));
        assert_eq!(s(encode(Event::ScrollDown, 2, 3, m, SGR)).as_deref(), Some("\x1b[<65;3;4M"));
        assert_eq!(s(encode(Event::Move(Some(Button::Left)), 5, 5, m, SGR)).as_deref(), Some("\x1b[<32;6;6M"));
    }

    #[test]
    fn modifiers() {
        let m = Mods { shift: true, alt: false, ctrl: true };
        assert_eq!(s(encode(Event::Press(Button::Left), 0, 0, m, SGR)).as_deref(), Some("\x1b[<20;1;1M"));
    }

    #[test]
    fn filtering_by_mode() {
        let m = Mods::default();
        assert_eq!(encode(Event::Move(None), 0, 0, m, SGR), None);
        assert_eq!(encode(Event::Move(Some(Button::Left)), 0, 0, m, LEGACY), None);
        let off = MouseMode::default();
        assert_eq!(encode(Event::Press(Button::Left), 0, 0, m, off), None);
        let motion = MouseMode { report: Some(MouseReport::Motion), ..SGR };
        assert_eq!(s(encode(Event::Move(None), 0, 0, m, motion)).as_deref(), Some("\x1b[<35;1;1M"));
    }

    #[test]
    fn legacy() {
        let m = Mods::default();
        assert_eq!(encode(Event::Press(Button::Left), 0, 0, m, LEGACY), Some(b"\x1b[M\x20\x21\x21".to_vec()));
        assert_eq!(encode(Event::Release(Button::Left), 0, 0, m, LEGACY), Some(b"\x1b[M\x23\x21\x21".to_vec()));
        assert_eq!(encode(Event::Press(Button::Left), 300, 0, m, LEGACY), None);
    }
}
