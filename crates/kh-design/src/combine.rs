//! Combining shapes: join, cut out and keep overlap.
//!
//! The chosen shapes (rectangles, ellipses and closed paths, turned or grouped) are turned into curves on the
//! page, combined with `linesweeper`, and the answer replaces the bottom shape as one path that keeps its curves.
//! Holes are separate subpaths of the same path, so older files and every export already know how to draw them.
//!
//! Safety: the build uses `panic = "abort"`, so nothing reaches the libraries unless every number is finite and
//! in range, and the number of pairs of segments whose boxes overlap is under a cap, checked first and cheaply.

use std::collections::HashMap;

use kurbo::{BezPath, PathEl, Point};
use linesweeper::{BinaryOp, FillRule as SweepRule, binary_op};
use serde::{Deserialize, Serialize};

use crate::error::DesignError;
use crate::model::{Design, Item, ItemBody, walk};
use crate::ops::{Created, item_ref, unlocked};
use crate::paint::{Cap, FillRule, Join, Paint};
use crate::path::{MAX_PATH_COORD, MAX_PATH_POINTS, MAX_SUBPATHS, PATH_SCALE, Segment, Subpath};
use crate::tree::{list_mut, locate, next_item_id};

/// Most pairs of segments with overlapping boxes that one combine may start with.
pub const MAX_COMBINE_PAIRS: usize = 100_000;
/// Most box comparisons made while counting those pairs, so counting itself stays quick.
const MAX_COMBINE_SCAN: usize = 20_000_000;
/// Largest coordinate, either way, in hundredths of a millimetre, allowed to reach the libraries.
pub(crate) const MAX_COMBINE_COORD: f64 = 1_000_000.0;
/// Handle length of a quarter circle drawn as one cubic curve, as a part of the radius.
const QUARTER: f64 = 0.552_284_749_830_793_4;

/// How the chosen shapes are combined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CombineMode {
    /// Everything covered by any of the shapes.
    Join,
    /// The bottom shape, with the area of the shapes above it taken out.
    CutOut,
    /// Only the area every shape covers.
    KeepOverlap,
}

fn bad(reason: &'static str) -> DesignError {
    DesignError::Invalid(reason)
}

/// A turn about a point, in hundredths of a millimetre.
pub(crate) struct Turn {
    cx: f64,
    cy: f64,
    sin: f64,
    cos: f64,
}

impl Turn {
    pub(crate) fn of(item: &Item) -> Option<Turn> {
        if item.rotation == 0 {
            return None;
        }
        let angle = f64::from(item.rotation) / 10.0 * std::f64::consts::PI / 180.0;
        let scale = PATH_SCALE as f64;
        Some(Turn {
            cx: (f64::from(item.x) + f64::from(item.w) / 2.0) * scale,
            cy: (f64::from(item.y) + f64::from(item.h) / 2.0) * scale,
            sin: angle.sin(),
            cos: angle.cos(),
        })
    }

    pub(crate) fn apply(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let (dx, dy) = (x - self.cx, y - self.cy);
        (
            self.cx + dx * self.cos - dy * self.sin,
            self.cy + dx * self.sin + dy * self.cos,
        )
    }
}

/// How the first shape looks, which the answer copies.
#[derive(Clone)]
struct Look {
    name: String,
    fill: Option<Paint>,
    stroke: Option<Paint>,
    stroke_width: i32,
    cap: Cap,
    join: Join,
}

/// One closed shape on the page, as curves in hundredths of a millimetre.
struct Leaf {
    path: BezPath,
    rule: SweepRule,
    /// True when the outline cannot cross itself, so it can be used as it is.
    simple: bool,
    look: Look,
}

fn point(v: (f64, f64)) -> Point {
    Point::new(v.0, v.1)
}

