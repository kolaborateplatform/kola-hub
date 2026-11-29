//! Where things go on a 16:9 slide and how big text may be so that it fits.
//!
//! Text width is estimated from the character count, which is close enough for Latin text and
//! errs on the wide side, so a slide that passes here does not spill when opened.

use crate::model::{Layout, Slide};

pub(crate) const EMU_PER_INCH: i64 = 914_400;
pub(crate) const SLIDE_W: i64 = 12_192_000;
pub(crate) const SLIDE_H: i64 = 6_858_000;
pub(crate) const MARGIN: i64 = 609_600;
const GAP: i64 = 304_800;
const BODY_TOP: i64 = 1_600_200;
const BODY_BOTTOM_MARGIN: i64 = 457_200;
const TITLE_TOP: i64 = 380_000;
const TITLE_H: i64 = 1_000_000;

/// Text sizes in points, largest first. The smallest is the floor.
const TITLE_SIZES: [u32; 4] = [36, 32, 28, 24];
const COVER_TITLE_SIZES: [u32; 4] = [48, 40, 32, 28];
const COVER_SUB_SIZES: [u32; 3] = [28, 24, 20];
const BODY_SIZES: [u32; 5] = [28, 24, 20, 18, 16];
const TABLE_SIZES: [u32; 5] = [20, 18, 16, 14, 12];

/// Average character width as a share of the font size. Wider than most fonts on purpose.
const CHAR_WIDTH_EM: f64 = 0.55;
const LINE_HEIGHT_EM: f64 = 1.2;
/// Space before each paragraph, in points.
const PARAGRAPH_GAP_PT: f64 = 6.0;
/// Indent taken by a bullet, in inches.
const BULLET_INDENT_IN: f64 = 0.375;
/// Left and right text inset together, in inches.
const SIDE_INSET_IN: f64 = 0.2;
/// Top and bottom text inset together, in inches.
const VERTICAL_INSET_IN: f64 = 0.1;
/// Table cell top and bottom margins together, in points.
const CELL_MARGIN_PT: f64 = 7.2;
const POINTS_PER_INCH: f64 = 72.0;

/// A box on the slide, in EMU (914,400 to the inch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    /// Distance from the left edge.
    pub x: i64,
    /// Distance from the top edge.
    pub y: i64,
    /// Width.
    pub w: i64,
    /// Height.
    pub h: i64,
}

/// The chosen text sizes for a slide and whether the text still does not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    /// Title size in points.
    pub title_pt: u32,
    /// Body, subtitle or table size in points. Zero when the layout has no text body.
    pub body_pt: u32,
    /// True when the text is too long even at the smallest size.
    pub overflow: bool,
}

/// The title box for a layout.
pub fn title_rect(layout: Layout) -> Rect {
    if layout == Layout::Title {
        return Rect {
            x: MARGIN,
            y: 2_057_400,
            w: SLIDE_W - 2 * MARGIN,
            h: 1_371_600,
        };
    }
    Rect {
        x: MARGIN,
        y: TITLE_TOP,
        w: SLIDE_W - 2 * MARGIN,
        h: TITLE_H,
    }
}

/// The body boxes for a layout: one, or two for two columns.
pub fn body_rects(layout: Layout) -> Vec<Rect> {
    let full = SLIDE_W - 2 * MARGIN;
    let h = SLIDE_H - BODY_TOP - BODY_BOTTOM_MARGIN;
    match layout {
        Layout::Title => vec![Rect {
            x: MARGIN,
            y: 3_657_600,
            w: full,
            h: 1_371_600,
        }],
        Layout::TwoColumns => {
            let w = (full - GAP) / 2;
            vec![
                Rect {
                    x: MARGIN,
                    y: BODY_TOP,
                    w,
                    h,
                },
                Rect {
                    x: MARGIN + w + GAP,
                    y: BODY_TOP,
                    w,
                    h,
                },
            ]
        }
        _ => vec![Rect {
            x: MARGIN,
            y: BODY_TOP,
            w: full,
            h,
        }],
    }
}

