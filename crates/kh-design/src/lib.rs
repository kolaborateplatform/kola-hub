//! Posters engine: a one page design model, editing with undo, page sizes and templates.
//!
//! Nothing here touches a file path. A design is plain data (`serde`, camelCase); pictures are named
//! by an id the caller understands. Positions and sizes are whole tenths of a millimetre.
//!
//! ```
//! use kh_design::{Command, Design, Editor, Template};
//!
//! let mut editor = Editor::new(Design::from_template(Template::Poster, "Market day")).unwrap();
//! let id = editor.design().items[0].id;
//! editor.apply(Command::CopyItem { id }).unwrap();
//! assert!(editor.can_undo());
//! ```

mod edit;
mod error;
mod model;
mod page;
mod pdf;
mod templates;

pub use edit::{Command, Editor, OrderTo};
pub use error::DesignError;
pub use model::{
    Align, Colour, DESIGN_VERSION, Design, Item, ItemBody, MAX_ALT_CHARS, MAX_DESIGN_JSON_BYTES,
    MAX_DESIGN_PICTURES, MAX_EXTENT, MAX_ITEMS, MAX_PICTURE_ID_CHARS, MAX_POSITION,
    MAX_STROKE_WIDTH, MAX_TEXT_CHARS, MAX_TEXT_SIZE, MAX_TITLE_CHARS, MIN_POSITION, MIN_TEXT_SIZE,
    PictureFit,
};
pub use page::PageSize;
pub use pdf::{
    MAX_JPEG_BYTES, MAX_JPEG_PIXELS, MAX_JPEG_SIDE, MAX_PDF_BYTES, MAX_PDF_PAGES, PdfWriter,
    jpeg_size,
};
pub use templates::{NAME_FIELD, TEXT_MARGIN, Template};
