//! Slides engine: a deck model, editing with undo, text fitting for 16:9 and a PowerPoint writer.
//!
//! Nothing here touches a file path. A deck is plain data (`serde`, camelCase); pictures are
//! passed in as bytes under an id; readers take `Read` and writers take `Write`.
//!
//! ```
//! use kh_slides::{Command, Deck, Editor, Layout, Pictures, write_pptx};
//!
//! let mut editor = Editor::new(Deck::new("Harvest plan")).unwrap();
//! editor.apply(Command::AddSlide { index: None, layout: Layout::Bullets }).unwrap();
//! let mut file = Vec::new();
//! let report = write_pptx(editor.deck(), &Pictures::new(), &mut file).unwrap();
//! assert_eq!(report.slides, 2);
//! assert!(file.starts_with(b"PK"));
//! ```
//!
//! The writer's package layout and slide XML began as `hq-suite-slides` (MIT, see
//! `docs/PROVENANCE.md` and `LICENSE-HQ-MIT`).

pub mod brand;
mod edit;
mod error;
mod fit;
mod model;
mod picture;
mod pptx;

pub use edit::{Command, Editor};
pub use error::SlidesError;
pub use fit::{Fit, Rect, body_rects, fit_slide, title_rect};
pub use model::{
    DECK_VERSION, Deck, Layout, MAX_ALT_CHARS, MAX_CELL_CHARS, MAX_DECK_JSON_BYTES, MAX_LINE_CHARS,
    MAX_LINES, MAX_NOTES_CHARS, MAX_PICTURE_ID_CHARS, MAX_SLIDES, MAX_TABLE_COLS, MAX_TABLE_ROWS,
    MAX_TITLE_CHARS, PictureRef, Slide,
};
pub use picture::{
    MAX_PICTURE_BYTES, MAX_PICTURE_PIXELS, MAX_PICTURE_SIDE, MAX_TOTAL_PICTURE_BYTES, Picture,
    PictureKind,
};
pub use pptx::{
    LeftOut, LeftOutKind, MAX_PPTX_BYTES, Pictures, PptxImport, WriteReport, read_pptx, write_pptx,
};
