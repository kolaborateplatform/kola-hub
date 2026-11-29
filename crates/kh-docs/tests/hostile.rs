//! Hostile files. Each must be refused or read safely, never panic, never read outside the file.
#![allow(clippy::unwrap_used)]

mod common;

use std::io::Cursor;

use common::{png, zip_of};
use kh_docs::{DocsError, LeftOutKind, read_docx_bytes};
use proptest::prelude::*;

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";

fn doc_with_body(body: &str) -> Vec<u8> {
    let xml = format!("<w:document {W}><w:body>{body}</w:body></w:document>");
    zip_of(&[("word/document.xml", xml.as_bytes())])
}

#[test]
fn not_a_zip() {
    assert!(matches!(
        read_docx_bytes(b"hello".to_vec()),
        Err(DocsError::NotAWordFile)
    ));
    assert!(matches!(
        read_docx_bytes(Vec::new()),
        Err(DocsError::NotAWordFile)
    ));
}

#[test]
fn zip_without_a_document() {
    let zip = zip_of(&[("other.txt", b"x")]);
    assert!(matches!(read_docx_bytes(zip), Err(DocsError::NotAWordFile)));
}

#[test]
fn document_type_is_refused() {
    let xml = format!(
        "<?xml version=\"1.0\"?><!DOCTYPE d [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><w:document {W}><w:body><w:p><w:r><w:t>&x;</w:t></w:r></w:p></w:body></w:document>"
    );
    let zip = zip_of(&[("word/document.xml", xml.as_bytes())]);
    assert!(matches!(read_docx_bytes(zip), Err(DocsError::Dtd)));
}

#[test]
fn deep_xml_is_refused() {
    let body = "<w:p>".repeat(5000);
    assert!(matches!(
        read_docx_bytes(doc_with_body(&body)),
        Err(DocsError::TooDeep)
    ));
}

#[test]
fn too_many_entries() {
    let names: Vec<String> = (0..2100).map(|i| format!("f{i}.txt")).collect();
    let mut parts: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    parts.push(("word/document.xml", b"<w:document/>"));
    assert!(matches!(
        read_docx_bytes(zip_of(&parts)),
        Err(DocsError::TooManyEntries)
    ));
}

#[test]
fn zip_bomb_is_refused() {
    // 40 MB of zeros packs to a few kilobytes: far past the ratio limit.
    let zeros = vec![b' '; 40 * 1024 * 1024];
    let head = format!("<w:document {W}><w:body>").into_bytes();
    let mut xml = head;
    xml.extend(zeros);
    xml.extend(b"</w:body></w:document>");
    let zip = zip_of(&[("word/document.xml", &xml)]);
    assert!(zip.len() < 200_000);
    assert!(matches!(
        read_docx_bytes(zip),
        Err(DocsError::TooLarge | DocsError::SuspiciousRatio)
    ));
}

#[test]
fn bomb_hidden_in_a_picture_is_refused() {
    let mut img = png(10, 10);
    img.extend(vec![0u8; 20 * 1024 * 1024]);
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/a.png"/></Relationships>"#;
    let xml = format!(
        "<w:document {W} xmlns:a=\"a\" xmlns:r=\"r\" xmlns:wp=\"wp\"><w:body><w:p><w:r><w:drawing><wp:docPr descr=\"x\"/><a:blip r:embed=\"rId9\"/></w:drawing></w:r></w:p></w:body></w:document>"
    );
    let zip = zip_of(&[
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/a.png", &img),
    ]);
    assert!(matches!(
        read_docx_bytes(zip),
        Err(DocsError::SuspiciousRatio)
    ));
}

#[test]
fn external_pictures_and_traversal_are_left_out() {
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="a" Type="http://x/relationships/image" Target="http://example.org/x.png" TargetMode="External"/>
      <Relationship Id="b" Type="http://x/relationships/image" Target="../../../etc/passwd"/>
      <Relationship Id="c" Type="http://x/relationships/image" Target="/etc/passwd"/></Relationships>"#;
    let pic = |rid: &str| {
        format!("<w:p><w:r><w:drawing><a:blip r:embed=\"{rid}\"/></w:drawing></w:r></w:p>")
    };
    let xml = format!(
        "<w:document {W} xmlns:a=\"a\" xmlns:r=\"r\"><w:body>{}{}{}</w:body></w:document>",
        pic("a"),
        pic("b"),
        pic("c")
    );
    let zip = zip_of(&[
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
    ]);
    let back = read_docx_bytes(zip).unwrap();
    assert!(back.pictures.is_empty());
    assert!(back.document.blocks.is_empty());
    assert_eq!(
        back.left_out
            .iter()
            .find(|l| l.kind == LeftOutKind::Pictures)
            .map(|l| l.count),
        Some(3)
    );
}

