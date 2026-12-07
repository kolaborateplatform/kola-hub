//! Posters engine: the design model (pages, paths, groups, paints), editing with undo, page sizes and templates.
//!
//! Nothing here touches a file path. A design is plain data (`serde`, camelCase); pictures are named
//! by an id the caller understands. Positions and sizes are whole tenths of a millimetre.
//!
//! ```
//! use kh_design::{Command, Design, Editor, Template};
//!
//! let mut editor = Editor::new(Design::from_template(Template::Poster, "Market day")).unwrap();
//! let id = editor.design().pages[0].items[0].id;
//! editor.apply(Command::CopyItem { id }).unwrap();
//! assert!(editor.can_undo());
//! ```

mod adjust;
mod combine;
mod connect;
mod edit;
mod error;
mod model;
mod ops;
mod outline;
mod page;
mod paint;
mod path;
mod pdf;
mod svg;
mod templates;
mod tree;

pub use adjust::{CROP_FULL, MAX_CROP_PAIR, MAX_TONE, MAX_TURN, PictureAdjust};
pub use combine::{CombineMode, MAX_COMBINE_PAIRS};
pub use connect::line_endpoints;
pub use edit::{Command, Editor};
pub use error::DesignError;
pub use model::{
    Align, DESIGN_VERSION, Design, Item, ItemBody, MAX_ALT_CHARS, MAX_DESIGN_ITEMS,
    MAX_DESIGN_JSON_BYTES, MAX_DESIGN_PICTURES, MAX_DESIGN_POINTS, MAX_EXTENT, MAX_GROUP_DEPTH,
    MAX_ITEMS, MAX_NAME_CHARS, MAX_PAGES, MAX_PICTURE_ID_CHARS, MAX_POSITION, MAX_STROKE_WIDTH,
    MAX_TEXT_CHARS, MAX_TEXT_SIZE, MAX_TITLE_CHARS, MIN_POSITION, MIN_TEXT_SIZE, Page, PictureFit,
    walk,
};
pub use ops::{AlignEdge, AlignTo, Axis, ItemProps, OrderTo};
pub use outline::MAX_OUTLINE_SEGMENTS;
pub use page::PageSize;
pub use paint::{Cap, Colour, FillRule, Gradient, Join, MAX_GRADIENT_STOPS, Paint, Stop};
pub use path::{
    MAX_PATH_COORD, MAX_PATH_POINTS, MAX_SUBPATHS, PATH_SCALE, Segment, Subpath, point_count,
};
pub use pdf::{
    MAX_PDF_BYTES, MAX_PDF_PAGE_PICTURE_BYTES, MAX_PDF_PAGE_SVG_BYTES, MAX_PDF_PAGES,
    MAX_PDF_PICTURE_BYTES, MAX_PDF_PICTURE_PIXELS, MAX_PDF_PICTURE_SIDE, PdfWriter,
};
pub use svg::{
    MAX_SVG_DEPTH, MAX_SVG_EXPANDED, MAX_SVG_FILE_BYTES, MAX_SVG_NODES, MAX_SVG_POINTS,
    MAX_SVG_SHAPES, MAX_SVG_SIDE, SvgImport, SvgSkipped, import_svg,
};
pub use templates::{NAME_FIELD, TEXT_MARGIN, Template};
