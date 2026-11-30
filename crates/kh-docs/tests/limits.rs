//! Crafted files that would otherwise copy or grow without end.
#![allow(clippy::unwrap_used)]

mod common;

use common::zip_of;
use kh_docs::{
    Block, LeftOutKind, MAX_TABLE_CELLS, MAX_TABLE_COLUMNS, read_docx_bytes, read_markdown,
};

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

fn docx(body: &str, rels: &str) -> Vec<u8> {
    let doc = format!("<w:document {W}><w:body>{body}</w:body></w:document>");
    let rels = format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>"
    );
    zip_of(&[
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
    ])
}

#[test]
fn one_very_wide_row_does_not_widen_every_row_without_limit() {
    let cell = "<w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc>";
    let wide = format!("<w:tr>{}</w:tr>", cell.repeat(2_000));
    let narrow = format!("<w:tr>{cell}</w:tr>").repeat(3_000);
    let read = read_docx_bytes(docx(&format!("<w:tbl>{wide}{narrow}</w:tbl>"), "")).unwrap();
    let Block::Table { header, rows } = &read.document.blocks[0] else {
        panic!("not a table");
    };
    assert_eq!(header.len(), MAX_TABLE_COLUMNS);
    assert!(header.len() * (rows.len() + 1) <= MAX_TABLE_CELLS);
    assert!(read.left_out.iter().any(|l| l.kind == LeftOutKind::TooLong));
}

#[test]
fn a_very_long_link_is_left_out_of_word_and_markdown() {
    let url = format!("https://example.invalid/{}", "a".repeat(100_000));
    let rels = format!(
        "<Relationship Id=\"l\" Type=\"http://x/relationships/hyperlink\" Target=\"{url}\" TargetMode=\"External\"/>"
    );
    let body = "<w:p><w:hyperlink r:id=\"l\"><w:r><w:t>one</w:t></w:r></w:hyperlink></w:p>";
    let read = read_docx_bytes(docx(body, &rels)).unwrap();
    let Block::Paragraph { spans } = &read.document.blocks[0] else {
        panic!("not a paragraph");
    };
    assert!(spans.iter().all(|s| s.link.is_none()));
    assert!(read.left_out.iter().any(|l| l.kind == LeftOutKind::Links));

    let markdown = format!("[a\\*a\\*a]({url})\n");
    let read = read_markdown(markdown.as_bytes()).unwrap();
    let Block::Paragraph { spans } = &read.blocks[0] else {
        panic!("not a paragraph");
    };
    assert!(spans.iter().all(|s| s.link.is_none()));
}

#[test]
fn a_markdown_table_too_wide_to_keep_whole_is_refused_not_cut() {
    let table = |columns: usize| {
        let row = format!("|{}\n", " a |".repeat(columns));
        let rule = format!("|{}\n", " - |".repeat(columns));
        format!("{row}{rule}{row}")
    };
    assert!(read_markdown(table(MAX_TABLE_COLUMNS).as_bytes()).is_ok());
    assert!(read_markdown(table(MAX_TABLE_COLUMNS + 1).as_bytes()).is_err());
}

#[test]
fn word_text_past_the_shared_budget_is_left_out_and_counted() {
    let run = "<w:r><w:t>a</w:t></w:r>";
    let body = |n: usize| {
        format!(
            "<w:p>{}</w:p><w:p><w:r><w:t>end</w:t></w:r></w:p>",
            run.repeat(n)
        )
    };
    let ok = read_docx_bytes(docx(&body(kh_docs::MAX_PIECES - 10), "")).unwrap();
    assert!(!ok.left_out.iter().any(|l| l.kind == LeftOutKind::TooLong));
    let cut = read_docx_bytes(docx(&body(kh_docs::MAX_PIECES + 10), "")).unwrap();
    assert!(cut.left_out.iter().any(|l| l.kind == LeftOutKind::TooLong));
}

#[test]
fn markdown_past_the_shared_budget_is_refused() {
    let many = |n: usize| "*a* ".repeat(n);
    assert!(read_markdown(many(100).as_bytes()).is_ok());
    assert!(read_markdown(many(kh_docs::MAX_PIECES).as_bytes()).is_err());
    let cells = format!(
        "| a | b |\n|---|---|\n{}",
        "| x | y |\n".repeat(kh_docs::MAX_PIECES / 2)
    );
    assert!(read_markdown(cells.as_bytes()).is_err());
}

#[test]
fn an_element_with_thousands_of_attributes_is_read() {
    let attrs: String = (0..5_000).map(|i| format!(" a{i}=\"v\"")).collect();
    let body = format!("<w:p><w:r><w:t{attrs}>hi</w:t></w:r></w:p>");
    let read = read_docx_bytes(docx(&body, "")).unwrap();
    assert_eq!(read.document.blocks.len(), 1);
}
