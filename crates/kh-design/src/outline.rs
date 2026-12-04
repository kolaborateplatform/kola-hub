//! Outlining lines and stroked paths: turns a line (including arrow heads) or a stroked path into a
//! filled path matching how it is drawn today.
//!
//! Safety: follows `combine.rs`. Every coordinate is checked as finite and within range before and after
//! `kurbo::stroke`, and an input segment cap rejects oversized paths before any expensive work runs.
//! We do not run `linesweeper` cleanup here because `kurbo` strokes are cheap and `FillRule::Nonzero`
//! fills self-overlapping outlines cleanly; users can combine shapes afterwards if needed.

use kurbo::{
    BezPath, Cap as KurboCap, Join as KurboJoin, PathEl, Point, Shape, Stroke, StrokeOpts,
};

use crate::combine::{MAX_COMBINE_COORD, Turn, to_subpaths};
use crate::connect::line_endpoints;
use crate::error::DesignError;
use crate::model::{Design, Item, ItemBody, MAX_STROKE_WIDTH};
use crate::ops::{Created, item_ref, unlocked};
use crate::paint::{Cap, FillRule, Join, Paint};
use crate::path::{MAX_PATH_POINTS, PATH_SCALE, Segment};
use crate::tree::{list_mut, locate, next_item_id};

/// Most input segments allowed before stroking. Every segment produces at least two outline segments,
/// so anything above half the path point limit cannot fit in the result.
pub const MAX_OUTLINE_SEGMENTS: usize = MAX_PATH_POINTS / 2;

/// Curve approximation tolerance in hundredths of a millimetre (0.01 mm, a sixth of a pixel at 300 dpi).
const STROKE_TOLERANCE: f64 = 1.0;

/// SVG default miter limit, matching how browsers render `stroke-linejoin="miter"`.
const MITER_LIMIT: f64 = 4.0;

fn bad(reason: &'static str) -> DesignError {
    DesignError::Invalid(reason)
}

fn out_of_range() -> DesignError {
    bad("This line is too far off the page to turn into a shape.")
}

fn too_detailed() -> DesignError {
    bad("This line has too many points to turn into a shape. Simplify it first.")
}

fn check_point(p: Point) -> Result<(), DesignError> {
    if p.x.is_finite()
        && p.y.is_finite()
        && p.x.abs() <= MAX_COMBINE_COORD
        && p.y.abs() <= MAX_COMBINE_COORD
    {
        Ok(())
    } else {
        Err(out_of_range())
    }
}

/// Verifies every coordinate in `path` is finite and within `MAX_COMBINE_COORD`.
fn check_coords(path: &BezPath) -> Result<(), DesignError> {
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => check_point(p)?,
            PathEl::QuadTo(a, p) => {
                check_point(a)?;
                check_point(p)?;
            }
            PathEl::CurveTo(a, b, p) => {
                check_point(a)?;
                check_point(b)?;
                check_point(p)?;
            }
            PathEl::ClosePath => {}
        }
    }
    Ok(())
}

fn map_cap(cap: Cap) -> KurboCap {
    match cap {
        Cap::Butt => KurboCap::Butt,
        Cap::Round => KurboCap::Round,
        Cap::Square => KurboCap::Square,
    }
}

fn map_join(join: Join) -> KurboJoin {
    match join {
        Join::Miter => KurboJoin::Miter,
        Join::Round => KurboJoin::Round,
        Join::Bevel => KurboJoin::Bevel,
    }
}

fn stroke_path(path: &BezPath, width: f64, cap: Cap, join: Join) -> Result<BezPath, DesignError> {
    if !width.is_finite()
        || width <= 0.0
        || width > f64::from(MAX_STROKE_WIDTH) * (PATH_SCALE as f64)
    {
        return Err(bad(
            "This line has an outline width that cannot be turned into a shape.",
        ));
    }
    check_coords(path)?;
    let style = Stroke::new(width)
        .with_caps(map_cap(cap))
        .with_join(map_join(join))
        .with_miter_limit(MITER_LIMIT);
    let stroked = kurbo::stroke(
        path.elements().iter().copied(),
        &style,
        &StrokeOpts::default(),
        STROKE_TOLERANCE,
    );
    check_coords(&stroked)?;
    Ok(stroked)
}

