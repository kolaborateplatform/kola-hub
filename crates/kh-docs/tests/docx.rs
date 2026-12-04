//! Word round trips and the reader's behaviour on ordinary files.
#![allow(clippy::unwrap_used)]

mod common;

use common::{png, sample_document, zip_of};
use kh_docs::{
    Block, Document, LeftOut, LeftOutKind, NoPictures, Span, read_docx_bytes, write_docx,
};

fn write(doc: &Document, pics: &dyn kh_docs::PictureSource) -> Vec<u8> {
    let mut out = Vec::new();
    write_docx(doc, pics, &mut out).unwrap();
    out
}

#[test]
fn word_out_and_in_round_trips() {
    let image = png(40, 30);
    let doc = sample_document();
    let bytes = write(&doc, &|name: &str| {
        (name == "pictures/cat.png").then(|| image.clone())
    });
    let back = read_docx_bytes(bytes).unwrap();
    // Written Word files include a page-number footer, which Markdown does not store.
    assert_eq!(
        back.left_out,
        vec![LeftOut {
            kind: LeftOutKind::HeadersFooters,
            count: 1
        }]
    );
    assert_eq!(back.pictures.len(), 1);
    assert_eq!(back.pictures[0].bytes, image);
    // The picture takes the name the reader chose; everything else is equal.
    let mut expected = doc.normalized();
    for b in &mut expected.blocks {
        if let Block::Picture { name, .. } = b {
            *name = back.pictures[0].name.clone();
        }
    }
    assert_eq!(back.document, expected);
}

#[test]
fn output_is_deterministic() {
    let doc = sample_document();
    assert_eq!(write(&doc, &NoPictures), write(&doc, &NoPictures));
}

#[test]
fn missing_picture_is_reported_and_described() {
    let doc = sample_document();
    let mut out = Vec::new();
    let report = write_docx(&doc, &NoPictures, &mut out).unwrap();
    assert_eq!(
        report.skipped_pictures,
        vec!["pictures/cat.png".to_string()]
    );
    let back = read_docx_bytes(out).unwrap();
    assert!(back.pictures.is_empty());
}

#[test]
fn numbered_list_keeps_its_start() {
    let md = "3. three\n4. four\n\n- a\n  - b\n";
    let doc = kh_docs::parse_markdown(md).unwrap();
    let back = read_docx_bytes(write(&doc, &NoPictures)).unwrap();
    assert_eq!(back.document, doc);
}

#[test]
fn unsafe_links_are_written_as_text() {
    let doc = Document {
        blocks: vec![Block::Paragraph {
            spans: vec![Span {
                text: "click".into(),
                link: Some("javascript:alert(1)".into()),
                ..Span::default()
            }],
        }],
    };
    let bytes = write(&doc, &NoPictures);
    let back = read_docx_bytes(bytes).unwrap();
    assert_eq!(
        back.document.blocks,
        vec![Block::Paragraph {
            spans: vec![Span::plain("click")]
        }]
    );
}

#[test]
fn reports_what_it_leaves_out() {
    let body = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
      xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><w:body>
      <w:p><w:r><w:t>kept</w:t></w:r><w:del><w:r><w:delText>gone</w:delText></w:r></w:del>
        <w:ins><w:r><w:t> added</w:t></w:r></w:ins><w:r><w:commentReference w:id="1"/></w:r>
        <w:r><w:footnoteReference w:id="2"/></w:r></w:p>
      <w:p><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></w:p>
      <w:p><w:r><w:txbxContent><w:p><w:r><w:t>boxed</w:t></w:r></w:p></w:txbxContent></w:r></w:p>
      </w:body></w:document>"#;
    let zip = zip_of(&[
        ("word/document.xml", body.as_bytes()),
        ("word/vbaProject.bin", b"x"),
    ]);
    let back = read_docx_bytes(zip).unwrap();
    assert_eq!(
        back.document.blocks,
        vec![Block::Paragraph {
            spans: vec![Span::plain("kept added")]
        }]
    );
    let kinds: Vec<LeftOutKind> = back.left_out.iter().map(|l| l.kind).collect();
    for k in [
        LeftOutKind::TrackedChanges,
        LeftOutKind::Comments,
        LeftOutKind::Footnotes,
        LeftOutKind::Equations,
        LeftOutKind::TextBoxes,
        LeftOutKind::Macros,
    ] {
        assert!(kinds.contains(&k), "missing {k:?} in {kinds:?}");
    }
}

#[test]
fn headings_come_from_style_names() {
    let styles = r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
      <w:style w:styleId="Kop2"><w:name w:val="heading 2"/></w:style></w:styles>"#;
    let body = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
      <w:p><w:pPr><w:pStyle w:val="Kop2"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p></w:body></w:document>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
    let zip = zip_of(&[
        ("word/document.xml", body.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
    ]);
    let back = read_docx_bytes(zip).unwrap();
    assert_eq!(
        back.document.blocks,
        vec![Block::Heading {
            level: 2,
            spans: vec![Span::plain("Title")]
        }]
    );
}

#[test]
fn written_word_file_has_page_number_footer() {
    let bytes = write(&sample_document(), &NoPictures);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut footer = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/footer1.xml").unwrap(), &mut footer)
        .unwrap();
    assert!(
        footer.contains("PAGE"),
        "footer missing PAGE field: {footer}"
    );
    let mut doc_xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut doc_xml)
        .unwrap();
    assert!(
        doc_xml.contains("<w:footerReference w:type=\"default\" r:id=\"rId3\"/>"),
        "document missing footerReference: {doc_xml}"
    );
}
