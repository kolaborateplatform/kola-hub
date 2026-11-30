//! Editing a deck with undo and redo. Every change is checked first, so a refused change leaves
//! the deck and the history as they were.

use serde::{Deserialize, Serialize};

use crate::error::SlidesError;
use crate::model::{Deck, Layout, MAX_SLIDES, Slide};

/// Most steps kept for undo.
const MAX_UNDO: usize = 100;

/// One change the screens can ask for. Slide numbers count from 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Command {
    /// Adds an empty slide at `index`, or at the end when `index` is left out.
    #[serde(rename_all = "camelCase")]
    AddSlide {
        /// Where the new slide goes.
        index: Option<usize>,
        /// How the new slide is arranged.
        layout: Layout,
    },
    /// Puts a finished slide at `index`, or at the end when `index` is left out. It gets a new id.
    #[serde(rename_all = "camelCase")]
    InsertSlide {
        /// Where the new slide goes.
        index: Option<usize>,
        /// The content of the new slide.
        slide: Slide,
    },
    /// Removes a slide. The last slide cannot be removed.
    #[serde(rename_all = "camelCase")]
    RemoveSlide {
        /// The slide to remove.
        index: usize,
    },
    /// Puts a copy of a slide, notes included, right after it.
    #[serde(rename_all = "camelCase")]
    CopySlide {
        /// The slide to copy.
        index: usize,
    },
    /// Moves a slide to a new place.
    #[serde(rename_all = "camelCase")]
    MoveSlide {
        /// Where the slide is now.
        from: usize,
        /// Where it should end up.
        to: usize,
    },
    /// Replaces a slide's content. Its id stays.
    #[serde(rename_all = "camelCase")]
    SetSlide {
        /// The slide to change.
        index: usize,
        /// The new content.
        slide: Slide,
    },
    /// Renames the deck.
    #[serde(rename_all = "camelCase")]
    SetTitle {
        /// The new deck title.
        title: String,
    },
}

/// A deck plus its undo and redo history.
#[derive(Debug, Clone)]
pub struct Editor {
    deck: Deck,
    undo: Vec<Deck>,
    redo: Vec<Deck>,
}

fn next_id(deck: &Deck) -> u32 {
    deck.slides
        .iter()
        .map(|s| s.id)
        .max()
        .map_or(1, |m| m.saturating_add(1))
}

fn slot(deck: &Deck, index: usize) -> Result<usize, SlidesError> {
    if index < deck.slides.len() {
        Ok(index)
    } else {
        Err(SlidesError::NoSuchSlide(index))
    }
}

fn change(deck: &mut Deck, command: Command) -> Result<(), SlidesError> {
    match command {
        Command::AddSlide { index, layout } => {
            if deck.slides.len() >= MAX_SLIDES {
                return Err(SlidesError::OverLimit {
                    what: "the number of slides",
                    limit: MAX_SLIDES,
                });
            }
            let at = index.unwrap_or(deck.slides.len()).min(deck.slides.len());
            let id = next_id(deck);
            deck.slides.insert(at, Slide::new(id, layout));
        }
        Command::InsertSlide { index, mut slide } => {
            if deck.slides.len() >= MAX_SLIDES {
                return Err(SlidesError::OverLimit {
                    what: "the number of slides",
                    limit: MAX_SLIDES,
                });
            }
            let at = index.unwrap_or(deck.slides.len()).min(deck.slides.len());
            slide.id = next_id(deck);
            deck.slides.insert(at, slide);
        }
        Command::RemoveSlide { index } => {
            let at = slot(deck, index)?;
            if deck.slides.len() == 1 {
                return Err(SlidesError::NoSlides);
            }
            deck.slides.remove(at);
        }
        Command::CopySlide { index } => {
            let at = slot(deck, index)?;
            let mut copy = deck.slides[at].clone();
            copy.id = next_id(deck);
            deck.slides.insert(at + 1, copy);
        }
        Command::MoveSlide { from, to } => {
            let from = slot(deck, from)?;
            let to = slot(deck, to)?;
            let slide = deck.slides.remove(from);
            deck.slides.insert(to, slide);
        }
        Command::SetSlide { index, mut slide } => {
            let at = slot(deck, index)?;
            slide.id = deck.slides[at].id;
            deck.slides[at] = slide;
        }
        Command::SetTitle { title } => deck.title = title,
    }
    Ok(())
}

impl Editor {
    /// Starts editing a deck, after checking it.
    pub fn new(deck: Deck) -> Result<Editor, SlidesError> {
        deck.check()?;
        Ok(Editor {
            deck,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    /// The deck as it is now.
    pub fn deck(&self) -> &Deck {
        &self.deck
    }

    /// Makes one change. On an error nothing changes, not even the history.
    pub fn apply(&mut self, command: Command) -> Result<(), SlidesError> {
        let mut next = self.deck.clone();
        change(&mut next, command)?;
        next.check()?;
        if self.undo.len() == MAX_UNDO {
            self.undo.remove(0);
        }
        self.undo.push(std::mem::replace(&mut self.deck, next));
        self.redo.clear();
        Ok(())
    }

    /// Steps back one change. Returns false when there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(previous) => {
                self.redo.push(std::mem::replace(&mut self.deck, previous));
                true
            }
            None => false,
        }
    }

    /// Steps forward again. Returns false when there is nothing to redo.
    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.deck, next));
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
