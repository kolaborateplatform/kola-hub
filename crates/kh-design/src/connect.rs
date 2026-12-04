//! Attached lines (connectors): geometry, validation and id remapping on copy.

use std::collections::HashMap;

use crate::error::DesignError;
use crate::model::{Design, Item, ItemBody, MAX_POSITION, MIN_POSITION, Page};
use crate::tree::{locate, turn_point};

/// Target geometry in page coordinates: centre and the four side midpoints (top, right, bottom, left).
struct TargetInfo {
    center: (f64, f64),
    sides: [(f64, f64); 4],
}

/// One ancestor group's rotation about its centre.
type AncestorTurn = (f64, f64, i32);

/// Returns `(start, end)` of a line in its own box coordinates (before `item.rotation`).
pub fn line_endpoints(item: &Item) -> Option<((i32, i32), (i32, i32))> {
    let ItemBody::Line { flip, reverse, .. } = item.body else {
        return None;
    };
    // Saturating because a loaded file reaches here before its ranges are checked.
    let (right, bottom) = (item.x.saturating_add(item.w), item.y.saturating_add(item.h));
    let a = (item.x, if flip { bottom } else { item.y });
    let b = (right, if flip { item.y } else { bottom });
    Some(if reverse { (b, a) } else { (a, b) })
}

fn to_page(mut pt: (f64, f64), ancestors: &[AncestorTurn]) -> (f64, f64) {
    for &(cx, cy, rot) in ancestors.iter().rev() {
        if rot != 0 {
            pt = turn_point(pt.0, pt.1, cx, cy, rot);
        }
    }
    pt
}

fn from_page(mut pt: (f64, f64), ancestors: &[AncestorTurn]) -> (f64, f64) {
    for &(cx, cy, rot) in ancestors {
        if rot != 0 {
            pt = turn_point(pt.0, pt.1, cx, cy, -rot);
        }
    }
    pt
}

fn collect_targets(
    items: &[Item],
    ancestors: &mut Vec<AncestorTurn>,
    out: &mut HashMap<u32, TargetInfo>,
) {
    for item in items {
        let cx = f64::from(item.x) + f64::from(item.w) / 2.0;
        let cy = f64::from(item.y) + f64::from(item.h) / 2.0;
        if !matches!(item.body, ItemBody::Line { .. }) {
            let mut sides = [
                (cx, f64::from(item.y)),
                (f64::from(item.x) + f64::from(item.w), cy),
                (cx, f64::from(item.y) + f64::from(item.h)),
                (f64::from(item.x), cy),
            ];
            if item.rotation != 0 {
                for pt in &mut sides {
                    *pt = turn_point(pt.0, pt.1, cx, cy, item.rotation);
                }
            }
            for pt in &mut sides {
                *pt = to_page(*pt, ancestors);
            }
            let center = to_page((cx, cy), ancestors);
            out.insert(item.id, TargetInfo { center, sides });
        }
        if let ItemBody::Group { children } = &item.body {
            ancestors.push((cx, cy, item.rotation));
            collect_targets(children, ancestors, out);
            ancestors.pop();
        }
    }
}

fn nearest_side(sides: &[(f64, f64); 4], toward: (f64, f64)) -> (f64, f64) {
    let mut best = sides[0];
    let mut best_d2 = f64::INFINITY;
    for &pt in sides {
        let dx = pt.0 - toward.0;
        let dy = pt.1 - toward.1;
        let d2 = dx * dx + dy * dy;
        if d2 < best_d2 {
            best_d2 = d2;
            best = pt;
        }
    }
    best
}

fn clamp_pos(v: i64) -> i32 {
    v.clamp(i64::from(MIN_POSITION), i64::from(MAX_POSITION)) as i32
}

/// Updates a line's box, `flip`, `reverse` and `rotation` to run from `start` to `end`.
fn apply_endpoints(item: &mut Item, start: (i64, i64), end: (i64, i64)) -> bool {
    let x1 = clamp_pos(start.0);
    let y1 = clamp_pos(start.1);
    let x2 = clamp_pos(end.0);
    let y2 = clamp_pos(end.1);
    let mut x = x1.min(x2);
    let y = y1.min(y2);
    let mut w = (i64::from(x2) - i64::from(x1)).abs() as i32;
    let h = (i64::from(y2) - i64::from(y1)).abs() as i32;
    let (flip, reverse) = if w == 0 && h == 0 {
        // A line cannot have both width and height 0; keep a 1-unit stub at the point.
        if x >= MAX_POSITION {
            x = MAX_POSITION - 1;
        }
        w = 1;
        (false, false)
    } else if x1 <= x2 {
        (y1 > y2, false)
    } else {
        (y1 < y2, true)
    };
    let ItemBody::Line {
        flip: cur_flip,
        reverse: cur_reverse,
        ..
    } = &mut item.body
    else {
        return false;
    };
    let changed = item.x != x
        || item.y != y
        || item.w != w
        || item.h != h
        || item.rotation != 0
        || *cur_flip != flip
        || *cur_reverse != reverse;
    item.x = x;
    item.y = y;
    item.w = w;
    item.h = h;
    item.rotation = 0;
    *cur_flip = flip;
    *cur_reverse = reverse;
    changed
}

