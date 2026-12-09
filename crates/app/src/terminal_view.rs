use std::sync::Arc;

use gpui::{
    App, Bounds, Font, FontStyle, FontWeight, Hsla, IntoElement, Pixels, Rgba, SharedString,
    Styled, TextRun, UnderlineStyle, Window, canvas, fill, font, point, px, size,
};
use terminal::{Rgb8, Snapshot, Style, Terminal};

pub const FONT_FAMILY: &str = "Menlo";
pub const FONT_SIZE: f32 = 13.0;
pub const LINE_HEIGHT: f32 = 1.25;

fn color(c: Rgb8) -> Hsla {
    Rgba { r: c.r as f32 / 255.0, g: c.g as f32 / 255.0, b: c.b as f32 / 255.0, a: 1.0 }.into()
}

pub fn cell_size(window: &Window) -> (Pixels, Pixels) {
    let text = window.text_system();
    let font_id = text.resolve_font(&font(FONT_FAMILY));
    let width = text
        .advance(font_id, px(FONT_SIZE), 'm')
        .map(|s| s.width)
        .unwrap_or(px(FONT_SIZE * 0.6));
    (width, px((FONT_SIZE * LINE_HEIGHT).round()))
}

fn run_font(style: &Style) -> Font {
    let mut f = font(FONT_FAMILY);
    if style.bold {
        f.weight = FontWeight::BOLD;
    }
    if style.italic {
        f.style = FontStyle::Italic;
    }
    f
}

/// A canvas that sizes the terminal to fit its bounds and paints its grid.
pub fn terminal_element(term: Arc<Terminal>, focused: bool) -> impl IntoElement {
    canvas(
        move |bounds: Bounds<Pixels>, window: &mut Window, _cx: &mut App| {
            let (cw, lh) = cell_size(window);
            let cols = (bounds.size.width / cw).floor() as usize;
            let rows = (bounds.size.height / lh).floor() as usize;
            term.resize(cols, rows);
            (term.snapshot(), cw, lh)
        },
        move |bounds, (snap, cw, lh): (Snapshot, Pixels, Pixels), window, cx| {
            window.paint_quad(fill(bounds, color(snap.default_bg)));
            let origin = bounds.origin;
            let font_size = px(FONT_SIZE);

            for (row, cells) in snap.cells.iter().enumerate() {
                let y = origin.y + lh * row as f32;
                let mut col = 0;
                while col < cells.len() {
                    let Some(first) = &cells[col] else {
                        col += 1;
                        continue;
                    };
                    // Group a run of same-styled, single-width cells.
                    let start = col;
                    let style = first.style;
                    let mut text = String::new();
                    let mut width = 0;
                    while col < cells.len() {
                        match &cells[col] {
                            Some(c) if c.style == style && (!c.wide || col == start) => {
                                text.push(c.ch);
                                width += if c.wide { 2 } else { 1 };
                                col += if c.wide { 2 } else { 1 };
                                if c.wide {
                                    break;
                                }
                            }
                            _ => break,
                        }
                    }
                    let x = origin.x + cw * start as f32;

                    if style.bg != snap.default_bg {
                        window.paint_quad(fill(
                            Bounds::new(point(x, y), size(cw * width as f32, lh)),
                            color(style.bg),
                        ));
                    }
                    if text.trim().is_empty() {
                        continue;
                    }
                    let fg = color(style.fg);
                    let run = TextRun {
                        len: text.len(),
                        font: run_font(&style),
                        color: fg,
                        background_color: None,
                        underline: style.underline.then(|| UnderlineStyle {
                            thickness: px(1.0),
                            color: Some(fg),
                            wavy: false,
                        }),
                        strikethrough: None,
                    };
                    let line = window.text_system().shape_line(
                        SharedString::from(text),
                        font_size,
                        &[run],
                        Some(cw),
                    );
                    let _ = line.paint(point(x, y), lh, window, cx);
                }
            }

            if let Some((row, col)) = snap.cursor
                && row < snap.rows
                && col < snap.cols
            {
                let pos = point(origin.x + cw * col as f32, origin.y + lh * row as f32);
                let cursor_color = color(Rgb8 { r: 0xd8, g: 0xd8, b: 0xd8 });
                if focused {
                    window.paint_quad(fill(Bounds::new(pos, size(cw, lh)), cursor_color.opacity(0.6)));
                } else {
                    window.paint_quad(
                        gpui::outline(Bounds::new(pos, size(cw, lh)), cursor_color, gpui::BorderStyle::Solid),
                    );
                }
            }
        },
    )
    .size_full()
}
