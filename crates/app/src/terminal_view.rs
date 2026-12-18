use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, ContentMask, Font, FontFallbacks, Point, FontStyle, FontWeight, Hsla, IntoElement, Pixels, Rgba, SharedString,
    StrikethroughStyle, Styled, TextRun, UnderlineStyle, Window, canvas, fill, font, point, px, size,
};
use crate::box_drawing;
use terminal::{CursorStyle, Underline, Rgb8, Snapshot, Style, Terminal};

pub const LINE_HEIGHT: f32 = 1.25;
/// Tried in order for characters the main font lacks. Symbols Nerd Font
/// Mono is embedded in the app (see main), so Nerd Font icons work
/// without the user installing a patched font.
const FALLBACK_FONTS: &[&str] = &["Symbols Nerd Font Mono", "Apple Color Emoji", "Apple Symbols", "PingFang SC"];

/// The terminal's font, with its fallback chain.
pub fn terminal_font() -> Font {
    let mut f = font(crate::config::get().font_family);
    static FALLBACKS: std::sync::OnceLock<FontFallbacks> = std::sync::OnceLock::new();
    f.fallbacks = Some(
        FALLBACKS
            .get_or_init(|| FontFallbacks::from_fonts(FALLBACK_FONTS.iter().map(|s| s.to_string()).collect()))
            .clone(),
    );
    f
}

fn color(c: Rgb8) -> Hsla {
    Rgba { r: c.r as f32 / 255.0, g: c.g as f32 / 255.0, b: c.b as f32 / 255.0, a: 1.0 }.into()
}

pub fn cell_size(window: &Window, size: f32) -> (Pixels, Pixels) {
    let text = window.text_system();
    let font_id = text.resolve_font(&terminal_font());
    let width = text
        .advance(font_id, px(size), 'm')
        .map(|s| s.width)
        .unwrap_or(px(size * 0.6));
    (width, px((size * LINE_HEIGHT).round()))
}

/// The terminal's fonts and size, worked out once per frame rather than
/// for every run of text.
struct Fonts {
    /// Indexed by `bold as usize * 2 + italic as usize`.
    variants: [Font; 4],
    size: Pixels,
}

impl Fonts {
    fn new(size: f32) -> Self {
        let base = terminal_font();
        let variant = |bold: bool, italic: bool| {
            let mut f = base.clone();
            if bold {
                f.weight = FontWeight::BOLD;
            }
            if italic {
                f.style = FontStyle::Italic;
            }
            f
        };
        Self {
            variants: [variant(false, false), variant(false, true), variant(true, false), variant(true, true)],
            size: px(size),
        }
    }

    fn for_style(&self, style: &Style) -> Font {
        self.variants[style.bold as usize * 2 + style.italic as usize].clone()
    }
}

/// Where the grid was last painted, for mapping mouse positions to cells.
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub origin: Point<Pixels>,
    pub cell_width: Pixels,
    pub line_height: Pixels,
    pub cols: usize,
    pub rows: usize,
}

impl Geometry {
    /// The 0-based cell under `position`, clamped to the grid.
    pub fn cell_at(&self, position: Point<Pixels>) -> (usize, usize) {
        let x = ((position.x - self.origin.x) / self.cell_width).floor().max(0.0) as usize;
        let y = ((position.y - self.origin.y) / self.line_height).floor().max(0.0) as usize;
        (x.min(self.cols.saturating_sub(1)), y.min(self.rows.saturating_sub(1)))
    }
}