fn append_arrow_triangle(
    out: &mut BezPath,
    tip: (f64, f64),
    dir: (f64, f64),
    head_len: f64,
    head_half_w: f64,
    negative_winding: bool,
) {
    let bx = tip.0 - dir.0 * head_len;
    let by = tip.1 - dir.1 * head_len;
    let px = -dir.1;
    let py = dir.0;
    let p1 = Point::new(bx + px * head_half_w, by + py * head_half_w);
    let p2 = Point::new(bx - px * head_half_w, by - py * head_half_w);
    out.move_to(Point::new(tip.0, tip.1));
    if negative_winding {
        out.line_to(p2);
        out.line_to(p1);
    } else {
        out.line_to(p1);
        out.line_to(p2);
    }
    out.close_path();
}

fn rotate_path(path: &BezPath, turn: &Turn) -> BezPath {
    let mut out = BezPath::new();
    let mv = |p: Point| {
        let (x, y) = turn.apply((p.x, p.y));
        Point::new(x, y)
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => out.move_to(mv(p)),
            PathEl::LineTo(p) => out.line_to(mv(p)),
            PathEl::QuadTo(a, p) => out.quad_to(mv(a), mv(p)),
            PathEl::CurveTo(a, b, p) => out.curve_to(mv(a), mv(b), mv(p)),
            PathEl::ClosePath => out.close_path(),
        }
    }
    out
}