#[test]
fn external_links_are_shown_not_followed() {
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="h" Type="http://x/relationships/hyperlink" Target="https://example.org/" TargetMode="External"/>
      <Relationship Id="j" Type="http://x/relationships/hyperlink" Target="file:///etc/passwd" TargetMode="External"/></Relationships>"#;
    let xml = format!(
        "<w:document {W} xmlns:r=\"r\"><w:body><w:p><w:hyperlink r:id=\"h\"><w:r><w:t>ok</w:t></w:r></w:hyperlink>\
<w:hyperlink r:id=\"j\"><w:r><w:t>bad</w:t></w:r></w:hyperlink></w:p></w:body></w:document>"
    );
    let zip = zip_of(&[
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
    ]);
    let back = read_docx_bytes(zip).unwrap();
    let kh_docs::Block::Paragraph { spans } = &back.document.blocks[0] else {
        panic!("not a paragraph")
    };
    assert_eq!(spans[0].link.as_deref(), Some("https://example.org/"));
    assert_eq!(spans[1].link, None);
    assert!(back.left_out.iter().any(|l| l.kind == LeftOutKind::Links));
}

#[test]
fn entities_in_text_are_resolved_without_a_dtd() {
    let zip = doc_with_body("<w:p><w:r><w:t>a &amp; b &lt; c &#65; &unknown;</w:t></w:r></w:p>");
    let back = read_docx_bytes(zip).unwrap();
    let kh_docs::Block::Paragraph { spans } = &back.document.blocks[0] else {
        panic!("not a paragraph")
    };
    assert_eq!(spans[0].text, "a & b < c A");
}

#[test]
fn truncated_zip_does_not_panic() {
    let good = zip_of(&[(
        "word/document.xml",
        format!("<w:document {W}><w:body/></w:document>").as_bytes(),
    )]);
    for cut in 0..good.len() {
        let _ = read_docx_bytes(good[..cut].to_vec());
    }
}

fn fragment() -> impl Strategy<Value = String> {
    let tags = [
        "w:p",
        "w:r",
        "w:t",
        "w:tbl",
        "w:tr",
        "w:tc",
        "w:pPr",
        "w:rPr",
        "w:b",
        "w:i",
        "w:numPr",
        "w:ilvl",
        "w:numId",
        "w:pStyle",
        "w:drawing",
        "a:blip",
        "w:hyperlink",
        "w:del",
        "w:ins",
        "w:br",
        "w:gridSpan",
        "w:txbxContent",
    ];
    prop_oneof![
        prop::sample::select(tags.to_vec()).prop_map(|t| format!("<{t}>")),
        prop::sample::select(tags.to_vec()).prop_map(|t| format!("</{t}>")),
        prop::sample::select(tags.to_vec()).prop_map(|t| format!(
            "<{t} w:val=\"2\" r:embed=\"rId1\" r:id=\"rId1\" w:type=\"page\"/>"
        )),
        "[a-z &;#0-9]{0,8}",
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn random_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..2000)) {
        let _ = read_docx_bytes(bytes);
    }

    #[test]
    fn random_xml_in_a_real_zip_never_panics(parts in prop::collection::vec(fragment(), 0..80)) {
        let xml = format!("<w:document {W} xmlns:a=\"a\" xmlns:r=\"r\">{}</w:document>", parts.concat());
        let _ = read_docx_bytes(zip_of(&[("word/document.xml", xml.as_bytes())]));
    }

    #[test]
    fn damaged_real_files_never_panic(at in 0usize..4000, byte in any::<u8>()) {
        let mut doc = common::sample_document();
        doc.normalize();
        let mut out = Cursor::new(Vec::new());
        kh_docs::write_docx(&doc, &kh_docs::NoPictures, &mut out).unwrap();
        let mut bytes = out.into_inner();
        let i = at % bytes.len();
        bytes[i] = byte;
        let _ = read_docx_bytes(bytes);
    }
}

fn doc_with_picture(img: &[u8]) -> Vec<u8> {
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/a.png"/></Relationships>"#;
    let xml = format!(
        "<w:document {W} xmlns:a=\"a\" xmlns:r=\"r\" xmlns:wp=\"wp\"><w:body><w:p><w:r><w:drawing><wp:docPr descr=\"x\"/><a:blip r:embed=\"rId9\"/></w:drawing></w:r></w:p></w:body></w:document>"
    );
    zip_of(&[
        ("word/document.xml", xml.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/media/a.png", img),
    ])
}

#[test]
fn pictures_with_huge_pixel_counts_are_left_out() {
    for (w, h, kept) in [
        (100, 100, 1),
        (8_000, 5_000, 1),
        (8_000, 5_001, 0),
        (9_000, 10, 0),
    ] {
        let import = read_docx_bytes(doc_with_picture(&png(w, h))).unwrap();
        assert_eq!(import.pictures.len(), kept, "{w}x{h}");
    }
}

#[test]
fn markdown_with_too_many_blocks_is_refused() {
    let text = "a\n\n".repeat(kh_docs::MAX_BLOCKS + 1);
    assert!(matches!(
        kh_docs::parse_markdown(&text),
        Err(DocsError::TooLarge)
    ));
    assert!(kh_docs::parse_markdown("a\n\nb\n").is_ok());
}
