//! Draws box-drawing (U+2500–257F), block element (U+2580–259F) and
//! Powerline (U+E0B0–E0BF) characters as shapes instead of font glyphs.
//!
//! Font glyphs for these rarely fill the cell exactly once the line height
//! is taller than the font's own, so pane borders and TUI frames show gaps
//! between rows and misaligned joins. Drawing them from the cell geometry
//! makes adjacent cells meet seamlessly.

use gpui::{Bounds, Hsla, PathBuilder, Pixels, Window, fill, point, px, size};

/// Line weight in each direction.
#[derive(Clone, Copy, PartialEq, Eq)]
enum W {
    None,
    Light,
    Heavy,
    Double,
}

use W::{Double as D, Heavy as H, Light as L, None as N};

/// (up, right, down, left) for box-drawing characters drawn as lines.
fn lines(c: char) -> Option<[W; 4]> {
    Some(match c {
        '─' | '┄' | '┈' | '╌' => [N, L, N, L],
        '━' | '┅' | '┉' | '╍' => [N, H, N, H],
        '│' | '┆' | '┊' | '╎' => [L, N, L, N],
        '┃' | '┇' | '┋' | '╏' => [H, N, H, N],
        '┌' => [N, L, L, N],
        '┍' => [N, H, L, N],
        '┎' => [N, L, H, N],
        '┏' => [N, H, H, N],
        '┐' => [N, N, L, L],
        '┑' => [N, N, L, H],
        '┒' => [N, N, H, L],
        '┓' => [N, N, H, H],
        '└' => [L, L, N, N],
        '┕' => [L, H, N, N],
        '┖' => [H, L, N, N],
        '┗' => [H, H, N, N],
        '┘' => [L, N, N, L],
        '┙' => [L, N, N, H],
        '┚' => [H, N, N, L],
        '┛' => [H, N, N, H],
        '├' => [L, L, L, N],
        '┝' => [L, H, L, N],
        '┞' => [H, L, L, N],
        '┟' => [L, L, H, N],
        '┠' => [H, L, H, N],
        '┡' => [H, H, L, N],
        '┢' => [L, H, H, N],
        '┣' => [H, H, H, N],
        '┤' => [L, N, L, L],
        '┥' => [L, N, L, H],
        '┦' => [H, N, L, L],
        '┧' => [L, N, H, L],
        '┨' => [H, N, H, L],
        '┩' => [H, N, L, H],
        '┪' => [L, N, H, H],
        '┫' => [H, N, H, H],
        '┬' => [N, L, L, L],
        '┭' => [N, L, L, H],
        '┮' => [N, H, L, L],
        '┯' => [N, H, L, H],
        '┰' => [N, L, H, L],
        '┱' => [N, L, H, H],
        '┲' => [N, H, H, L],
        '┳' => [N, H, H, H],
        '┴' => [L, L, N, L],
        '┵' => [L, L, N, H],
        '┶' => [L, H, N, L],
        '┷' => [L, H, N, H],
        '┸' => [H, L, N, L],
        '┹' => [H, L, N, H],
        '┺' => [H, H, N, L],
        '┻' => [H, H, N, H],
        '┼' => [L, L, L, L],
        '┽' => [L, L, L, H],
        '┾' => [L, H, L, L],
        '┿' => [L, H, L, H],
        '╀' => [H, L, L, L],
        '╁' => [L, L, H, L],
        '╂' => [H, L, H, L],
        '╃' => [H, L, L, H],
        '╄' => [H, H, L, L],
        '╅' => [L, L, H, H],
        '╆' => [L, H, H, L],
        '╇' => [H, H, L, H],
        '╈' => [L, H, H, H],
        '╉' => [H, L, H, H],
        '╊' => [H, H, H, L],
        '╋' => [H, H, H, H],
        '═' => [N, D, N, D],
        '║' => [D, N, D, N],
        '╒' => [N, D, L, N],
        '╓' => [N, L, D, N],
        '╔' => [N, D, D, N],
        '╕' => [N, N, L, D],
        '╖' => [N, N, D, L],
        '╗' => [N, N, D, D],
        '╘' => [L, D, N, N],
        '╙' => [D, L, N, N],
        '╚' => [D, D, N, N],
        '╛' => [L, N, N, D],
        '╜' => [D, N, N, L],
        '╝' => [D, N, N, D],
        '╞' => [L, D, L, N],
        '╟' => [D, L, D, N],
        '╠' => [D, D, D, N],
        '╡' => [L, N, L, D],
        '╢' => [D, N, D, L],
        '╣' => [D, N, D, D],
        '╤' => [N, D, L, D],
        '╥' => [N, L, D, L],
        '╦' => [N, D, D, D],
        '╧' => [L, D, N, D],
        '╨' => [D, L, N, L],
        '╩' => [D, D, N, D],
        '╪' => [L, D, L, D],
        '╫' => [D, L, D, L],
        '╬' => [D, D, D, D],
        '╴' => [N, N, N, L],
        '╵' => [L, N, N, N],
        '╶' => [N, L, N, N],
        '╷' => [N, N, L, N],
        '╸' => [N, N, N, H],
        '╹' => [H, N, N, N],
        '╺' => [N, H, N, N],
        '╻' => [N, N, H, N],
        '╼' => [N, H, N, L],
        '╽' => [L, N, H, N],
        '╾' => [N, L, N, H],
        '╿' => [H, N, L, N],
        _ => return None,
    })
}

