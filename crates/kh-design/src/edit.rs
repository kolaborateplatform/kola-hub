//! Editing a design with undo and redo. Every change is checked first, so a refused change leaves the
//! design and the history as they were.

use serde::{Deserialize, Serialize};

use crate::error::DesignError;
use crate::model::{Colour, Design, Item, MAX_ITEMS, MAX_POSITION};
use crate::page::PageSize;

/// Most steps kept for undo.
const MAX_UNDO: usize = 100;
/// How far a copy sits down and right of the original.
const COPY_OFFSET: i32 = 50;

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

/// One change the screens can ask for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Command {
    /// Puts a new item in front. It gets a new id.
    AddItem {
        /// The new item.
        item: Item,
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
    /// Puts a copy of an item in front, a little down and right.
    CopyItem {
        /// The item to copy.
        id: u32,
    },
    /// Moves an item in the drawing order.
    OrderItem {
        /// The item to move.
        id: u32,
        /// Where it goes.
        to: OrderTo,
    },
    /// Changes the page.
    SetPage {
        /// The page size.
        size: PageSize,
        /// True to turn the page on its side.
        landscape: bool,
        /// The page colour.
        background: Colour,
    },
    /// Renames the design.
    SetTitle {
        /// The new title.
        title: String,
    },
}

/// A design plus its undo and redo history.
#[derive(Debug, Clone)]
pub struct Editor {
    design: Design,
    undo: Vec<Design>,
    redo: Vec<Design>,
}

fn next_id(design: &Design) -> Result<u32, DesignError> {
    let most = design.items.iter().map(|i| i.id).max();
    match most {
        None => Ok(1),
        Some(m) => m.checked_add(1).ok_or(DesignError::OverLimit {
            what: "the number of items ever added",
            limit: MAX_ITEMS,
        }),
    }
}

fn slot(design: &Design, id: u32) -> Result<usize, DesignError> {
    design
        .items
        .iter()
        .position(|i| i.id == id)
        .ok_or(DesignError::NoSuchItem(id))
}

fn reorder(design: &mut Design, at: usize, to: OrderTo) {
    let last = design.items.len() - 1;
    match to {
        OrderTo::Front => {
            let item = design.items.remove(at);
            design.items.push(item);
        }
        OrderTo::Back => {
            let item = design.items.remove(at);
            design.items.insert(0, item);
        }
        OrderTo::Forward if at < last => design.items.swap(at, at + 1),
        OrderTo::Backward if at > 0 => design.items.swap(at, at - 1),
        OrderTo::Forward | OrderTo::Backward => {}
    }
}

fn change(design: &mut Design, command: Command) -> Result<(), DesignError> {
    match command {
        Command::AddItem { mut item } => {
            item.id = next_id(design)?;
            design.items.push(item);
        }
        Command::SetItem { id, mut item } => {
            let at = slot(design, id)?;
            item.id = id;
            design.items[at] = item;
        }
        Command::RemoveItem { id } => {
            let at = slot(design, id)?;
            design.items.remove(at);
        }
        Command::CopyItem { id } => {
            let mut copy = design.items[slot(design, id)?].clone();
            copy.id = next_id(design)?;
            copy.x = copy.x.saturating_add(COPY_OFFSET).min(MAX_POSITION);
            copy.y = copy.y.saturating_add(COPY_OFFSET).min(MAX_POSITION);
            design.items.push(copy);
        }
        Command::OrderItem { id, to } => {
            let at = slot(design, id)?;
            reorder(design, at, to);
        }
        Command::SetPage {
            size,
            landscape,
            background,
        } => {
            design.size = size;
            design.landscape = landscape;
            design.background = background;
        }
        Command::SetTitle { title } => design.title = title,
    }
    Ok(())
}

impl Editor {
    /// Starts editing a design, after checking it.
    pub fn new(design: Design) -> Result<Editor, DesignError> {
        design.check()?;
        Ok(Editor {
            design,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    /// The design as it is now.
    pub fn design(&self) -> &Design {
        &self.design
    }

    /// Makes one change. On an error nothing changes, not even the history. A change that leaves the
    /// design as it was is not kept in the history; the answer is then false.
    pub fn apply(&mut self, command: Command) -> Result<bool, DesignError> {
        let mut next = self.design.clone();
        change(&mut next, command)?;
        next.check()?;
        if next == self.design {
            return Ok(false);
        }
        if self.undo.len() == MAX_UNDO {
            self.undo.remove(0);
        }
        self.undo.push(std::mem::replace(&mut self.design, next));
        self.redo.clear();
        Ok(true)
    }

    /// Steps back one change. Returns false when there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(previous) => {
                self.redo
                    .push(std::mem::replace(&mut self.design, previous));
                true
            }
            None => false,
        }
    }

    /// Steps forward again. Returns false when there is nothing to redo.
    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.design, next));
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