/// Shape and paint a run of same-styled text starting at `at`.
#[allow(clippy::too_many_arguments)]
fn paint_text(
    text: String,
    cells: usize,
    style: &Style,
    fg: Hsla,
    at: Point<Pixels>,
    cw: Pixels,
    lh: Pixels,
    fonts: &Fonts,
    window: &mut Window,
    cx: &mut App,
) {
    let line_color = style.underline_color.map(color).unwrap_or(fg);
    let run = TextRun {
        len: text.len(),
        font: fonts.for_style(style),
        color: fg,
        background_color: None,
        // gpui draws single and wavy underlines; the others are drawn below.
        underline: match style.underline {
            Underline::Single => Some(UnderlineStyle { thickness: px(1.0), color: Some(line_color), wavy: false }),
            Underline::Curly => Some(UnderlineStyle { thickness: px(1.0), color: Some(line_color), wavy: true }),
            _ => None,
        },
        strikethrough: style.strikeout.then(|| StrikethroughStyle { thickness: px(1.0), color: Some(fg) }),
    };
    // Forcing the cell width puts glyph i at i × cw, which is right for
    // runs of one glyph per cell but would push combining marks into the
    // next cell. Text with more characters than cells is a single cell with
    // combining marks (see the grid painter), so let it shape naturally.
    let force = (text.chars().count() <= cells).then_some(cw);
    let line = window.text_system().shape_line(SharedString::from(text), fonts.size, &[run], force);
    let _ = line.paint(at, lh, gpui::TextAlign::Left, None, window, cx);
    paint_underline(style.underline, line_color, at, cw * cells as f32, lh, window);
}

/// Underline styles gpui can't draw: double, dotted and dashed.
fn paint_underline(kind: Underline, line_color: Hsla, at: Point<Pixels>, width: Pixels, lh: Pixels, window: &mut Window) {
    let thickness = px(1.0);
    let y = at.y + lh - px(3.0);
    let mut segment = |x: Pixels, w: Pixels, y: Pixels| {
        window.paint_quad(fill(Bounds::new(point(x, y), size(w, thickness)), line_color));
    };
    match kind {
        Underline::Double => {
            segment(at.x, width, y - px(2.0));
            segment(at.x, width, y);
        }
        Underline::Dotted | Underline::Dashed => {
            let (on, off) = if kind == Underline::Dotted { (px(1.0), px(1.0)) } else { (px(3.0), px(2.0)) };
            let mut x = at.x;
            while x < at.x + width {
                segment(x, on.min(at.x + width - x), y);
                x += on + off;
            }
        }
        _ => {}
    }
}

/// Default cursor colour when the program hasn't set one.
const CURSOR: Rgb8 = Rgb8 { r: 0xd8, g: 0xd8, b: 0xd8 };

/// Paint the cursor in the shape the program asked for. A focused block
/// cursor is solid with the character under it redrawn in the background
/// colour; an unfocused terminal always shows a hollow block.
#[allow(clippy::too_many_arguments)]
fn paint_cursor(
    snap: &Snapshot,
    cursor: terminal::Cursor,
    focused: bool,
    origin: Point<Pixels>,
    cw: Pixels,
    lh: Pixels,
    fonts: &Fonts,
    window: &mut Window,
    cx: &mut App,
) {
    let cell = snap.cells[cursor.row][cursor.col].as_ref();
    let wide = cell.is_some_and(|c| c.wide);
    let pos = point(origin.x + cw * cursor.col as f32, origin.y + lh * cursor.row as f32);
    let width = if wide { cw * 2.0 } else { cw };
    let bar = px(2.0);
    let cursor_color = color(snap.cursor_color.unwrap_or(CURSOR));

    let style = if focused { cursor.style } else { CursorStyle::HollowBlock };
    match style {
        CursorStyle::Block => {
            window.paint_quad(fill(Bounds::new(pos, size(width, lh)), cursor_color));
            if let Some(c) = cell
                && !c.ch.is_whitespace()
            {
                let behind = c.style.bg;
                if box_drawing::is_drawn(c.ch) {
                    box_drawing::paint(c.ch, Bounds::new(pos, size(cw, lh)), color(behind), window);
                } else {
                    let mut text = c.ch.to_string();
                    if let Some(marks) = &c.combining {
                        text.push_str(marks);
                    }
                    paint_text(text, if wide { 2 } else { 1 }, &c.style, color(behind), pos, cw, lh, fonts, window, cx);
                }
            }
        }
        CursorStyle::Beam => window.paint_quad(fill(Bounds::new(pos, size(bar, lh)), cursor_color)),
        CursorStyle::Underline => {
            window.paint_quad(fill(Bounds::new(point(pos.x, pos.y + lh - bar), size(width, bar)), cursor_color))
        }
        CursorStyle::HollowBlock => window.paint_quad(gpui::outline(
            Bounds::new(pos, size(width, lh)),
            cursor_color,
            gpui::BorderStyle::Solid,
        )),
    }
}