/// Rectangles (x0, y0, x1, y1) as fractions of the cell, plus an alpha,
/// for block elements.
fn blocks(c: char) -> Option<(&'static [(f32, f32, f32, f32)], f32)> {
    const E: f32 = 1.0 / 8.0;
    Some(match c {
        '▀' => (&[(0.0, 0.0, 1.0, 0.5)], 1.0),
        '▁' => (&[(0.0, 1.0 - E, 1.0, 1.0)], 1.0),
        '▂' => (&[(0.0, 1.0 - 2.0 * E, 1.0, 1.0)], 1.0),
        '▃' => (&[(0.0, 1.0 - 3.0 * E, 1.0, 1.0)], 1.0),
        '▄' => (&[(0.0, 0.5, 1.0, 1.0)], 1.0),
        '▅' => (&[(0.0, 1.0 - 5.0 * E, 1.0, 1.0)], 1.0),
        '▆' => (&[(0.0, 1.0 - 6.0 * E, 1.0, 1.0)], 1.0),
        '▇' => (&[(0.0, 1.0 - 7.0 * E, 1.0, 1.0)], 1.0),
        '█' => (&[(0.0, 0.0, 1.0, 1.0)], 1.0),
        '▉' => (&[(0.0, 0.0, 7.0 * E, 1.0)], 1.0),
        '▊' => (&[(0.0, 0.0, 6.0 * E, 1.0)], 1.0),
        '▋' => (&[(0.0, 0.0, 5.0 * E, 1.0)], 1.0),
        '▌' => (&[(0.0, 0.0, 0.5, 1.0)], 1.0),
        '▍' => (&[(0.0, 0.0, 3.0 * E, 1.0)], 1.0),
        '▎' => (&[(0.0, 0.0, 2.0 * E, 1.0)], 1.0),
        '▏' => (&[(0.0, 0.0, E, 1.0)], 1.0),
        '▐' => (&[(0.5, 0.0, 1.0, 1.0)], 1.0),
        '░' => (&[(0.0, 0.0, 1.0, 1.0)], 0.25),
        '▒' => (&[(0.0, 0.0, 1.0, 1.0)], 0.5),
        '▓' => (&[(0.0, 0.0, 1.0, 1.0)], 0.75),
        '▔' => (&[(0.0, 0.0, 1.0, E)], 1.0),
        '▕' => (&[(1.0 - E, 0.0, 1.0, 1.0)], 1.0),
        '▖' => (&[(0.0, 0.5, 0.5, 1.0)], 1.0),
        '▗' => (&[(0.5, 0.5, 1.0, 1.0)], 1.0),
        '▘' => (&[(0.0, 0.0, 0.5, 0.5)], 1.0),
        '▙' => (&[(0.0, 0.0, 0.5, 1.0), (0.5, 0.5, 1.0, 1.0)], 1.0),
        '▚' => (&[(0.0, 0.0, 0.5, 0.5), (0.5, 0.5, 1.0, 1.0)], 1.0),
        '▛' => (&[(0.0, 0.0, 1.0, 0.5), (0.0, 0.5, 0.5, 1.0)], 1.0),
        '▜' => (&[(0.0, 0.0, 1.0, 0.5), (0.5, 0.5, 1.0, 1.0)], 1.0),
        '▝' => (&[(0.5, 0.0, 1.0, 0.5)], 1.0),
        '▞' => (&[(0.5, 0.0, 1.0, 0.5), (0.0, 0.5, 0.5, 1.0)], 1.0),
        '▟' => (&[(0.5, 0.0, 1.0, 0.5), (0.0, 0.5, 1.0, 1.0)], 1.0),
        _ => return None,
    })
}

