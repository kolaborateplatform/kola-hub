//! The multi-item commands: move, turn, group, ungroup, align, distribute, reorder, remove and the
//! page commands. Each works on a copy of the design the editor then checks, so a refusal changes nothing.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::connect::{remap_attachments, validate_attachments};
use crate::error::DesignError;
use crate::model::{Design, Item, ItemBody, MAX_POSITION, Page};
use crate::paint::{Cap, Colour};
use crate::tree::{
    Loc, bounds, item_mut, list_mut, locate, next_item_id, next_page_id, renumber_with_map,
    translate, turn_point,
};

/// Where an item goes in the drawing order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OrderTo {
    /// In front of everything.
    Front,
    /// Behind everything.
    Back,
    /// One step towards the front.
    Forward,
    /// One step towards the back.
    Backward,
}

/// Which edge or middle items line up on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AlignEdge {
    /// Left edges.
    Left,
    /// Middles, across.
    CenterX,
    /// Right edges.
    Right,
    /// Top edges.
    Top,
    /// Middles, down.
    CenterY,
    /// Bottom edges.
    Bottom,
}

/// What items line up to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AlignTo {
    /// The box holding all the chosen items.
    Selection,
    /// The page the items are on.
    Page,
}

/// The direction items are spread in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Axis {
    /// Across the page.
    Horizontal,
    /// Down the page.
    Vertical,
}

/// Fields to change on several items at once. A field left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemProps {
    /// The new name.
    pub name: Option<String>,
    /// Hide or show.
    pub hidden: Option<bool>,
    /// Lock or unlock.
    pub locked: Option<bool>,
    /// The new turn, in tenths of a degree from 0 to 3599.
    pub rotation: Option<i32>,
}

/// Ids made by a command, in the order made.
pub type Created = Vec<u32>;

fn bad(reason: &'static str) -> DesignError {
    DesignError::Invalid(reason)
}

fn locate_or(design: &Design, id: u32) -> Result<Loc, DesignError> {
    locate(design, id).ok_or(DesignError::NoSuchItem(id))
}

/// Checks the ids exist, drops repeats and anything inside another chosen group, and keeps the order given.
fn outermost(design: &Design, ids: &[u32]) -> Result<Vec<(u32, Loc)>, DesignError> {
    if ids.is_empty() {
        return Err(bad("no items were chosen"));
    }
    let mut found: Vec<(u32, Loc)> = Vec::new();
    for &id in ids {
        if found.iter().all(|(seen, _)| *seen != id) {
            found.push((id, locate_or(design, id)?));
        }
    }
    let chosen: Vec<u32> = found.iter().map(|(id, _)| *id).collect();
    found.retain(|(_, loc)| loc.ancestors.iter().all(|a| !chosen.contains(a)));
    Ok(found)
}

pub(crate) fn unlocked(design: &Design, ids: &[u32]) -> Result<Vec<(u32, Loc)>, DesignError> {
    let found = outermost(design, ids)?;
    if let Some((id, _)) = found.iter().find(|(_, loc)| loc.locked) {
        return Err(DesignError::Locked(*id));
    }
    Ok(found)
}

pub(crate) fn item_ref(design: &Design, id: u32) -> Result<&Item, DesignError> {
    let loc = locate_or(design, id)?;
    let mut items: &[Item] = &design.pages[loc.page].items;
    for ancestor in &loc.ancestors {
        let group = items
            .iter()
            .find(|i| i.id == *ancestor)
            .ok_or_else(|| bad("a group went missing"))?;
        items = group.children();
    }
    items.get(loc.index).ok_or(DesignError::NoSuchItem(id))
}

/// Moves the chosen items.
pub fn move_items(design: &mut Design, ids: &[u32], dx: i32, dy: i32) -> Result<(), DesignError> {
    for (id, _) in unlocked(design, ids)? {
        if let Some(item) = item_mut(design, id) {
            translate(item, i64::from(dx), i64::from(dy));
        }
    }
    Ok(())
}

/// Turns each chosen item by `by` tenths of a degree about its own middle.
pub fn rotate_items(design: &mut Design, ids: &[u32], by: i32) -> Result<(), DesignError> {
    for (id, _) in unlocked(design, ids)? {
        if let Some(item) = item_mut(design, id) {
            item.rotation =
                i32::try_from((i64::from(item.rotation) + i64::from(by)).rem_euclid(3600))
                    .unwrap_or(0);
        }
    }
    Ok(())
}

