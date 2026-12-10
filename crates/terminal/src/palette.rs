use std::sync::RwLock;

use alacritty_terminal::vte::ansi::Rgb;

/// The default foreground, background and 16 ANSI colours, which programs
/// get unless they set their own with OSC 4/10/11.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub foreground: u32,
    pub background: u32,
    pub ansi: [u32; 16],
}

static COLORS: RwLock<Colors> = RwLock::new(Colors {
    foreground: 0xd8d8d8,
    background: 0x18181b,
    ansi: [
        0x1d1f21, 0xcc6666, 0xb5bd68, 0xf0c674, 0x81a2be, 0xb294bb, 0x8abeb7, 0xc5c8c6, 0x666666, 0xd54e53, 0xb9ca4a,
        0xe7c547, 0x7aa6da, 0xc397d8, 0x70c0b1, 0xeaeaea,
    ],
});

/// Replace the default colours for every terminal.
pub fn set_colors(colors: Colors) {
    *COLORS.write().unwrap_or_else(|e| e.into_inner()) = colors;
}

fn rgb(c: u32) -> Rgb {
    Rgb { r: (c >> 16) as u8, g: (c >> 8) as u8, b: c as u8 }
}

/// The current default colours. Read once and use `Colors::color` when
/// looking up many colours, rather than locking for each.
pub fn defaults() -> Colors {
    *COLORS.read().unwrap_or_else(|e| e.into_inner())
}

/// Default colour for an xterm-style colour index.
pub fn default_color(index: usize) -> Rgb {
    defaults().color(index)
}

impl Colors {
    /// Colour for an xterm-style colour index, including alacritty's named
    /// colours (256 = foreground, 257 = background, 258 = cursor, 259.. = dim).
    pub fn color(&self, index: usize) -> Rgb {
        match index {
            0..=15 => rgb(self.ansi[index]),
            16..=231 => {
                let i = index - 16;
                let level = |v: usize| if v == 0 { 0 } else { (v * 40 + 55) as u8 };
                Rgb { r: level(i / 36), g: level((i / 6) % 6), b: level(i % 6) }
            }
            232..=255 => {
                let v = (8 + (index - 232) * 10) as u8;
                Rgb { r: v, g: v, b: v }
            }
            257 => rgb(self.background),
            259..=266 => {
                let c = self.color(index - 259);
                Rgb { r: c.r / 3 * 2, g: c.g / 3 * 2, b: c.b / 3 * 2 }
            }
            _ => rgb(self.foreground),
        }
    }
}