/// Horizontal and vertical directions (+1 right/down, -1 left/up) of the
/// rounded corners.
fn arc(c: char) -> Option<(f32, f32)> {
    Some(match c {
        '╭' => (1.0, 1.0),
        '╮' => (-1.0, 1.0),
        '╯' => (-1.0, -1.0),
        '╰' => (1.0, -1.0),
        _ => return None,
    })
}

/// Powerline (U+E0B0–E0BF) shapes.
#[derive(Clone, Copy)]
enum Powerline {
    /// A polygon with corners as fractions of the cell, filled or as an
    /// open stroke.
    Polygon(&'static [(f32, f32)], bool),
    /// A half-ellipse with its flat side on the left (false) or right
    /// (true) edge of the cell, filled or as an outline.
    HalfCircle(bool, bool),
}

fn powerline(c: char) -> Option<Powerline> {
    use Powerline::{HalfCircle, Polygon};
    Some(match c {
        '\u{E0B0}' => Polygon(&[(0.0, 0.0), (1.0, 0.5), (0.0, 1.0)], true),
        '\u{E0B1}' => Polygon(&[(0.0, 0.0), (1.0, 0.5), (0.0, 1.0)], false),
        '\u{E0B2}' => Polygon(&[(1.0, 0.0), (0.0, 0.5), (1.0, 1.0)], true),
        '\u{E0B3}' => Polygon(&[(1.0, 0.0), (0.0, 0.5), (1.0, 1.0)], false),
        '\u{E0B4}' => HalfCircle(false, true),
        '\u{E0B5}' => HalfCircle(false, false),
        '\u{E0B6}' => HalfCircle(true, true),
        '\u{E0B7}' => HalfCircle(true, false),
        '\u{E0B8}' => Polygon(&[(0.0, 0.0), (1.0, 1.0), (0.0, 1.0)], true),
        '\u{E0B9}' | '\u{E0BF}' => Polygon(&[(0.0, 0.0), (1.0, 1.0)], false),
        '\u{E0BA}' => Polygon(&[(1.0, 0.0), (1.0, 1.0), (0.0, 1.0)], true),
        '\u{E0BB}' | '\u{E0BD}' => Polygon(&[(1.0, 0.0), (0.0, 1.0)], false),
        '\u{E0BC}' => Polygon(&[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)], true),
        '\u{E0BE}' => Polygon(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)], true),
        _ => return None,
    })
}

pub fn is_drawn(c: char) -> bool {
    arc(c).is_some() || lines(c).is_some() || blocks(c).is_some() || powerline(c).is_some()
}