/// Changes name, visibility, lock and turn of the chosen items.
pub fn set_props(design: &mut Design, ids: &[u32], props: &ItemProps) -> Result<(), DesignError> {
    if ids.is_empty() {
        return Err(bad("no items were chosen"));
    }
    for &id in ids {
        let loc = locate_or(design, id)?;
        if props.rotation.is_some() && loc.locked {
            return Err(DesignError::Locked(id));
        }
    }
    for &id in ids {
        if let Some(item) = item_mut(design, id) {
            if let Some(name) = &props.name {
                item.name.clone_from(name);
            }
            if let Some(hidden) = props.hidden {
                item.hidden = hidden;
            }
            if let Some(locked) = props.locked {
                item.locked = locked;
            }
            if let Some(rotation) = props.rotation {
                item.rotation = rotation;
            }
        }
    }
    Ok(())
}

/// Removes the chosen items. Groups left with nothing in them go too, when the design is tidied.
pub fn remove_items(design: &mut Design, ids: &[u32]) -> Result<(), DesignError> {
    for (id, _) in unlocked(design, ids)? {
        // Locations shift as items go, so find each one again.
        let loc = locate_or(design, id)?;
        let list =
            list_mut(design, loc.page, loc.parent).ok_or_else(|| bad("a group went missing"))?;
        list.remove(loc.index);
    }
    Ok(())
}

/// Puts a copy of an item at the front of its own page or group.
pub fn copy_item(design: &mut Design, id: u32, offset: i32) -> Result<Created, DesignError> {
    copy_items(design, &[id], offset)
}

/// Puts copies of the chosen items at the front of their own page or group. Lines copied together
/// with their targets attach to the copies; lines copied without a target detach from it.
pub fn copy_items(design: &mut Design, ids: &[u32], offset: i32) -> Result<Created, DesignError> {
    let found = outermost(design, ids)?;
    for &(id, ref loc) in &found {
        if loc.ancestor_locked {
            return Err(DesignError::Locked(id));
        }
    }
    let mut next = next_item_id(design)?;
    let mut id_map = HashMap::new();
    let mut copies: Vec<(usize, Option<u32>, u32, Item)> = Vec::with_capacity(found.len());
    for &(id, ref loc) in &found {
        let mut copy = item_ref(design, id)?.clone();
        let new_id = renumber_with_map(&mut copy, &mut next, &mut id_map)?;
        copies.push((loc.page, loc.parent, new_id, copy));
    }
    // A copy never leaves the allowed positions; shift every copied item by the same amount.
    let room = |at: i32| i64::from(offset).min((i64::from(MAX_POSITION) - i64::from(at)).max(0));
    let dx = copies
        .iter()
        .map(|(_, _, _, c)| room(c.x))
        .min()
        .unwrap_or(0);
    let dy = copies
        .iter()
        .map(|(_, _, _, c)| room(c.y))
        .min()
        .unwrap_or(0);
    let mut created = Vec::with_capacity(copies.len());
    for (page, parent, new_id, mut copy) in copies {
        remap_attachments(&mut copy, &id_map);
        translate(&mut copy, dx, dy);
        let list = list_mut(design, page, parent).ok_or_else(|| bad("a group went missing"))?;
        list.push(copy);
        created.push(new_id);
    }
    Ok(created)
}

/// Connects two items on the same page with a new line attached to both.
pub fn connect_items(
    design: &mut Design,
    from: u32,
    to: u32,
    start_arrow: bool,
    end_arrow: bool,
) -> Result<Created, DesignError> {
    if from == to {
        return Err(bad("choose two different items to connect"));
    }
    let from_loc = locate_or(design, from)?;
    let to_loc = locate_or(design, to)?;
    if from_loc.page != to_loc.page {
        return Err(bad("the items are on different pages"));
    }
    if matches!(item_ref(design, from)?.body, ItemBody::Line { .. })
        || matches!(item_ref(design, to)?.body, ItemBody::Line { .. })
    {
        return Err(bad("a line cannot be attached to another line"));
    }
    let parent = if from_loc.parent == to_loc.parent {
        if let Some(group_id) = from_loc.parent
            && locate_or(design, group_id)?.locked
        {
            return Err(DesignError::Locked(group_id));
        }
        from_loc.parent
    } else {
        None
    };
    let new_id = next_item_id(design)?;
    let line = Item::new(
        new_id,
        [0, 0, 1, 0],
        ItemBody::Line {
            color: Colour::GreenDark,
            stroke_width: 16,
            flip: false,
            reverse: false,
            cap: Cap::Round,
            from: Some(from),
            to: Some(to),
            start_arrow,
            end_arrow,
        },
    );
    let list =
        list_mut(design, from_loc.page, parent).ok_or_else(|| bad("a group went missing"))?;
    list.push(line);
    Ok(vec![new_id])
}