fn inches(emu: i64) -> f64 {
    emu as f64 / EMU_PER_INCH as f64
}

fn wrapped_lines(text: &str, size_pt: u32, width_in: f64) -> usize {
    let per_line = (width_in * POINTS_PER_INCH / (f64::from(size_pt) * CHAR_WIDTH_EM)).floor();
    let per_line = (per_line as usize).max(1);
    text.chars().count().div_ceil(per_line).max(1)
}

fn text_height_pt(lines: &[String], size_pt: u32, width_in: f64) -> f64 {
    lines
        .iter()
        .map(|l| {
            wrapped_lines(l, size_pt, width_in) as f64 * f64::from(size_pt) * LINE_HEIGHT_EM
                + PARAGRAPH_GAP_PT
        })
        .sum()
}

/// The largest size from `sizes` at which `lines` fit in `rect`, and whether even the smallest
/// is too big.
fn fit_lines(lines: &[String], rect: Rect, bullets: bool, sizes: &[u32]) -> (u32, bool) {
    let indent = if bullets { BULLET_INDENT_IN } else { 0.0 };
    let width = (inches(rect.w) - SIDE_INSET_IN - indent).max(0.5);
    let height = (inches(rect.h) - VERTICAL_INSET_IN) * POINTS_PER_INCH;
    for &size in sizes {
        if text_height_pt(lines, size, width) <= height {
            return (size, false);
        }
    }
    (sizes.last().copied().unwrap_or(16), true)
}

fn columns(rows: &[Vec<String>]) -> usize {
    rows.iter().map(Vec::len).max().unwrap_or(0)
}

/// Row heights in EMU for a table at `size_pt`, each tall enough for its wrapped text.
pub(crate) fn table_row_heights(rows: &[Vec<String>], width: i64, size_pt: u32) -> Vec<i64> {
    let cols = columns(rows).max(1);
    let cell_w = (inches(width) / cols as f64 - SIDE_INSET_IN).max(0.3);
    rows.iter()
        .map(|row| {
            let lines = row
                .iter()
                .map(|c| wrapped_lines(c, size_pt, cell_w))
                .max()
                .unwrap_or(1);
            let pt = lines as f64 * f64::from(size_pt) * LINE_HEIGHT_EM + CELL_MARGIN_PT;
            (pt / POINTS_PER_INCH * EMU_PER_INCH as f64) as i64
        })
        .collect()
}

fn fit_table(rows: &[Vec<String>], rect: Rect) -> (u32, bool) {
    for &size in &TABLE_SIZES {
        if table_row_heights(rows, rect.w, size).iter().sum::<i64>() <= rect.h {
            return (size, false);
        }
    }
    (TABLE_SIZES[TABLE_SIZES.len() - 1], true)
}

/// The text sizes a slide gets and whether it still overflows. Pure arithmetic, safe to call
/// on every keystroke.
pub fn fit_slide(slide: &Slide) -> Fit {
    let layout = slide.layout;
    let title = std::slice::from_ref(&slide.title);
    let title_sizes: &[u32] = if layout == Layout::Title {
        &COVER_TITLE_SIZES
    } else {
        &TITLE_SIZES
    };
    let (title_pt, title_over) = fit_lines(title, title_rect(layout), false, title_sizes);
    let boxes = body_rects(layout);
    let (body_pt, body_over) = match (layout, boxes.as_slice()) {
        (Layout::Title, [b]) => fit_lines(&slide.body, *b, false, &COVER_SUB_SIZES),
        (Layout::Bullets, [b]) => fit_lines(&slide.body, *b, true, &BODY_SIZES),
        (Layout::TwoColumns, [l, r]) => {
            let (a, a_over) = fit_lines(&slide.body, *l, true, &BODY_SIZES);
            let (b, b_over) = fit_lines(&slide.right, *r, true, &BODY_SIZES);
            (a.min(b), a_over || b_over)
        }
        (Layout::Table, [b]) => fit_table(&slide.table, *b),
        _ => (0, false),
    };
    Fit {
        title_pt,
        body_pt,
        overflow: title_over || body_over,
    }
}
