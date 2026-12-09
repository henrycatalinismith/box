use gpui::Keystroke;

/// Whether `ks` just types text, with no modifiers that change its meaning
/// (Shift is fine). These go through macOS text input instead of being
/// encoded here, so composition and input methods work.
pub fn is_text_input(ks: &Keystroke) -> bool {
    let m = &ks.modifiers;
    if m.control || m.alt || m.platform || m.function {
        return false;
    }
    ks.key_char
        .as_deref()
        .is_some_and(|text| !text.is_empty() && !text.chars().any(char::is_control))
}

/// Translate a gpui keystroke into the bytes a terminal application expects.
pub fn to_bytes(ks: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    let m = &ks.modifiers;
    if m.platform {
        return None;
    }

    let modifier_param = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.control as u8;
    let csi = |final_byte: char| -> Vec<u8> {
        if modifier_param > 1 {
            format!("\x1b[1;{modifier_param}{final_byte}").into_bytes()
        } else if app_cursor {
            format!("\x1bO{final_byte}").into_bytes()
        } else {
            format!("\x1b[{final_byte}").into_bytes()
        }
    };
    let tilde = |n: u8| -> Vec<u8> {
        if modifier_param > 1 {
            format!("\x1b[{n};{modifier_param}~").into_bytes()
        } else {
            format!("\x1b[{n}~").into_bytes()
        }
    };

    let named = match ks.key.as_str() {
        "enter" => Some(if m.alt { b"\x1b\r".to_vec() } else { b"\r".to_vec() }),
        "tab" if m.shift => Some(b"\x1b[Z".to_vec()),
        "tab" => Some(b"\t".to_vec()),
        "backspace" if m.control => Some(vec![0x08]),
        "backspace" if m.alt => Some(b"\x1b\x7f".to_vec()),
        "backspace" => Some(vec![0x7f]),
        "escape" => Some(vec![0x1b]),
        "up" => Some(csi('A')),
        "down" => Some(csi('B')),
        "right" => Some(csi('C')),
        "left" => Some(csi('D')),
        "home" => Some(csi('H')),
        "end" => Some(csi('F')),
        "insert" => Some(tilde(2)),
        "delete" => Some(tilde(3)),
        "pageup" => Some(tilde(5)),
        "pagedown" => Some(tilde(6)),
        "f1" => Some(b"\x1bOP".to_vec()),
        "f2" => Some(b"\x1bOQ".to_vec()),
        "f3" => Some(b"\x1bOR".to_vec()),
        "f4" => Some(b"\x1bOS".to_vec()),
        "f5" => Some(tilde(15)),
        "f6" => Some(tilde(17)),
        "f7" => Some(tilde(18)),
        "f8" => Some(tilde(19)),
        "f9" => Some(tilde(20)),
        "f10" => Some(tilde(21)),
        "f11" => Some(tilde(23)),
        "f12" => Some(tilde(24)),
        _ => None,
    };
    if named.is_some() {
        return named;
    }

    if m.control {
        let key = if ks.key == "space" { " " } else { ks.key.as_str() };
        let mut chars = key.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            let byte = match c.to_ascii_lowercase() {
                c @ 'a'..='z' => Some(c as u8 & 0x1f),
                ' ' | '@' | '2' => Some(0),
                '[' | '3' => Some(0x1b),
                '\\' | '4' => Some(0x1c),
                ']' | '5' => Some(0x1d),
                '^' | '6' => Some(0x1e),
                '_' | '-' | '7' => Some(0x1f),
                '?' | '8' => Some(0x7f),
                _ => None,
            };
            if let Some(b) = byte {
                return Some(if m.alt { vec![0x1b, b] } else { vec![b] });
            }
        }
    }

    // On macOS option produces composed characters in key_char; treat
    // option as meta instead, using the unmodified key.
    if m.alt {
        let base = if ks.key == "space" { " " } else { ks.key.as_str() };
        if base.chars().count() == 1 {
            let mut out = vec![0x1b];
            let c = if m.shift { base.to_uppercase() } else { base.to_string() };
            out.extend_from_slice(c.as_bytes());
            return Some(out);
        }
    }

    if let Some(text) = &ks.key_char {
        return Some(text.as_bytes().to_vec());
    }
    if ks.key == "space" {
        return Some(b" ".to_vec());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A keystroke with key_char filled in the way macOS reports it.
    fn ks(s: &str) -> Keystroke {
        let mut ks = Keystroke::parse(s).unwrap();
        let m = ks.modifiers;
        ks.key_char = match ks.key.as_str() {
            _ if m.control || m.platform => None,
            "space" => Some(" ".into()),
            "enter" => Some("\r".into()),
            "tab" => Some("\t".into()),
            k if k.chars().count() == 1 => {
                Some(if m.shift { k.to_uppercase() } else { k.to_string() })
            }
            _ => None,
        };
        ks
    }

    #[test]
    fn text_input_routing() {
        assert!(is_text_input(&ks("a")));
        assert!(is_text_input(&ks("shift-a")));
        assert!(is_text_input(&ks("space")));
        assert!(!is_text_input(&ks("ctrl-a")));
        assert!(!is_text_input(&ks("alt-a")));
        assert!(!is_text_input(&ks("cmd-a")));
        assert!(!is_text_input(&ks("enter")));
        assert!(!is_text_input(&ks("backspace")));
        assert!(!is_text_input(&ks("up")));
        assert!(!is_text_input(&ks("tab")));
    }
}