/// Adds an item, with new ids, to the front of a page or group.
pub fn add_item(
    design: &mut Design,
    mut item: Item,
    page: Option<u32>,
    parent: Option<u32>,
) -> Result<Created, DesignError> {
    let mut next = next_item_id(design)?;
    let mut id_map = HashMap::new();
    let new_id = renumber_with_map(&mut item, &mut next, &mut id_map)?;
    // If a group with internal connectors is added, point them at the new child ids; keep links to existing items.
    fn remap_internal(item: &mut Item, id_map: &HashMap<u32, u32>) {
        match &mut item.body {
            ItemBody::Line { from, to, .. } => {
                if let Some(old) = *from
                    && let Some(&mapped) = id_map.get(&old)
                {
                    *from = Some(mapped);
                }
                if let Some(old) = *to
                    && let Some(&mapped) = id_map.get(&old)
                {
                    *to = Some(mapped);
                }
            }
            ItemBody::Group { children } => {
                for child in children {
                    remap_internal(child, id_map);
                }
            }
            _ => {}
        }
    }
    remap_internal(&mut item, &id_map);
    let (page_at, parent) = match parent {
        Some(group) => {
            let loc = locate_or(design, group)?;
            if loc.locked {
                return Err(DesignError::Locked(group));
            }
            (loc.page, Some(group))
        }
        None => {
            let at = match page {
                None => 0,
                Some(id) => design
                    .pages
                    .iter()
                    .position(|p| p.id == id)
                    .ok_or(DesignError::NoSuchPage(id))?,
            };
            (at, None)
        }
    };
    let list = list_mut(design, page_at, parent).ok_or_else(|| bad("that item is not a group"))?;
    list.push(item);
    let added = item_ref(design, new_id)?.clone();
    validate_attachments(design, &added, page_at)?;
    Ok(vec![new_id])
}

/// Replaces an item, keeping its id and its place.
pub fn set_item(design: &mut Design, id: u32, mut item: Item) -> Result<(), DesignError> {
    let loc = locate_or(design, id)?;
    if loc.locked {
        return Err(DesignError::Locked(id));
    }
    item.id = id;
    let list = list_mut(design, loc.page, loc.parent).ok_or_else(|| bad("a group went missing"))?;
    list[loc.index] = item;
    let updated = item_ref(design, id)?.clone();
    validate_attachments(design, &updated, loc.page)?;
    Ok(())
}

/// Moves the chosen items in the drawing order, within their own page or group.
pub fn order_items(design: &mut Design, ids: &[u32], to: OrderTo) -> Result<(), DesignError> {
    let found = unlocked(design, ids)?;
    let mut containers: Vec<(usize, Option<u32>)> = Vec::new();
    for (_, loc) in &found {
        if !containers.contains(&(loc.page, loc.parent)) {
            containers.push((loc.page, loc.parent));
        }
    }
    for (page, parent) in containers {
        let chosen: Vec<u32> = found
            .iter()
            .filter(|(_, l)| (l.page, l.parent) == (page, parent))
            .map(|(id, _)| *id)
            .collect();
        let list = list_mut(design, page, parent).ok_or_else(|| bad("a group went missing"))?;
        reorder(list, &chosen, to);
    }
    Ok(())
}

fn reorder(list: &mut Vec<Item>, chosen: &[u32], to: OrderTo) {
    let picked = |i: &Item| chosen.contains(&i.id);
    match to {
        OrderTo::Front | OrderTo::Back => {
            let (mut moved, mut rest): (Vec<Item>, Vec<Item>) =
                std::mem::take(list).into_iter().partition(|i| picked(i));
            if to == OrderTo::Front {
                rest.append(&mut moved);
                *list = rest;
            } else {
                moved.append(&mut rest);
                *list = moved;
            }
        }
        OrderTo::Forward => {
            for i in (0..list.len().saturating_sub(1)).rev() {
                if picked(&list[i]) && !picked(&list[i + 1]) {
                    list.swap(i, i + 1);
                }
            }
        }
        OrderTo::Backward => {
            for i in 1..list.len() {
                if picked(&list[i]) && !picked(&list[i - 1]) {
                    list.swap(i, i - 1);
                }
            }
        }
    }
}