fn update_items(
    items: &mut [Item],
    targets: &HashMap<u32, TargetInfo>,
    ancestors: &mut Vec<AncestorTurn>,
) -> bool {
    let mut any_changed = false;
    for item in items.iter_mut() {
        let id = item.id;
        let cx = f64::from(item.x) + f64::from(item.w) / 2.0;
        let cy = f64::from(item.y) + f64::from(item.h) / 2.0;
        if matches!(item.body, ItemBody::Line { .. }) {
            let Some((raw_start, raw_end)) = line_endpoints(item) else {
                continue;
            };
            let mut cur_start = (f64::from(raw_start.0), f64::from(raw_start.1));
            let mut cur_end = (f64::from(raw_end.0), f64::from(raw_end.1));
            if item.rotation != 0 {
                cur_start = turn_point(cur_start.0, cur_start.1, cx, cy, item.rotation);
                cur_end = turn_point(cur_end.0, cur_end.1, cx, cy, item.rotation);
            }
            cur_start = to_page(cur_start, ancestors);
            cur_end = to_page(cur_end, ancestors);

            let ItemBody::Line { from, to, .. } = &mut item.body else {
                continue;
            };
            if let Some(fid) = *from
                && (fid == id || !targets.contains_key(&fid))
            {
                *from = None;
                any_changed = true;
            }
            if let Some(tid) = *to
                && (tid == id || !targets.contains_key(&tid))
            {
                *to = None;
                any_changed = true;
            }
            if from.is_some() && *from == *to {
                *to = None;
                any_changed = true;
            }
            let (from_id, to_id) = (*from, *to);
            if from_id.is_none() && to_id.is_none() {
                continue;
            }
            let (new_start_page, new_end_page) = match (from_id, to_id) {
                (Some(a_id), Some(b_id)) => {
                    let a = &targets[&a_id];
                    let b = &targets[&b_id];
                    (
                        nearest_side(&a.sides, b.center),
                        nearest_side(&b.sides, a.center),
                    )
                }
                (Some(a_id), None) => (nearest_side(&targets[&a_id].sides, cur_end), cur_end),
                (None, Some(b_id)) => (cur_start, nearest_side(&targets[&b_id].sides, cur_start)),
                (None, None) => unreachable!(),
            };
            let start_local = from_page(new_start_page, ancestors);
            let end_local = from_page(new_end_page, ancestors);
            if apply_endpoints(
                item,
                (start_local.0.round() as i64, start_local.1.round() as i64),
                (end_local.0.round() as i64, end_local.1.round() as i64),
            ) {
                any_changed = true;
            }
        } else if let ItemBody::Group { children } = &mut item.body {
            ancestors.push((cx, cy, item.rotation));
            if update_items(children, targets, ancestors) {
                any_changed = true;
            }
            ancestors.pop();
        }
    }
    any_changed
}

/// Snaps every attached line on `page` to the facing side midpoints of its targets, and detaches any
/// missing, self, line-to-line or cross-page attachment. Returns true when any line changed.
pub fn update_page_connectors(page: &mut Page) -> bool {
    let mut targets = HashMap::new();
    let mut ancestors = Vec::new();
    collect_targets(&page.items, &mut ancestors, &mut targets);
    update_items(&mut page.items, &targets, &mut ancestors)
}

/// Checks that every `from` and `to` on `item` (and inside any group) refers to a valid non-line item on `page`.
pub fn validate_attachments(design: &Design, item: &Item, page: usize) -> Result<(), DesignError> {
    match &item.body {
        ItemBody::Line { from, to, .. } => {
            if from.is_some() && from == to {
                return Err(DesignError::Invalid(
                    "both ends of a line cannot be attached to the same item",
                ));
            }
            for target_id in [from, to].into_iter().flatten() {
                if *target_id == item.id {
                    return Err(DesignError::Invalid("a line cannot be attached to itself"));
                }
                let loc = locate(design, *target_id).ok_or(DesignError::NoSuchItem(*target_id))?;
                if loc.page != page {
                    return Err(DesignError::Invalid(
                        "a line can only attach to items on the same page",
                    ));
                }
                let target = crate::ops::item_ref(design, *target_id)?;
                if matches!(target.body, ItemBody::Line { .. }) {
                    return Err(DesignError::Invalid(
                        "a line cannot be attached to another line",
                    ));
                }
            }
            Ok(())
        }
        ItemBody::Group { children } => {
            for child in children {
                validate_attachments(design, child, page)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Remaps `from` and `to` on copied lines using `id_map`. Targets not in `id_map` are detached.
pub fn remap_attachments(item: &mut Item, id_map: &HashMap<u32, u32>) {
    match &mut item.body {
        ItemBody::Line { from, to, .. } => {
            *from = from.and_then(|old| id_map.get(&old).copied());
            *to = to.and_then(|old| id_map.get(&old).copied());
        }
        ItemBody::Group { children } => {
            for child in children {
                remap_attachments(child, id_map);
            }
        }
        _ => {}
    }
}