/// Builds the curves of one leaf item, turned by its own rotation and then by every group around it.
fn leaf_of(item: &Item, outer: &[Turn]) -> Result<Leaf, DesignError> {
    let own = Turn::of(item);
    let place = |p: (f64, f64)| {
        let mut p = own.as_ref().map_or(p, |t| t.apply(p));
        for turn in outer.iter().rev() {
            p = turn.apply(p);
        }
        point(p)
    };
    let scale = PATH_SCALE as f64;
    let (x, y) = (f64::from(item.x) * scale, f64::from(item.y) * scale);
    let (w, h) = (f64::from(item.w) * scale, f64::from(item.h) * scale);
    let mut path = BezPath::new();
    let (look, rule, simple) = match &item.body {
        ItemBody::Rect {
            fill,
            stroke,
            stroke_width,
            join,
        } => {
            path.move_to(place((x, y)));
            path.line_to(place((x + w, y)));
            path.line_to(place((x + w, y + h)));
            path.line_to(place((x, y + h)));
            path.close_path();
            let look = Look {
                name: item.name.clone(),
                fill: fill.clone(),
                stroke: stroke.clone(),
                stroke_width: *stroke_width,
                cap: Cap::default(),
                join: *join,
            };
            (look, SweepRule::NonZero, true)
        }
        ItemBody::Ellipse {
            fill,
            stroke,
            stroke_width,
        } => {
            let (cx, cy, rx, ry) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
            let (kx, ky) = (rx * QUARTER, ry * QUARTER);
            path.move_to(place((cx + rx, cy)));
            path.curve_to(
                place((cx + rx, cy + ky)),
                place((cx + kx, cy + ry)),
                place((cx, cy + ry)),
            );
            path.curve_to(
                place((cx - kx, cy + ry)),
                place((cx - rx, cy + ky)),
                place((cx - rx, cy)),
            );
            path.curve_to(
                place((cx - rx, cy - ky)),
                place((cx - kx, cy - ry)),
                place((cx, cy - ry)),
            );
            path.curve_to(
                place((cx + kx, cy - ry)),
                place((cx + rx, cy - ky)),
                place((cx + rx, cy)),
            );
            path.close_path();
            let look = Look {
                name: item.name.clone(),
                fill: fill.clone(),
                stroke: stroke.clone(),
                stroke_width: *stroke_width,
                cap: Cap::default(),
                join: Join::default(),
            };
            (look, SweepRule::NonZero, true)
        }
        ItemBody::Path {
            fill,
            stroke,
            stroke_width,
            cap,
            join,
            fill_rule,
            subpaths,
        } => {
            let at = |p: [i32; 2]| place((x + f64::from(p[0]), y + f64::from(p[1])));
            for sub in subpaths {
                if !sub.closed {
                    return Err(bad(
                        "Open lines cannot be combined. Close the shape first, or choose other shapes.",
                    ));
                }
                path.move_to(at(sub.start));
                for seg in &sub.segments {
                    match *seg {
                        Segment::Line(p) => path.line_to(at(p)),
                        Segment::Cubic([a, b, c, d, e, f]) => {
                            path.curve_to(at([a, b]), at([c, d]), at([e, f]));
                        }
                    }
                }
                path.close_path();
            }
            let look = Look {
                name: item.name.clone(),
                fill: fill.clone(),
                stroke: stroke.clone(),
                stroke_width: *stroke_width,
                cap: *cap,
                join: *join,
            };
            let rule = match fill_rule {
                FillRule::Nonzero => SweepRule::NonZero,
                FillRule::Evenodd => SweepRule::EvenOdd,
            };
            (look, rule, false)
        }
        _ => return Err(refused()),
    };
    Ok(Leaf {
        path,
        rule,
        simple,
        look,
    })
}

fn refused() -> DesignError {
    bad(
        "Only rectangles, ellipses and closed shapes can be combined. Lines, text and pictures cannot.",
    )
}

/// Collects every leaf shape of an item, going down through groups.
fn collect(item: &Item, outer: &mut Vec<Turn>, out: &mut Vec<Leaf>) -> Result<(), DesignError> {
    if item.hidden {
        return Err(bad("Show the hidden shapes before combining them."));
    }
    match &item.body {
        ItemBody::Group { children } => {
            outer.push(Turn::of(item).unwrap_or(Turn {
                cx: 0.0,
                cy: 0.0,
                sin: 0.0,
                cos: 1.0,
            }));
            let done = children.iter().try_for_each(|c| collect(c, outer, out));
            outer.pop();
            done
        }
        _ => {
            out.push(leaf_of(item, outer)?);
            Ok(())
        }
    }
}