/// Makes one group of the chosen items, where the front-most of them was.
pub fn group_items(design: &mut Design, ids: &[u32]) -> Result<Created, DesignError> {
    let found = unlocked(design, ids)?;
    let first = &found[0].1;
    if found
        .iter()
        .any(|(_, l)| (l.page, l.parent) != (first.page, first.parent))
    {
        return Err(bad(
            "items can only be grouped when they are on the same page and in the same group",
        ));
    }
    let (page, parent) = (first.page, first.parent);
    let chosen: Vec<u32> = found.iter().map(|(id, _)| *id).collect();
    let group_id = next_item_id(design)?;
    let list = list_mut(design, page, parent).ok_or_else(|| bad("a group went missing"))?;
    let front = list
        .iter()
        .rposition(|i| chosen.contains(&i.id))
        .unwrap_or(0);
    // Position the group takes once the chosen items are lifted out.
    let at = front + 1 - chosen.len();
    let (children, rest): (Vec<Item>, Vec<Item>) = std::mem::take(list)
        .into_iter()
        .partition(|i| chosen.contains(&i.id));
    *list = rest;
    let group = Item::new(group_id, [0, 0, 1, 1], ItemBody::Group { children });
    list.insert(at.min(list.len()), group);
    Ok(vec![group_id])
}

/// Replaces each chosen group by its children, which keep how they look.
pub fn ungroup_items(design: &mut Design, ids: &[u32]) -> Result<Created, DesignError> {
    if ids.is_empty() {
        return Err(bad("no items were chosen"));
    }
    let mut made = Vec::new();
    for &id in ids {
        let loc = locate_or(design, id)?;
        if loc.locked {
            return Err(DesignError::Locked(id));
        }
        let group = item_ref(design, id)?.clone();
        let ItemBody::Group { children } = group.body else {
            return Err(bad("only groups can be ungrouped"));
        };
        let (cx, cy) = (
            f64::from(group.x) + f64::from(group.w) / 2.0,
            f64::from(group.y) + f64::from(group.h) / 2.0,
        );
        let children: Vec<Item> = children
            .into_iter()
            .map(|child| release(child, group.rotation, (cx, cy), group.hidden))
            .collect();
        made.extend(children.iter().map(|c| c.id));
        let list =
            list_mut(design, loc.page, loc.parent).ok_or_else(|| bad("a group went missing"))?;
        list.splice(loc.index..=loc.index, children);
    }
    Ok(made)
}

/// A child as it looks once the group around it is gone: turned and placed as the group turned it.
fn release(mut child: Item, rotation: i32, (cx, cy): (f64, f64), hidden: bool) -> Item {
    if rotation != 0 {
        let (mx, my) = turn_point(
            f64::from(child.x) + f64::from(child.w) / 2.0,
            f64::from(child.y) + f64::from(child.h) / 2.0,
            cx,
            cy,
            rotation,
        );
        let (nx, ny) = (mx - f64::from(child.w) / 2.0, my - f64::from(child.h) / 2.0);
        let (dx, dy) = (
            nx.round() as i64 - i64::from(child.x),
            ny.round() as i64 - i64::from(child.y),
        );
        translate(&mut child, dx, dy);
        child.rotation = (child.rotation + rotation).rem_euclid(3600);
    }
    child.hidden |= hidden;
    child
}

fn shared_page(found: &[(u32, Loc)]) -> Result<usize, DesignError> {
    let page = found[0].1.page;
    if found.iter().any(|(_, l)| l.page != page) {
        return Err(bad("the items are on different pages"));
    }
    if found.iter().any(|(_, l)| l.turned) {
        return Err(bad(
            "items inside a turned group cannot be lined up; ungroup first",
        ));
    }
    Ok(page)
}

/// Lines the chosen items up on an edge or a middle.
pub fn align_items(
    design: &mut Design,
    ids: &[u32],
    edge: AlignEdge,
    to: AlignTo,
) -> Result<(), DesignError> {
    let found = unlocked(design, ids)?;
    let page = shared_page(&found)?;
    let boxes: Vec<[i64; 4]> = found
        .iter()
        .map(|(id, _)| item_ref(design, *id).map(bounds))
        .collect::<Result<_, _>>()?;
    let target = match to {
        AlignTo::Page => {
            let (w, h) = design.pages[page].dimensions();
            [0, 0, i64::from(w), i64::from(h)]
        }
        AlignTo::Selection => boxes
            .iter()
            .copied()
            .reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            })
            .unwrap_or([0; 4]),
    };
    for ((id, _), b) in found.iter().zip(&boxes) {
        let (dx, dy) = match edge {
            AlignEdge::Left => (target[0] - b[0], 0),
            AlignEdge::Right => (target[2] - b[2], 0),
            AlignEdge::CenterX => ((target[0] + target[2] - b[0] - b[2]) / 2, 0),
            AlignEdge::Top => (0, target[1] - b[1]),
            AlignEdge::Bottom => (0, target[3] - b[3]),
            AlignEdge::CenterY => (0, (target[1] + target[3] - b[1] - b[3]) / 2),
        };
        if let Some(item) = item_mut(design, *id) {
            translate(item, dx, dy);
        }
    }
    Ok(())
}

