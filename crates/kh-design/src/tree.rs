//! Finding items in pages and groups, boxes of turned items, and keeping derived boxes right.

use crate::error::DesignError;
use crate::model::{Design, Item, ItemBody, MAX_GROUP_DEPTH};
use crate::path::{self, PATH_SCALE};

/// Where an item sits.
#[derive(Debug, Clone)]
pub struct Loc {
    /// Index of the page.
    pub page: usize,
    /// The group holding the item, or none on the page itself.
    pub parent: Option<u32>,
    /// Place in the list of that page or group.
    pub index: usize,
    /// The groups around it, outermost first.
    pub ancestors: Vec<u32>,
    /// True when the item or a group around it is locked.
    pub locked: bool,
    /// True when a group around it is locked.
    pub ancestor_locked: bool,
    /// True when a group around it is turned.
    pub turned: bool,
}

struct Trail {
    ancestors: Vec<u32>,
    locked: bool,
    turned: bool,
}

fn search(items: &[Item], id: u32, trail: &mut Trail, page: usize) -> Option<Loc> {
    for (index, item) in items.iter().enumerate() {
        if item.id == id {
            return Some(Loc {
                page,
                parent: trail.ancestors.last().copied(),
                index,
                ancestors: trail.ancestors.clone(),
                locked: trail.locked || item.locked,
                ancestor_locked: trail.locked,
                turned: trail.turned,
            });
        }
        if let ItemBody::Group { children } = &item.body {
            let before = (trail.locked, trail.turned);
            trail.ancestors.push(item.id);
            trail.locked |= item.locked;
            trail.turned |= item.rotation != 0;
            let found = search(children, id, trail, page);
            trail.ancestors.pop();
            (trail.locked, trail.turned) = before;
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

/// Finds an item on any page.
pub fn locate(design: &Design, id: u32) -> Option<Loc> {
    design.pages.iter().enumerate().find_map(|(page, p)| {
        let mut trail = Trail {
            ancestors: Vec::new(),
            locked: false,
            turned: false,
        };
        search(&p.items, id, &mut trail, page)
    })
}

fn find_mut(items: &mut [Item], id: u32) -> Option<&mut Item> {
    for item in items {
        if item.id == id {
            return Some(item);
        }
        if let ItemBody::Group { children } = &mut item.body
            && let Some(found) = find_mut(children, id)
        {
            return Some(found);
        }
    }
    None
}

/// The item with this id, on any page.
pub fn item_mut(design: &mut Design, id: u32) -> Option<&mut Item> {
    design
        .pages
        .iter_mut()
        .find_map(|p| find_mut(&mut p.items, id))
}

/// The list an item sits in: a page's items or a group's children.
pub fn list_mut(design: &mut Design, page: usize, parent: Option<u32>) -> Option<&mut Vec<Item>> {
    match parent {
        None => design.pages.get_mut(page).map(|p| &mut p.items),
        Some(id) => match &mut item_mut(design, id)?.body {
            ItemBody::Group { children } => Some(children),
            _ => None,
        },
    }
}

fn max_id(items: &[Item]) -> u32 {
    items
        .iter()
        .map(|i| i.id.max(max_id(i.children())))
        .max()
        .unwrap_or(0)
}

/// The id to give the next new item.
pub fn next_item_id(design: &Design) -> Result<u32, DesignError> {
    let most = design.pages.iter().map(|p| max_id(&p.items)).max();
    most.unwrap_or(0).checked_add(1).ok_or(DesignError::Invalid(
        "this design has used up its item numbers",
    ))
}

/// The id to give the next new page.
pub fn next_page_id(design: &Design) -> Result<u32, DesignError> {
    design
        .pages
        .iter()
        .map(|p| p.id)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(DesignError::Invalid(
            "this design has used up its page numbers",
        ))
}

/// Gives an item and everything inside it new ids, starting at `next`, recording `old -> new` in `map`.
pub fn renumber_with_map(
    item: &mut Item,
    next: &mut u32,
    map: &mut std::collections::HashMap<u32, u32>,
) -> Result<u32, DesignError> {
    let old = item.id;
    let id = *next;
    *next = next.checked_add(1).ok_or(DesignError::Invalid(
        "this design has used up its item numbers",
    ))?;
    item.id = id;
    if old != 0 {
        map.insert(old, id);
    }
    if let ItemBody::Group { children } = &mut item.body {
        for child in children {
            renumber_with_map(child, next, map)?;
        }
    }
    Ok(id)
}

fn to_i32(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX })
}

/// Moves an item, and everything in a group, by whole units.
pub fn translate(item: &mut Item, dx: i64, dy: i64) {
    item.x = to_i32(i64::from(item.x) + dx);
    item.y = to_i32(i64::from(item.y) + dy);
    if let ItemBody::Group { children } = &mut item.body {
        for child in children {
            translate(child, dx, dy);
        }
    }
}

/// The box that holds the item as it is turned: `[left, top, right, bottom]`, rounded outwards.
pub fn bounds(item: &Item) -> [i64; 4] {
    let (x, y) = (i64::from(item.x), i64::from(item.y));
    let (w, h) = (i64::from(item.w), i64::from(item.h));
    if item.rotation % 1800 == 0 {
        return [x, y, x + w, y + h];
    }
    let (cx, cy) = (x as f64 + w as f64 / 2.0, y as f64 + h as f64 / 2.0);
    let angle = f64::from(item.rotation) / 10.0 * std::f64::consts::PI / 180.0;
    let (sin, cos) = (angle.sin().abs(), angle.cos().abs());
    let half_w = (w as f64 * cos + h as f64 * sin) / 2.0;
    let half_h = (w as f64 * sin + h as f64 * cos) / 2.0;
    // Trimmed a hair so a quarter turn does not round up by one from floating point noise.
    const EPS: f64 = 1e-6;
    [
        (cx - half_w + EPS).floor() as i64,
        (cy - half_h + EPS).floor() as i64,
        (cx + half_w - EPS).ceil() as i64,
        (cy + half_h - EPS).ceil() as i64,
    ]
}

/// Turns the point `(px, py)` about `(cx, cy)` by `rotation` tenths of a degree, clockwise.
pub fn turn_point(px: f64, py: f64, cx: f64, cy: f64, rotation: i32) -> (f64, f64) {
    let angle = f64::from(rotation) / 10.0 * std::f64::consts::PI / 180.0;
    let (sin, cos) = angle.sin_cos();
    let (dx, dy) = (px - cx, py - cy);
    (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
}

fn floor_div(a: i64, b: i64) -> i64 {
    a.div_euclid(b)
}

fn ceil_div(a: i64, b: i64) -> i64 {
    -((-a).div_euclid(b))
}

fn fit_path(item: &mut Item) {
    let ItemBody::Path { subpaths, .. } = &mut item.body else {
        return;
    };
    let Some([x0, y0, x1, y1]) = path::hull(subpaths) else {
        return;
    };
    let (ox, oy) = (
        i64::from(item.x) * PATH_SCALE,
        i64::from(item.y) * PATH_SCALE,
    );
    // The box in tenths of a millimetre, rounded outwards, then points measured from its corner.
    let left = floor_div(ox + x0, PATH_SCALE);
    let top = floor_div(oy + y0, PATH_SCALE);
    let right = ceil_div(ox + x1, PATH_SCALE);
    let bottom = ceil_div(oy + y1, PATH_SCALE);
    path::shift(subpaths, ox - left * PATH_SCALE, oy - top * PATH_SCALE);
    item.x = to_i32(left);
    item.y = to_i32(top);
    item.w = to_i32((right - left).max(1));
    item.h = to_i32((bottom - top).max(1));
}

fn fit_items(items: &mut Vec<Item>, depth: usize) -> Result<(), DesignError> {
    for item in items.iter_mut() {
        match &mut item.body {
            ItemBody::Path { subpaths, .. } => {
                path::check(subpaths)?;
                fit_path(item);
            }
            ItemBody::Group { children } => {
                if depth >= MAX_GROUP_DEPTH {
                    return Err(DesignError::OverLimit {
                        what: "how deep groups are nested",
                        limit: MAX_GROUP_DEPTH,
                    });
                }
                fit_items(children, depth + 1)?;
                let boxes = children.iter().map(bounds);
                let union = boxes.reduce(|a, b| {
                    [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ]
                });
                if let Some([x0, y0, x1, y1]) = union {
                    item.x = to_i32(x0);
                    item.y = to_i32(y0);
                    item.w = to_i32((x1 - x0).max(1));
                    item.h = to_i32((y1 - y0).max(1));
                }
            }
            _ => {}
        }
    }
    // A group with nothing left in it goes away.
    items.retain(|i| !matches!(&i.body, ItemBody::Group { children } if children.is_empty()));
    Ok(())
}

/// Makes the boxes of paths and groups match what is inside them, updates attached lines, and drops empty groups.
/// Safe to repeat. Refuses a design that nests groups too deep or has a point out of range.
pub fn normalise(design: &mut Design) -> Result<(), DesignError> {
    for page in &mut design.pages {
        fit_items(&mut page.items, 0)?;
        if crate::connect::update_page_connectors(page) {
            fit_items(&mut page.items, 0)?;
        }
    }
    Ok(())
}