/// A rectangle of grid cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellRect {
    pub x: usize,
    pub y: usize,
    pub cols: usize,
    pub rows: usize,
}

impl CellRect {
    pub fn contains(&self, col: usize, row: usize) -> bool {
        (self.x..self.x + self.cols).contains(&col) && (self.y..self.y + self.rows).contains(&row)
    }
}

/// Part of the grid to paint, shifted by `offset_x` and `offset_y` from
/// where the grid would put it. Panes are shifted down to make room for
/// their titles, and sideways while they slide in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub rect: CellRect,
    pub offset_x: Pixels,
    pub offset_y: Pixels,
    /// Only paint inside these bounds, relative to the grid's origin: the
    /// pane's box while it's sliding.
    pub clip: Option<Bounds<Pixels>>,
    /// Darken this region by this much (0 to 1): an unfocused pane.
    pub dim: f32,
}

impl Region {
    /// Window-space top-left of a cell in this region.
    pub fn cell_origin(&self, origin: Point<Pixels>, cw: Pixels, lh: Pixels, col: usize, row: usize) -> Point<Pixels> {
        point(origin.x + cw * col as f32 + self.offset_x, origin.y + lh * row as f32 + self.offset_y)
    }

    /// Window-space bounds of the whole region.
    pub fn bounds(&self, origin: Point<Pixels>, cw: Pixels, lh: Pixels) -> Bounds<Pixels> {
        let r = self.rect;
        Bounds::new(self.cell_origin(origin, cw, lh, r.x, r.y), size(cw * r.cols as f32, lh * r.rows as f32))
    }
}