/// Segment boxes of a path (the box of each segment's end points and handles), after checking every number.
fn segment_boxes(path: &BezPath, out: &mut Vec<[f64; 4]>) -> Result<(), DesignError> {
    let ok = |p: Point| {
        p.x.is_finite()
            && p.y.is_finite()
            && p.x.abs() <= MAX_COMBINE_COORD
            && p.y.abs() <= MAX_COMBINE_COORD
    };
    let mut add = |pts: &[Point]| {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in pts {
            b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
        }
        out.push(b);
    };
    let (mut start, mut here) = (Point::ZERO, Point::ZERO);
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if !ok(p) {
                    return Err(out_of_range());
                }
                (start, here) = (p, p);
            }
            PathEl::LineTo(p) => {
                if !ok(p) {
                    return Err(out_of_range());
                }
                add(&[here, p]);
                here = p;
            }
            PathEl::QuadTo(a, p) => {
                if !ok(a) || !ok(p) {
                    return Err(out_of_range());
                }
                add(&[here, a, p]);
                here = p;
            }
            PathEl::CurveTo(a, b, p) => {
                if !ok(a) || !ok(b) || !ok(p) {
                    return Err(out_of_range());
                }
                add(&[here, a, b, p]);
                here = p;
            }
            PathEl::ClosePath => {
                if here != start {
                    add(&[here, start]);
                }
                here = start;
            }
        }
    }
    Ok(())
}

fn out_of_range() -> DesignError {
    bad("A shape is too far off the page to be combined.")
}

fn too_detailed() -> DesignError {
    bad("These shapes are too detailed to combine. Try simpler shapes, or fewer of them.")
}

/// Checks everything that is about to reach the libraries: every number finite and in range, and not too many
/// pairs of segments whose boxes overlap. Cheap: one sort and one sweep, stopped as soon as a cap is passed.
fn guard(paths: &[&BezPath]) -> Result<(), DesignError> {
    let mut boxes = Vec::new();
    for path in paths {
        segment_boxes(path, &mut boxes)?;
    }
    boxes.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let (mut pairs, mut steps) = (0usize, 0usize);
    for i in 0..boxes.len() {
        let a = boxes[i];
        for b in &boxes[i + 1..] {
            if b[0] > a[2] {
                break;
            }
            steps += 1;
            if steps > MAX_COMBINE_SCAN {
                return Err(too_detailed());
            }
            if b[1] <= a[3] && a[1] <= b[3] {
                pairs += 1;
                if pairs > MAX_COMBINE_PAIRS {
                    return Err(too_detailed());
                }
            }
        }
    }
    Ok(())
}

/// One boolean step, guarded. The answer is clean: inside has winding 1, so any fill rule draws it.
fn run(a: &BezPath, b: &BezPath, rule: SweepRule, op: BinaryOp) -> Result<BezPath, DesignError> {
    guard(&[a, b])?;
    let contours =
        binary_op(a, b, rule, op).map_err(|_| bad("These shapes could not be combined."))?;
    let mut out = BezPath::new();
    for contour in contours.into_contours() {
        out.extend(contour.path.elements().iter().copied());
    }
    Ok(out)
}

fn clean(leaf: &Leaf) -> Result<BezPath, DesignError> {
    if leaf.simple {
        guard(&[&leaf.path])?;
        return Ok(leaf.path.clone());
    }
    run(&leaf.path, &BezPath::new(), leaf.rule, BinaryOp::Union)
}

fn fold(parts: Vec<BezPath>, op: BinaryOp) -> Result<BezPath, DesignError> {
    let mut parts = parts.into_iter();
    let mut acc = parts.next().unwrap_or_default();
    for next in parts {
        acc = run(&acc, &next, SweepRule::NonZero, op)?;
        if acc.elements().is_empty() && op == BinaryOp::Intersection {
            break;
        }
    }
    Ok(acc)
}