/// Paint `c` filling `cell` in `color`. Returns false if `c` isn't one of
/// the characters drawn here.
pub fn paint(c: char, cell: Bounds<Pixels>, color: Hsla, window: &mut Window) -> bool {
    let scale = window.scale_factor();
    // Snap to device pixels so neighbouring cells share exact edges.
    let snap = |v: f32| (v * scale).round() / scale;
    let x0 = snap(f32::from(cell.origin.x));
    let y0 = snap(f32::from(cell.origin.y));
    let x1 = snap(f32::from(cell.origin.x + cell.size.width));
    let y1 = snap(f32::from(cell.origin.y + cell.size.height));
    // Stroke widths in whole device pixels, scaled with the cell size.
    let light = (((x1 - x0) / 8.0 * scale).round().max(1.0)) / scale;

    if let Some((dx, dy)) = arc(c) {
        // Centre line of the strokes, matching the straight lines' position.
        let xm = snap((x0 + x1) / 2.0 - light / 2.0) + light / 2.0;
        let ym = snap((y0 + y1) / 2.0 - light / 2.0) + light / 2.0;
        let r = (x1 - x0).min(y1 - y0) / 2.0;
        let k = r * (1.0 - 0.552_284_8);
        let xe = if dx > 0.0 { x1 } else { x0 };
        let ye = if dy > 0.0 { y1 } else { y0 };
        let mut path = PathBuilder::stroke(px(light));
        path.move_to(point(px(xe), px(ym)));
        path.line_to(point(px(xm + dx * r), px(ym)));
        path.cubic_bezier_to(
            point(px(xm), px(ym + dy * r)),
            point(px(xm + dx * k), px(ym)),
            point(px(xm), px(ym + dy * k)),
        );
        path.line_to(point(px(xm), px(ye)));
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
        return true;
    }

    if let Some(shape) = powerline(c) {
        let p = |x: f32, y: f32| point(px(x), px(y));
        let path = match shape {
            Powerline::Polygon(corners, filled) => {
                let mut path = if filled { PathBuilder::fill() } else { PathBuilder::stroke(px(light)) };
                let points: Vec<_> = corners.iter().map(|&(fx, fy)| p(x0 + fx * (x1 - x0), y0 + fy * (y1 - y0))).collect();
                path.add_polygon(&points, filled);
                path
            }
            Powerline::HalfCircle(flat_right, filled) => {
                let mut path = if filled { PathBuilder::fill() } else { PathBuilder::stroke(px(light)) };
                // An outline is inset by half its stroke so it stays in the cell.
                let inset = if filled { 0.0 } else { light / 2.0 };
                let (edge, far) = if flat_right { (x1, x0 + inset) } else { (x0, x1 - inset) };
                let (top, bottom) = (y0 + inset, y1 - inset);
                let ym = (top + bottom) / 2.0;
                let k = 0.552_284_8;
                let (rx, ry) = (far - edge, (bottom - top) / 2.0);
                path.move_to(p(edge, top));
                path.cubic_bezier_to(p(far, ym), p(edge + k * rx, top), p(far, ym - k * ry));
                path.cubic_bezier_to(p(edge, bottom), p(far, ym + k * ry), p(edge + k * rx, bottom));
                if filled {
                    path.close();
                }
                path
            }
        };
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
        return true;
    }

    let mut rect = |l: f32, t: f32, r: f32, b: f32, color: Hsla| {
        if r > l && b > t {
            window.paint_quad(fill(Bounds::new(point(px(l), px(t)), size(px(r - l), px(b - t))), color));
        }
    };

    if let Some((rects, alpha)) = blocks(c) {
        let (w, h) = (x1 - x0, y1 - y0);
        for &(l, t, r, b) in rects {
            rect(snap(x0 + l * w), snap(y0 + t * h), snap(x0 + r * w), snap(y0 + b * h), color.opacity(alpha));
        }
        return true;
    }

    let Some([up, right, down, left]) = lines(c) else { return false };
    let heavy = light * 2.0;
    let gap = light; // between the strokes of a double line
    let (cx, cy) = (snap((x0 + x1) / 2.0 - light / 2.0), snap((y0 + y1) / 2.0 - light / 2.0));
    let width = |w: W| match w {
        W::Heavy => heavy,
        _ => light,
    };
    // Each stroke runs from its cell edge into the centre, far enough to
    // cover the widest perpendicular stroke so joins and corners close.
    let cover = |a: W, b: W| {
        let widest = [a, b].iter().map(|&w| width(w)).fold(light, f32::max);
        if a == W::Double || b == W::Double { gap + light } else { widest }
    };
    let (cover_v, cover_h) = (cover(up, down), cover(left, right));
    let (back_v, back_h) = (
        if up == W::Double || down == W::Double { gap } else { 0.0 },
        if left == W::Double || right == W::Double { gap } else { 0.0 },
    );

    let mut horizontal = |w: W, from: f32, to: f32| match w {
        W::None => {}
        W::Double => {
            rect(from, cy - gap, to, cy - gap + light, color);
            rect(from, cy + gap, to, cy + gap + light, color);
        }
        _ => {
            let t = width(w);
            let y = snap(cy + light / 2.0 - t / 2.0);
            rect(from, y, to, y + t, color);
        }
    };
    horizontal(left, x0, cx + cover_v);
    horizontal(right, cx - back_v, x1);

    let mut vertical = |w: W, from: f32, to: f32| match w {
        W::None => {}
        W::Double => {
            rect(cx - gap, from, cx - gap + light, to, color);
            rect(cx + gap, from, cx + gap + light, to, color);
        }
        _ => {
            let t = width(w);
            let x = snap(cx + light / 2.0 - t / 2.0);
            rect(x, from, x + t, to, color);
        }
    };
    vertical(up, y0, cy + cover_h);
    vertical(down, cy - back_h, y1);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_the_ranges() {
        // Every box-drawing character except the diagonals that
        // fall back to the font, and every block element.
        let drawn = ('\u{2500}'..='\u{257F}').filter(|&c| is_drawn(c)).count();
        assert_eq!(drawn, 128 - 3);
        assert!(('\u{2580}'..='\u{259F}').all(is_drawn));
        assert!(!is_drawn('a'));
        assert!(!is_drawn('╱'));
        assert!(('\u{E0B0}'..='\u{E0BF}').all(is_drawn));
        assert!(!is_drawn('\u{E0C0}'));
    }
}