/// The region a window position falls in: the one containing it, or else
/// the nearest, so drags past a pane's edge stay in that pane.
pub fn region_at(regions: &[Region], origin: Point<Pixels>, cw: Pixels, lh: Pixels, position: Point<Pixels>) -> Option<Region> {
    let distance = |r: &Region| {
        let b = r.bounds(origin, cw, lh);
        let dx = (b.origin.x - position.x).max(position.x - (b.origin.x + b.size.width)).max(px(0.0));
        let dy = (b.origin.y - position.y).max(position.y - (b.origin.y + b.size.height)).max(px(0.0));
        f32::from(dx) + f32::from(dy)
    };
    regions.iter().copied().min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

/// Paint the backgrounds of the cells of `row` from `cols` at `y`, merging
/// neighbouring cells of the same colour.
#[allow(clippy::too_many_arguments)]
fn paint_row_backgrounds(
    snap: &Snapshot,
    row: usize,
    cols: std::ops::Range<usize>,
    origin_x: Pixels,
    y: Pixels,
    cw: Pixels,
    lh: Pixels,
    window: &mut Window,
) {
    let cells = &snap.cells[row];
    let end = cols.end.min(cells.len());
    let mut run: Option<(usize, usize, Rgb8)> = None;
    let mut flush = |run: Option<(usize, usize, Rgb8)>, window: &mut Window| {
        if let Some((start, stop, bg)) = run {
            let x = origin_x + cw * start as f32;
            window.paint_quad(fill(Bounds::new(point(x, y), size(cw * (stop - start) as f32, lh)), color(bg)));
        }
    };
    let mut col = cols.start;
    while col < end {
        let Some(c) = &cells[col] else {
            col += 1;
            continue;
        };
        let stop = col + if c.wide { 2 } else { 1 };
        let bg = c.style.bg;
        match run {
            Some((start, prev, prev_bg)) if prev == col && prev_bg == bg => run = Some((start, stop, bg)),
            _ => {
                flush(run.take(), window);
                if bg != snap.default_bg {
                    run = Some((col, stop, bg));
                }
            }
        }
        col = stop;
    }
    flush(run, window);
}

/// Paint the cells of `row` from `cols` at `y`, over backgrounds already
/// painted by `paint_row_backgrounds`.
#[allow(clippy::too_many_arguments)]
fn paint_row(
    snap: &Snapshot,
    row: usize,
    cols: std::ops::Range<usize>,
    origin_x: Pixels,
    y: Pixels,
    cw: Pixels,
    lh: Pixels,
    fonts: &Fonts,
    window: &mut Window,
    cx: &mut App,
) {
    let cells = &snap.cells[row];
    let end = cols.end.min(cells.len());
    let mut col = cols.start;
    while col < end {
        let Some(first) = &cells[col] else {
            col += 1;
            continue;
        };
        let x = origin_x + cw * col as f32;
        if box_drawing::is_drawn(first.ch) {
            let cell = Bounds::new(point(x, y), size(cw, lh));
            box_drawing::paint(first.ch, cell, color(first.style.fg), window);
            col += 1;
            continue;
        }
        // Group a run of same-styled, single-width cells.
        let start = col;
        let style = first.style;
        let mut text = String::new();
        let mut width = 0;
        while col < end {
            match &cells[col] {
                // Wide cells and cells with combining marks are
                // shaped on their own (see paint_text).
                Some(c)
                    if c.style == style
                        && ((!c.wide && c.combining.is_none()) || col == start)
                        && !box_drawing::is_drawn(c.ch) =>
                {
                    text.push(c.ch);
                    if let Some(marks) = &c.combining {
                        text.push_str(marks);
                    }
                    width += if c.wide { 2 } else { 1 };
                    col += if c.wide { 2 } else { 1 };
                    if c.wide || c.combining.is_some() {
                        break;
                    }
                }
                _ => break,
            }
        }

        // Blank text only needs painting for its underline or strikethrough.
        if text.trim().is_empty() && style.underline == Underline::None && !style.strikeout {
            continue;
        }
        paint_text(text, width, &style, color(style.fg), point(x, y), cw, lh, fonts, window, cx);
    }
}

/// A canvas that sizes the terminal to fit its bounds and paints its grid.
/// The grid's geometry is written to `geometry` on every paint.
///
/// `reserved_y` is height kept free of grid rows, for pane titles.
/// `hidden_rows` more rows are added below the visible grid and never
/// painted, for zellij's bar. Nothing from `bar_row` down is painted
/// either: zellij lays a session out at its smallest client's size, so
/// with a smaller client attached the bar sits higher up. With
/// `regions`, only cells inside them are painted, each at its own offset,
/// leaving the rest (zellij's pane frames) for native chrome. Regions
/// that don't fit the grid are stale, from before a resize, so the whole
/// visible grid is painted. With `frozen`, that snapshot is painted
/// instead of the terminal's current contents.
pub fn terminal_element(
    term: Arc<Terminal>,
    focused: bool,
    geometry: Rc<Cell<Option<Geometry>>>,
    regions: Option<Vec<Region>>,
    reserved_y: Pixels,
    hidden_rows: usize,
    bar_row: Option<usize>,
    frozen: Option<Arc<Snapshot>>,
    dim: f32,
    link: Option<Vec<(usize, std::ops::Range<usize>)>>,
    font_size: f32,
) -> impl IntoElement {
    canvas(
        move |bounds: Bounds<Pixels>, window: &mut Window, _cx: &mut App| {
            let (cw, lh) = cell_size(window, font_size);
            let cols = (bounds.size.width / cw).floor() as usize;
            let rows = ((bounds.size.height - reserved_y).max(px(0.0)) / lh).floor() as usize;
            let scale = window.scale_factor();
            let device = |v: Pixels| (f32::from(v) * scale).round() as u16;
            term.resize(cols, rows + hidden_rows, device(cw), device(lh));
            geometry.set(Some(Geometry {
                origin: bounds.origin,
                cell_width: cw,
                line_height: lh,
                cols: cols.max(2),
                rows: rows.max(2),
            }));
            (frozen.clone().unwrap_or_else(|| Arc::new(term.snapshot())), cw, lh, Fonts::new(font_size))
        },
        move |bounds, (snap, cw, lh, fonts): (Arc<Snapshot>, Pixels, Pixels, Fonts), window, cx| {
            let origin = bounds.origin;
            let visible_rows = snap.rows.saturating_sub(hidden_rows).min(bar_row.unwrap_or(usize::MAX));
            let whole = Region {
                rect: CellRect { x: 0, y: 0, cols: snap.cols, rows: visible_rows },
                offset_x: px(0.0),
                offset_y: px(0.0),
                clip: None,
                dim,
            };
            let regions = match regions.filter(|rs| {
                rs.iter().all(|r| r.rect.x + r.rect.cols <= snap.cols && r.rect.y + r.rect.rows <= visible_rows)
            }) {
                Some(rs) => rs,
                None => {
                    window.paint_quad(fill(bounds, color(snap.default_bg)));
                    vec![whole]
                }
            };

            // Clip each region to its own bounds, so a wide character in a
            // region's last column (or the cursor on one) can't spill over
            // the pane's frame or into the next pane.
            let clipped = |region: &Region, window: &mut Window, paint: &mut dyn FnMut(&mut Window)| {
                let own = region.bounds(origin, cw, lh);
                let bounds = match region.clip {
                    Some(clip) => own.intersect(&Bounds::new(origin + clip.origin, clip.size)),
                    None => own,
                };
                window.with_content_mask(Some(ContentMask { bounds }), |window| paint(window));
            };

            for region in &regions {
                clipped(region, window, &mut |window| {
                    window.paint_quad(fill(region.bounds(origin, cw, lh), color(snap.default_bg)));
                    let r = region.rect;
                    let x = origin.x + region.offset_x;
                    // Every background goes down before any glyph, so icons
                    // wider than their cell aren't covered by the next
                    // cell's background.
                    for row in r.y..r.y + r.rows {
                        let y = region.cell_origin(origin, cw, lh, 0, row).y;
                        paint_row_backgrounds(&snap, row, r.x..r.x + r.cols, x, y, cw, lh, window);
                    }
                    for row in r.y..r.y + r.rows {
                        let y = region.cell_origin(origin, cw, lh, 0, row).y;
                        paint_row(&snap, row, r.x..r.x + r.cols, x, y, cw, lh, &fonts, window, cx);
                    }
                    for (row, cols) in link.iter().flatten() {
                        if !(r.y..r.y + r.rows).contains(row) || !r.contains(cols.start, *row) {
                            continue;
                        }
                        let at = region.cell_origin(origin, cw, lh, cols.start, *row);
                        let fg = snap.cells[*row][cols.start].as_ref().map_or(CURSOR, |c| c.style.fg);
                        let line = Bounds::new(point(at.x, at.y + lh - px(2.0)), size(cw * cols.len() as f32, px(1.0)));
                        window.paint_quad(fill(line, color(fg)));
                    }
                    if region.dim > 0.0 {
                        window.paint_quad(fill(region.bounds(origin, cw, lh), gpui::Hsla::from(gpui::rgb(crate::config::theme().pane_dim_color)).opacity(region.dim)));
                    }
                });
            }

            if let Some(cursor) = snap.cursor
                && cursor.row < snap.rows
                && cursor.col < snap.cols
                && let Some(region) = regions.iter().find(|r| r.rect.contains(cursor.col, cursor.row))
                && region.dim == 0.0
            {
                let shifted = point(origin.x + region.offset_x, origin.y + region.offset_y);
                clipped(region, window, &mut |window| {
                    paint_cursor(&snap, cursor, focused, shifted, cw, lh, &fonts, window, cx);
                });
            }
        },
    )
    .size_full()
}