/// Turns finished curves into subpaths of whole hundredths, measured from the returned corner (whole tenths).
pub(crate) fn to_subpaths(path: &BezPath) -> Result<(i64, i64, Vec<Subpath>), DesignError> {
    let mut low = (f64::MAX, f64::MAX);
    for el in path.elements() {
        let pts: &[Point] = match el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => std::slice::from_ref(p),
            PathEl::QuadTo(a, p) => &[*a, *p],
            PathEl::CurveTo(a, b, p) => &[*a, *b, *p],
            PathEl::ClosePath => &[],
        };
        for p in pts {
            low = (low.0.min(p.x), low.1.min(p.y));
        }
    }
    if !low.0.is_finite() || !low.1.is_finite() {
        return Err(bad("Nothing is left, so nothing was changed."));
    }
    let scale = PATH_SCALE as f64;
    let (ox, oy) = ((low.0 / scale).floor(), (low.1 / scale).floor());
    let int = |v: f64, origin: f64| -> Result<i32, DesignError> {
        let n = (v - origin * scale).round();
        if n.is_finite() && n.abs() <= f64::from(MAX_PATH_COORD) {
            Ok(n as i32)
        } else {
            Err(out_of_range())
        }
    };
    let at = |p: Point| -> Result<[i32; 2], DesignError> { Ok([int(p.x, ox)?, int(p.y, oy)?]) };

    let mut subpaths: Vec<Subpath> = Vec::new();
    let mut open: Option<Subpath> = None;
    let mut here = Point::ZERO;
    let finish = |sub: Subpath, out: &mut Vec<Subpath>| {
        let mut sub = sub;
        // A last straight line back to the start is what closing does already.
        if sub.segments.len() > 1 && sub.segments.last() == Some(&Segment::Line(sub.start)) {
            sub.segments.pop();
        }
        if !sub.segments.is_empty() {
            out.push(sub);
        }
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if let Some(sub) = open.take() {
                    finish(sub, &mut subpaths);
                }
                open = Some(Subpath {
                    closed: true,
                    start: at(p)?,
                    segments: Vec::new(),
                });
                here = p;
            }
            PathEl::LineTo(p) => {
                if let Some(sub) = open.as_mut() {
                    sub.segments.push(Segment::Line(at(p)?));
                }
                here = p;
            }
            PathEl::QuadTo(q, p) => {
                let lift = |from: Point, to: Point| from + (to - from) * (2.0 / 3.0);
                let (c1, c2) = (lift(here, q), lift(p, q));
                if let Some(sub) = open.as_mut() {
                    let (a, b, c) = (at(c1)?, at(c2)?, at(p)?);
                    sub.segments
                        .push(Segment::Cubic([a[0], a[1], b[0], b[1], c[0], c[1]]));
                }
                here = p;
            }
            PathEl::CurveTo(a, b, p) => {
                if let Some(sub) = open.as_mut() {
                    let (a, b, c) = (at(a)?, at(b)?, at(p)?);
                    sub.segments
                        .push(Segment::Cubic([a[0], a[1], b[0], b[1], c[0], c[1]]));
                }
                here = p;
            }
            PathEl::ClosePath => {
                if let Some(sub) = open.take() {
                    finish(sub, &mut subpaths);
                }
            }
        }
    }
    if let Some(sub) = open.take() {
        finish(sub, &mut subpaths);
    }
    if subpaths.is_empty() {
        return Err(bad("Nothing is left, so nothing was changed."));
    }
    let points: usize = subpaths.iter().map(|s| 1 + s.segments.len()).sum();
    if points > MAX_PATH_POINTS || subpaths.len() > MAX_SUBPATHS {
        return Err(bad(
            "The result would have too many points to keep. Try simpler shapes, or fewer of them.",
        ));
    }
    Ok((ox as i64, oy as i64, subpaths))
}