/// Spreads three or more items so the gaps between them are equal. The outer two stay.
pub fn distribute_items(design: &mut Design, ids: &[u32], axis: Axis) -> Result<(), DesignError> {
    let found = unlocked(design, ids)?;
    if found.len() < 3 {
        return Err(bad("spreading needs three items or more"));
    }
    shared_page(&found)?;
    let (lo, hi) = match axis {
        Axis::Horizontal => (0, 2),
        Axis::Vertical => (1, 3),
    };
    let mut boxes: Vec<(u32, [i64; 4])> = found
        .iter()
        .map(|(id, _)| item_ref(design, *id).map(|i| (*id, bounds(i))))
        .collect::<Result<_, _>>()?;
    boxes.sort_by_key(|(id, b)| (b[lo], b[hi], *id));
    let first = boxes[0].1[lo];
    let last = boxes[boxes.len() - 1].1[hi];
    let sizes: i64 = boxes.iter().map(|(_, b)| b[hi] - b[lo]).sum();
    let gaps = i64::try_from(boxes.len() - 1).unwrap_or(1);
    let room = last - first - sizes;
    for (n, (id, b)) in boxes.iter().enumerate() {
        let before: i64 = boxes[..n].iter().map(|(_, bb)| bb[hi] - bb[lo]).sum();
        let want = first + before + room * i64::try_from(n).unwrap_or(0) / gaps;
        let delta = want - b[lo];
        if let Some(item) = item_mut(design, *id) {
            match axis {
                Axis::Horizontal => translate(item, delta, 0),
                Axis::Vertical => translate(item, 0, delta),
            }
        }
    }
    Ok(())
}

fn page_at(design: &Design, id: u32) -> Result<usize, DesignError> {
    design
        .pages
        .iter()
        .position(|p| p.id == id)
        .ok_or(DesignError::NoSuchPage(id))
}

/// Changes a page. `page` of `None` means the first page.
pub fn set_page(
    design: &mut Design,
    page: Option<u32>,
    change: impl FnOnce(&mut Page),
) -> Result<(), DesignError> {
    let at = page.map_or(Ok(0), |id| page_at(design, id))?;
    change(&mut design.pages[at]);
    Ok(())
}

/// Adds an empty page after page `after`, or at the end.
pub fn add_page(
    design: &mut Design,
    after: Option<u32>,
    blank: Page,
) -> Result<Created, DesignError> {
    let at = after.map_or(Ok(design.pages.len()), |id| {
        page_at(design, id).map(|i| i + 1)
    })?;
    let mut page = blank;
    page.id = next_page_id(design)?;
    let id = page.id;
    design.pages.insert(at, page);
    Ok(vec![id])
}

/// Copies a page, with new item ids, right after it.
pub fn duplicate_page(design: &mut Design, id: u32) -> Result<Created, DesignError> {
    let at = page_at(design, id)?;
    let mut page = design.pages[at].clone();
    page.id = next_page_id(design)?;
    let mut next = next_item_id(design)?;
    let mut id_map = HashMap::new();
    for item in &mut page.items {
        renumber_with_map(item, &mut next, &mut id_map)?;
    }
    for item in &mut page.items {
        remap_attachments(item, &id_map);
    }
    let new_id = page.id;
    design.pages.insert(at + 1, page);
    Ok(vec![new_id])
}

/// Removes a page. The last page stays.
pub fn remove_page(design: &mut Design, id: u32) -> Result<(), DesignError> {
    let at = page_at(design, id)?;
    if design.pages.len() == 1 {
        return Err(bad("a design keeps at least one page"));
    }
    design.pages.remove(at);
    Ok(())
}

/// Moves a page to position `to`, counting from 0.
pub fn move_page(design: &mut Design, id: u32, to: usize) -> Result<(), DesignError> {
    let at = page_at(design, id)?;
    if to >= design.pages.len() {
        return Err(bad("there is no such place in the page order"));
    }
    let page = design.pages.remove(at);
    design.pages.insert(to, page);
    Ok(())
}
