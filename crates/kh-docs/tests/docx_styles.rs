//! Bold, italic and lists that Word files set through styles.
#![allow(clippy::unwrap_used)]

mod common;

use common::zip_of;
use kh_docs::{Block, read_docx_bytes};

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="s" Type="http://x/relationships/styles" Target="styles.xml"/>
  <Relationship Id="n" Type="http://x/relationships/numbering" Target="numbering.xml"/></Relationships>"#;
const NUMBERING: &str = r#"<w:numbering xmlns:w="w">
  <w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/></w:lvl>
    <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum>
  <w:num w:numId="7"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#;

fn read(styles: &str, body: &str) -> Vec<Block> {
    let doc = format!("<w:document {W}><w:body>{body}</w:body></w:document>");
    let styles = format!("<w:styles {W}>{styles}</w:styles>");
    let zip = zip_of(&[
        ("word/document.xml", doc.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/numbering.xml", NUMBERING.as_bytes()),
        ("word/_rels/document.xml.rels", RELS.as_bytes()),
    ]);
    read_docx_bytes(zip).unwrap().document.blocks
}

fn flags(block: &Block) -> Vec<(String, bool, bool)> {
    match block {
        Block::Paragraph { spans } => spans
            .iter()
            .map(|s| (s.text.clone(), s.bold, s.italic))
            .collect(),
        other => panic!("not a paragraph: {other:?}"),
    }
}

fn para(style: &str, run_props: &str, text: &str) -> String {
    format!(
        "<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr><w:r><w:rPr>{run_props}</w:rPr><w:t>{text}</w:t></w:r></w:p>"
    )
}

#[test]
fn paragraph_style_gives_bold_and_italic() {
    let styles = r#"<w:style w:type="paragraph" w:styleId="Loud"><w:name w:val="Loud"/><w:rPr><w:b/><w:i/></w:rPr></w:style>"#;
    let blocks = read(styles, &para("Loud", "", "hello"));
    assert_eq!(flags(&blocks[0]), [("hello".into(), true, true)]);
}

#[test]
fn based_on_chain_is_followed_and_nearest_wins() {
    let styles = r#"
      <w:style w:styleId="A"><w:name w:val="A"/><w:rPr><w:b/><w:i/></w:rPr></w:style>
      <w:style w:styleId="B"><w:name w:val="B"/><w:basedOn w:val="A"/><w:rPr><w:i w:val="0"/></w:rPr></w:style>
      <w:style w:styleId="C"><w:name w:val="C"/><w:basedOn w:val="B"/></w:style>"#;
    let blocks = read(styles, &para("C", "", "x"));
    assert_eq!(flags(&blocks[0]), [("x".into(), true, false)]);
}

#[test]
fn character_style_sits_between_paragraph_and_run() {
    let styles = r#"
      <w:style w:styleId="P"><w:name w:val="P"/><w:rPr><w:i/></w:rPr></w:style>
      <w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/><w:rPr><w:b/></w:rPr></w:style>"#;
    let body = format!(
        "{}{}{}",
        para("P", "<w:rStyle w:val=\"Strong\"/>", "a"),
        para("P", "<w:rStyle w:val=\"Strong\"/><w:b w:val=\"0\"/>", "b"),
        para("P", "", "c"),
    );
    let blocks = read(styles, &body);
    assert_eq!(flags(&blocks[0]), [("a".into(), true, true)]);
    assert_eq!(flags(&blocks[1]), [("b".into(), false, true)]);
    assert_eq!(flags(&blocks[2]), [("c".into(), false, true)]);
}

#[test]
fn style_cycle_and_long_chains_end() {
    let mut styles = String::from(
        r#"<w:style w:styleId="X"><w:name w:val="X"/><w:basedOn w:val="Y"/></w:style>
           <w:style w:styleId="Y"><w:name w:val="Y"/><w:basedOn w:val="X"/><w:rPr><w:b/></w:rPr></w:style>"#,
    );
    for i in 0..100 {
        styles.push_str(&format!(
            "<w:style w:styleId=\"L{i}\"><w:basedOn w:val=\"L{}\"/></w:style>",
            i + 1
        ));
    }
    styles.push_str(r#"<w:style w:styleId="L100"><w:rPr><w:b/></w:rPr></w:style>"#);
    let body = format!("{}{}", para("X", "", "cyc"), para("L0", "", "deep"));
    let blocks = read(&styles, &body);
    assert_eq!(flags(&blocks[0]), [("cyc".into(), true, false)]);
    // The chain is cut well before its far end, so the distant bold is not reached.
    assert_eq!(flags(&blocks[1]), [("deep".into(), false, false)]);
}

#[test]
fn table_style_parts_do_not_leak_into_the_style() {
    let styles = r#"<w:style w:styleId="T"><w:name w:val="T"/>
      <w:tblStylePr w:type="firstRow"><w:rPr><w:b/></w:rPr></w:tblStylePr></w:style>"#;
    let blocks = read(styles, &para("T", "", "t"));
    assert_eq!(flags(&blocks[0]), [("t".into(), false, false)]);
}

#[test]
fn many_styles_are_bounded() {
    let mut styles = String::new();
    for i in 0..12_000 {
        styles.push_str(&format!(
            "<w:style w:styleId=\"S{i}\"><w:rPr><w:b/></w:rPr></w:style>"
        ));
    }
    let body = format!("{}{}", para("S5", "", "early"), para("S11999", "", "late"));
    let blocks = read(&styles, &body);
    assert_eq!(flags(&blocks[0]), [("early".into(), true, false)]);
    assert_eq!(flags(&blocks[1]), [("late".into(), false, false)]);
}

#[test]
fn numbering_through_a_style_makes_a_list() {
    let styles = r#"
      <w:style w:styleId="Item"><w:name w:val="Item"/><w:pPr><w:numPr><w:numId w:val="7"/></w:numPr></w:pPr></w:style>
      <w:style w:styleId="Sub"><w:name w:val="Sub"/><w:basedOn w:val="Item"/><w:pPr><w:numPr><w:ilvl w:val="1"/></w:numPr></w:pPr></w:style>"#;
    let body = format!(
        "{}{}{}",
        para("Item", "", "one"),
        para("Sub", "", "two"),
        "<w:p><w:r><w:t>after</w:t></w:r></w:p>"
    );
    let blocks = read(styles, &body);
    assert_eq!(blocks.len(), 2, "{blocks:?}");
    let Block::List { ordered, items, .. } = &blocks[0] else {
        panic!("not a list: {:?}", blocks[0]);
    };
    assert!(!ordered);
    assert_eq!(items[0].spans[0].text, "one");
    // The second item sits one level down and is numbered, as the numbering part says.
    let Block::List {
        ordered,
        items: kids,
        ..
    } = &items[0].children[0]
    else {
        panic!("no nested list");
    };
    assert!(*ordered);
    assert_eq!(kids[0].spans[0].text, "two");
    assert!(matches!(blocks[1], Block::Paragraph { .. }));
}

#[test]
fn paragraph_number_zero_switches_off_a_style_list() {
    let styles = r#"<w:style w:styleId="Item"><w:name w:val="Item"/><w:pPr><w:numPr><w:numId w:val="7"/></w:numPr></w:pPr></w:style>"#;
    let body = "<w:p><w:pPr><w:pStyle w:val=\"Item\"/><w:numPr><w:numId w:val=\"0\"/></w:numPr></w:pPr><w:r><w:t>plain</w:t></w:r></w:p>";
    let blocks = read(styles, body);
    assert!(matches!(blocks[0], Block::Paragraph { .. }), "{blocks:?}");
}

#[test]
fn heading_styles_do_not_make_the_text_bold() {
    let styles = r#"<w:style w:styleId="Heading1"><w:name w:val="heading 1"/><w:rPr><w:b/></w:rPr></w:style>"#;
    let blocks = read(styles, &para("Heading1", "", "Title"));
    let Block::Heading { spans, .. } = &blocks[0] else {
        panic!("not a heading");
    };
    assert!(!spans[0].bold);
}

#[test]
fn self_closing_parts_do_not_switch_anything_on_or_off() {
    let styles = r#"<w:style w:styleId="E"><w:name w:val="E"/><w:pPr/><w:tblStylePr w:type="firstRow"/>
      <w:rPr><w:b/></w:rPr></w:style>"#;
    let blocks = read(styles, &para("E", "", "e"));
    assert_eq!(flags(&blocks[0]), [("e".into(), true, false)]);
}