/// Combines the chosen shapes into one path that takes the bottom shape's look and place in the drawing order.
pub fn combine_items(
    design: &mut Design,
    ids: &[u32],
    mode: CombineMode,
) -> Result<Created, DesignError> {
    let mut found = unlocked(design, ids)?;
    if found.len() < 2 {
        return Err(bad("Choose two or more shapes to combine."));
    }
    let page = found[0].1.page;
    if found.iter().any(|(_, l)| l.page != page) {
        return Err(bad("The shapes are on different pages."));
    }
    if found.iter().any(|(_, l)| l.turned) {
        return Err(bad(
            "Shapes inside a turned group cannot be combined. Ungroup first.",
        ));
    }
    // Back to front, as they are drawn.
    let mut order: HashMap<u32, usize> = HashMap::new();
    walk(&design.pages[page].items, &mut |item| {
        let next = order.len();
        order.insert(item.id, next);
    });
    found.sort_by_key(|(id, _)| order.get(id).copied().unwrap_or(usize::MAX));

    let mut shapes: Vec<Vec<Leaf>> = Vec::new();
    for (id, _) in &found {
        let mut leaves = Vec::new();
        collect(item_ref(design, *id)?, &mut Vec::new(), &mut leaves)?;
        shapes.push(leaves);
    }
    // The cap holds for the whole command, not only for each step of it.
    guard(&shapes.iter().flatten().map(|l| &l.path).collect::<Vec<_>>())?;
    let look = shapes.iter().flatten().next().map(|l| l.look.clone());
    let look = look.ok_or_else(refused)?;
    let mut regions: Vec<BezPath> = Vec::new();
    for leaves in &shapes {
        let parts = leaves.iter().map(clean).collect::<Result<Vec<_>, _>>()?;
        regions.push(fold(parts, BinaryOp::Union)?);
    }

    let (answer, nothing) = match mode {
        CombineMode::Join => (
            fold(regions, BinaryOp::Union)?,
            "Nothing is left, so nothing was changed.",
        ),
        CombineMode::CutOut => {
            let bottom = regions.remove(0);
            let top = fold(regions, BinaryOp::Union)?;
            (
                run(&bottom, &top, SweepRule::NonZero, BinaryOp::Difference)?,
                "The shapes on top cover the bottom one, so nothing would be left. Nothing was changed.",
            )
        }
        CombineMode::KeepOverlap => (
            fold(regions, BinaryOp::Intersection)?,
            "These shapes do not overlap, so nothing was changed.",
        ),
    };
    if answer.elements().is_empty() {
        return Err(bad(nothing));
    }
    let (left, top, subpaths) = to_subpaths(&answer).map_err(|e| match e {
        DesignError::Invalid("Nothing is left, so nothing was changed.") => bad(nothing),
        other => other,
    })?;

    let new_id = next_item_id(design)?;
    let x = i32::try_from(left).map_err(|_| out_of_range())?;
    let y = i32::try_from(top).map_err(|_| out_of_range())?;
    let mut made = Item::new(
        new_id,
        [x, y, 1, 1],
        ItemBody::Path {
            fill: look.fill,
            stroke: look.stroke,
            stroke_width: look.stroke_width,
            cap: look.cap,
            join: look.join,
            fill_rule: FillRule::Nonzero,
            subpaths,
        },
    );
    made.name = look.name;

    // The answer takes the place of the bottom shape; the others go.
    let bottom = found[0].0;
    let loc = locate(design, bottom).ok_or(DesignError::NoSuchItem(bottom))?;
    let list = list_mut(design, loc.page, loc.parent).ok_or_else(|| bad("a group went missing"))?;
    list[loc.index] = made;
    let rest: Vec<u32> = found.iter().skip(1).map(|(id, _)| *id).collect();
    crate::ops::remove_items(design, &rest)?;
    Ok(vec![new_id])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(at: f64) -> BezPath {
        let mut p = BezPath::new();
        p.move_to((at, at));
        p.line_to((at + 100.0, at));
        p.line_to((at + 100.0, at + 100.0));
        p.line_to((at, at + 100.0));
        p.close_path();
        p
    }

    #[test]
    fn numbers_that_are_not_finite_or_far_out_never_reach_the_libraries() {
        for bad_value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1.0e9, -1.0e9] {
            let mut p = square(0.0);
            p.line_to((bad_value, 5.0));
            assert!(guard(&[&p]).is_err(), "{bad_value}");
            assert!(
                run(&p, &square(10.0), SweepRule::NonZero, BinaryOp::Union).is_err(),
                "{bad_value}"
            );
            let mut q = BezPath::new();
            q.move_to((0.0, bad_value));
            q.curve_to((1.0, 1.0), (2.0, 2.0), (3.0, 3.0));
            assert!(guard(&[&q]).is_err(), "{bad_value}");
        }
        assert!(guard(&[&square(0.0), &square(50.0)]).is_ok());
    }

    #[test]
    fn too_many_overlapping_pairs_stop_before_the_boolean() {
        let mut crowd = BezPath::new();
        for i in 0..600 {
            let at = f64::from(i) * 0.01;
            crowd.move_to((at, 0.0));
            crowd.line_to((at + 500.0, 500.0));
            crowd.line_to((at, 500.0));
            crowd.close_path();
        }
        // About 1,800 long segments whose boxes all overlap: far over the cap.
        assert!(guard(&[&crowd]).is_err());
    }
}
