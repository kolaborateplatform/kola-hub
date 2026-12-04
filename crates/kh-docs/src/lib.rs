//! Docs engine: the document model, Markdown in and out, outline, word count, find and replace,
//! and a Word (.docx) writer and reader.
//!
//! Nothing here holds a file path. Readers take [`std::io::Read`], writers take [`std::io::Write`],
//! pictures are named by the caller and supplied as bytes.
//!
//! ```
//! use kh_docs::{NoPictures, outline, parse_markdown, read_docx_bytes, to_markdown, word_count, write_docx};
//!
//! let doc = parse_markdown("# Plan\n\nBuy **two** pens.\n")?;
//! assert_eq!(word_count(&doc), 4);
//! assert_eq!(outline(&doc)[0].text, "Plan");
//! assert_eq!(to_markdown(&doc), "# Plan\n\nBuy **two** pens.\n");
//!
//! let mut word = Vec::new();
//! write_docx(&doc, &NoPictures, &mut word)?;
//! assert_eq!(read_docx_bytes(word)?.document, doc);
//! # Ok::<(), kh_docs::DocsError>(())
//! ```

mod docx_body;
mod docx_parts;
mod docx_read;
mod docx_write;
mod docx_xml;
mod docx_zip;
mod error;
mod find;
mod markdown_read;
mod markdown_write;
mod model;
mod picture;
mod templates;
mod text_tools;

pub use docx_body::{LeftOut, LeftOutKind, MAX_BLOCKS};
pub use docx_read::{DocxImport, ImportedPicture, MAX_PICTURES, read_docx, read_docx_bytes};
pub use docx_write::{DocxWriteReport, MAX_PICTURE_BYTES, NoPictures, PictureSource, write_docx};
pub use docx_xml::MAX_XML_DEPTH;
pub use docx_zip::{
    MAX_DOCX_BYTES, MAX_ENTRIES, MAX_IMAGE_BYTES, MAX_RATIO, MAX_UNPACKED_BYTES, MAX_XML_BYTES,
    RATIO_FLOOR,
};
pub use error::{DocsError, Result};
pub use find::{
    FindMatch, FindOptions, MAX_MATCHES, MAX_QUERY_CHARS, find_all, replace_all, replace_one,
};
pub use markdown_read::{
    MAX_MARKDOWN_BYTES, MarkdownDropped, MarkdownDroppedKind, MarkdownRead, PAGE_BREAK_MARK,
    parse_markdown, parse_markdown_report, read_markdown, read_markdown_report,
};
pub use markdown_write::{to_markdown, write_markdown};
pub use model::*;
pub use templates::{TemplateKind, template_document};
pub use text_tools::{OutlineEntry, outline, word_count};