/// Outlines a single line or stroked path into a filled `Path` item in place, returning its new id.
pub fn outline_item(design: &mut Design, id: u32) -> Result<Created, DesignError> {
    let found = unlocked(design, &[id])?;
    if found.is_empty() {
        return Err(DesignError::NoSuchItem(id));
    }
    let item = item_ref(design, id)?;
    if item.hidden {
        return Err(bad("Show the hidden item before turning it into a shape."));
    }

    let scale = PATH_SCALE as f64;
    let (mut outlined, fill_paint, name) = match &item.body {
        ItemBody::Line {
            color,
            stroke_width,
            cap,
            start_arrow,
            end_arrow,
            ..
        } => {
            let Some(((rx1, ry1), (rx2, ry2))) = line_endpoints(item) else {
                return Err(bad("This line cannot be turned into a shape."));
            };
            // Matches render.ts: a line with width 0 is drawn at width 1.
            let sw = (*stroke_width).max(1);
            let width = f64::from(sw) * scale;
            let (x1, y1) = (f64::from(rx1) * scale, f64::from(ry1) * scale);
            let (x2, y2) = (f64::from(rx2) * scale, f64::from(ry2) * scale);
            let dx = x2 - x1;
            let dy = y2 - y1;
            let len = dx.hypot(dy);
            let has_start = *start_arrow && len > 0.0;
            let has_end = *end_arrow && len > 0.0;
            let head_len = if len > 0.0 {
                (len * if has_start && has_end { 0.42 } else { 0.48 })
                    .min((24.0 * scale).max(width * 3.2))
            } else {
                0.0
            };
            let head_half_w = head_len * 0.48;
            let (ux, uy) = if len > 0.0 {
                (dx / len, dy / len)
            } else {
                (0.0, 0.0)
            };
            let trim = head_len * 0.7;
            let sx1 = if has_start { x1 + ux * trim } else { x1 };
            let sy1 = if has_start { y1 + uy * trim } else { y1 };
            let sx2 = if has_end { x2 - ux * trim } else { x2 };
            let sy2 = if has_end { y2 - uy * trim } else { y2 };

            let mut shaft = BezPath::new();
            shaft.move_to(Point::new(sx1, sy1));
            shaft.line_to(Point::new(sx2, sy2));
            let mut result = stroke_path(&shaft, width, *cap, Join::Miter)?;
            let negative_winding = result.area() < 0.0;
            if has_start {
                append_arrow_triangle(
                    &mut result,
                    (x1, y1),
                    (-ux, -uy),
                    head_len,
                    head_half_w,
                    negative_winding,
                );
            }
            if has_end {
                append_arrow_triangle(
                    &mut result,
                    (x2, y2),
                    (ux, uy),
                    head_len,
                    head_half_w,
                    negative_winding,
                );
            }
            (result, Paint::Solid(*color), item.name.clone())
        }
        ItemBody::Path { fill: Some(_), .. } => {
            // Only the outline would survive, so the filled inside would be lost.
            return Err(bad(
                "This shape is filled. Remove the fill first, then turn its outline into a shape.",
            ));
        }
        ItemBody::Path {
            stroke,
            stroke_width,
            cap,
            join,
            subpaths,
            ..
        } => {
            let Some(stroke_paint) = stroke.clone() else {
                return Err(bad("This path has no outline to turn into a shape."));
            };
            if *stroke_width <= 0 {
                return Err(bad("This path has no outline to turn into a shape."));
            }
            let total_segments: usize = subpaths.iter().map(|s| s.segments.len()).sum();
            if total_segments == 0 {
                return Err(bad("This path has nothing to turn into a shape."));
            }
            if total_segments > MAX_OUTLINE_SEGMENTS {
                return Err(too_detailed());
            }
            let (ox, oy) = (f64::from(item.x) * scale, f64::from(item.y) * scale);
            let at = |p: [i32; 2]| Point::new(ox + f64::from(p[0]), oy + f64::from(p[1]));
            let mut bez = BezPath::new();
            for sub in subpaths {
                bez.move_to(at(sub.start));
                for seg in &sub.segments {
                    match *seg {
                        Segment::Line(p) => bez.line_to(at(p)),
                        Segment::Cubic([a, b, c, d, e, f]) => {
                            bez.curve_to(at([a, b]), at([c, d]), at([e, f]));
                        }
                    }
                }
                if sub.closed {
                    bez.close_path();
                }
            }
            let width = f64::from(*stroke_width) * scale;
            let result = stroke_path(&bez, width, *cap, *join)?;
            (result, stroke_paint, item.name.clone())
        }
        _ => {
            return Err(bad(
                "Only lines and paths with an outline can be turned into a shape.",
            ));
        }
    };

    if let Some(turn) = Turn::of(item) {
        outlined = rotate_path(&outlined, &turn);
        check_coords(&outlined)?;
    }

    if outlined.elements().is_empty() {
        return Err(bad("Nothing is left, so nothing was changed."));
    }
    let (left, top, subpaths) = to_subpaths(&outlined)?;
    let new_id = next_item_id(design)?;
    let x = i32::try_from(left).map_err(|_| out_of_range())?;
    let y = i32::try_from(top).map_err(|_| out_of_range())?;
    let mut made = Item::new(
        new_id,
        [x, y, 1, 1],
        ItemBody::Path {
            fill: Some(fill_paint),
            stroke: None,
            stroke_width: 0,
            cap: Cap::Butt,
            join: Join::Miter,
            fill_rule: FillRule::Nonzero,
            subpaths,
        },
    );
    made.name = name;

    let loc = locate(design, id).ok_or(DesignError::NoSuchItem(id))?;
    let list = list_mut(design, loc.page, loc.parent).ok_or_else(|| bad("a group went missing"))?;
    list[loc.index] = made;
    Ok(vec![new_id])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_finite_or_out_of_range_coords_never_reach_kurbo() {
        for bad_val in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1.0e9, -1.0e9] {
            let mut p = BezPath::new();
            p.move_to((0.0, 0.0));
            p.line_to((bad_val, 10.0));
            assert!(
                stroke_path(&p, 20.0, Cap::Butt, Join::Miter).is_err(),
                "{bad_val}"
            );
        }
        let mut p = BezPath::new();
        p.move_to((0.0, 0.0));
        p.line_to((100.0, 0.0));
        assert!(stroke_path(&p, f64::NAN, Cap::Butt, Join::Miter).is_err());
        assert!(stroke_path(&p, f64::INFINITY, Cap::Butt, Join::Miter).is_err());
        assert!(stroke_path(&p, 0.0, Cap::Butt, Join::Miter).is_err());
        assert!(stroke_path(&p, -5.0, Cap::Butt, Join::Miter).is_err());
        assert!(stroke_path(&p, 1.0e6, Cap::Butt, Join::Miter).is_err());
        assert!(stroke_path(&p, 100.0, Cap::Round, Join::Round).is_ok());
    }
}
