//! Editing a design with undo and redo. Every change is checked first, so a refused change leaves the
//! design and the history as they were.

use serde::{Deserialize, Serialize};

use crate::combine::{self, CombineMode};
use crate::error::DesignError;
use crate::model::{Design, Item, Page};
use crate::ops::{self, AlignEdge, AlignTo, Axis, Created, ItemProps, OrderTo};
use crate::outline;
use crate::page::PageSize;
use crate::paint::Colour;
use crate::tree;

/// Most steps kept for undo.
const MAX_UNDO: usize = 100;
/// Most memory the undo steps may take, roughly, in bytes.
const MAX_UNDO_WEIGHT: usize = 64 << 20;
/// How far a copy sits down and right of the original.
const COPY_OFFSET: i32 = 50;

/// One change the screens can ask for. Each is one undo step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Command {
    /// Puts a new item in front. It, and anything inside it, gets new ids.
    AddItem {
        /// The new item.
        item: Item,
        /// The page id; the first page when left out.
        #[serde(default)]
        page: Option<u32>,
        /// A group to put it in instead of on the page.
        #[serde(default)]
        parent: Option<u32>,
    },
    /// Replaces an item. Its id stays.
    SetItem {
        /// The item to change.
        id: u32,
        /// The new content.
        item: Item,
    },
    /// Removes an item.
    RemoveItem {
        /// The item to remove.
        id: u32,
    },
    /// Removes several items.
    RemoveItems {
        /// The items to remove.
        ids: Vec<u32>,
    },
    /// Puts a copy of an item in front, a little down and right.
    CopyItem {
        /// The item to copy.
        id: u32,
    },
    /// Puts copies of several items in front, a little down and right. Attached lines copied with
    /// their targets attach to the copies.
    CopyItems {
        /// The items to copy.
        ids: Vec<u32>,
    },
    /// Joins two items on the same page with a new line attached to both.
    ConnectItems {
        /// The item the line starts from.
        from: u32,
        /// The item the line goes to.
        to: u32,
        /// Arrow head at the start end.
        #[serde(default)]
        start_arrow: bool,
        /// Arrow head at the end.
        #[serde(default)]
        end_arrow: bool,
    },
    /// Moves an item in the drawing order.
    OrderItem {
        /// The item to move.
        id: u32,
        /// Where it goes.
        to: OrderTo,
    },
    /// Moves several items in the drawing order.
    OrderItems {
        /// The items to move.
        ids: Vec<u32>,
        /// Where they go.
        to: OrderTo,
    },
    /// Moves items by whole units.
    MoveItems {
        /// The items to move.
        ids: Vec<u32>,
        /// Across, positive to the right.
        dx: i32,
        /// Down, positive downwards.
        dy: i32,
    },
    /// Turns each item about its own middle.
    RotateItems {
        /// The items to turn.
        ids: Vec<u32>,
        /// Tenths of a degree, clockwise.
        by: i32,
    },
    /// Changes name, visibility, lock or turn.
    SetItemProps {
        /// The items to change.
        ids: Vec<u32>,
        /// The fields to change.
        #[serde(flatten)]
        props: ItemProps,
    },
    /// Makes one group of several items.
    GroupItems {
        /// The items to group.
        ids: Vec<u32>,
    },
    /// Takes groups apart.
    UngroupItems {
        /// The groups to take apart.
        ids: Vec<u32>,
    },
    /// Lines items up.
    AlignItems {
        /// The items to line up.
        ids: Vec<u32>,
        /// The edge or middle to line up on.
        edge: AlignEdge,
        /// What to line up to.
        to: AlignTo,
    },
    /// Spreads items evenly.
    DistributeItems {
        /// The items to spread, three or more.
        ids: Vec<u32>,
        /// The direction.
        axis: Axis,
    },
    /// Joins, cuts or overlaps shapes into one path.
    CombineItems {
        /// The shapes to combine, two or more.
        ids: Vec<u32>,
        /// How to combine them.
        mode: CombineMode,
    },
    /// Turns a line, or a path with an outline, into a filled path matching how it is drawn.
    OutlineItem {
        /// The line or stroked path to outline.
        id: u32,
    },
    /// Changes a page.
    SetPage {
        /// The page id; the first page when left out.
        #[serde(default)]
        page: Option<u32>,
        /// The page size.
        size: PageSize,
        /// True to turn the page on its side.
        landscape: bool,
        /// The page colour.
        background: Colour,
        /// The page name, when it changes.
        #[serde(default)]
        name: Option<String>,
    },
    /// Adds an empty page.
    AddPage {
        /// The page id to add after; the end when left out.
        #[serde(default)]
        after: Option<u32>,
        /// The page size.
        size: PageSize,
        /// True to turn the page on its side.
        landscape: bool,
        /// The page colour.
        background: Colour,
    },
    /// Copies a page right after itself.
    DuplicatePage {
        /// The page id.
        page: u32,
    },
    /// Removes a page. The last one stays.
    RemovePage {
        /// The page id.
        page: u32,
    },
    /// Moves a page.
    MovePage {
        /// The page id.
        page: u32,
        /// The new place, from 0.
        to: usize,
    },
    /// Renames the design.
    SetTitle {
        /// The new title.
        title: String,
    },
}

fn change(design: &mut Design, command: Command) -> Result<Created, DesignError> {
    let none = Ok(Vec::new());
    match command {
        Command::AddItem { item, page, parent } => {
            return ops::add_item(design, item, page, parent);
        }
        Command::SetItem { id, item } => ops::set_item(design, id, item)?,
        Command::RemoveItem { id } => ops::remove_items(design, &[id])?,
        Command::RemoveItems { ids } => ops::remove_items(design, &ids)?,
        Command::CopyItem { id } => return ops::copy_item(design, id, COPY_OFFSET),
        Command::CopyItems { ids } => return ops::copy_items(design, &ids, COPY_OFFSET),
        Command::ConnectItems {
            from,
            to,
            start_arrow,
            end_arrow,
        } => return ops::connect_items(design, from, to, start_arrow, end_arrow),
        Command::OrderItem { id, to } => ops::order_items(design, &[id], to)?,
        Command::OrderItems { ids, to } => ops::order_items(design, &ids, to)?,
        Command::MoveItems { ids, dx, dy } => ops::move_items(design, &ids, dx, dy)?,
        Command::RotateItems { ids, by } => ops::rotate_items(design, &ids, by)?,
        Command::SetItemProps { ids, props } => ops::set_props(design, &ids, &props)?,
        Command::GroupItems { ids } => return ops::group_items(design, &ids),
        Command::UngroupItems { ids } => return ops::ungroup_items(design, &ids),
        Command::AlignItems { ids, edge, to } => ops::align_items(design, &ids, edge, to)?,
        Command::DistributeItems { ids, axis } => ops::distribute_items(design, &ids, axis)?,
        Command::CombineItems { ids, mode } => return combine::combine_items(design, &ids, mode),
        Command::OutlineItem { id } => return outline::outline_item(design, id),
        Command::SetPage {
            page,
            size,
            landscape,
            background,
            name,
        } => ops::set_page(design, page, |p| {
            p.size = size;
            p.landscape = landscape;
            p.background = background;
            if let Some(name) = name {
                p.name = name;
            }
        })?,
        Command::AddPage {
            after,
            size,
            landscape,
            background,
        } => return ops::add_page(design, after, Page::new(0, size, landscape, background)),
        Command::DuplicatePage { page } => return ops::duplicate_page(design, page),
        Command::RemovePage { page } => ops::remove_page(design, page)?,
        Command::MovePage { page, to } => ops::move_page(design, page, to)?,
        Command::SetTitle { title } => design.title = title,
    }
    none
}

/// A design plus its undo and redo history.
#[derive(Debug, Clone)]
pub struct Editor {
    design: Design,
    undo: Vec<(Design, usize)>,
    redo: Vec<(Design, usize)>,
    weight: usize,
    created: Created,
}

impl Editor {
    /// Starts editing a design, after tidying and checking it.
    pub fn new(mut design: Design) -> Result<Editor, DesignError> {
        tree::normalise(&mut design)?;
        let weight = design.check_weighed()?;
        Ok(Editor {
            design,
            undo: Vec::new(),
            redo: Vec::new(),
            weight,
            created: Vec::new(),
        })
    }

    /// The design as it is now.
    pub fn design(&self) -> &Design {
        &self.design
    }

    /// The ids the last change made (a new item, group or page). Empty after undo, redo or an unchanged result.
    pub fn created(&self) -> &[u32] {
        &self.created
    }

    /// Makes one change. On an error nothing changes, not even the history. A change that leaves the
    /// design as it was is not kept in the history; the answer is then false.
    pub fn apply(&mut self, command: Command) -> Result<bool, DesignError> {
        let mut next = self.design.clone();
        let created = change(&mut next, command)?;
        tree::normalise(&mut next)?;
        let weight = next.check_weighed()?;
        if next == self.design {
            self.created.clear();
            return Ok(false);
        }
        let before = std::mem::replace(&mut self.design, next);
        self.undo.push((before, self.weight));
        self.weight = weight;
        self.redo.clear();
        self.trim();
        self.created = created;
        Ok(true)
    }

    /// Drops the oldest steps while there are too many, or they take too much memory. The newest stays.
    fn trim(&mut self) {
        let mut total: usize = self.undo.iter().map(|(_, w)| w).sum();
        while self.undo.len() > MAX_UNDO || (self.undo.len() > 1 && total > MAX_UNDO_WEIGHT) {
            total -= self.undo.remove(0).1;
        }
    }

    /// Steps back one change. Returns false when there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        self.created.clear();
        match self.undo.pop() {
            Some((previous, weight)) => {
                let now = std::mem::replace(&mut self.design, previous);
                self.redo.push((now, self.weight));
                self.weight = weight;
                true
            }
            None => false,
        }
    }

    /// Steps forward again. Returns false when there is nothing to redo.
    pub fn redo(&mut self) -> bool {
        self.created.clear();
        match self.redo.pop() {
            Some((next, weight)) => {
                let now = std::mem::replace(&mut self.design, next);
                self.undo.push((now, self.weight));
                self.weight = weight;
                true
            }
            None => false,
        }
    }

    /// Whether [`Editor::undo`] would do something.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether [`Editor::redo`] would do something.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}
