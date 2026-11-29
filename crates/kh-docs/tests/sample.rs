//! Writes a sample document that uses every block type, for people to open in Word and a viewer.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use kh_docs::{Block, Document, ListItem, NoPictures, Span, to_markdown, word_count, write_docx};

fn sample() -> Document {
    let item = |text: &str| ListItem {
        spans: vec![Span::plain(text)],
        children: Vec::new(),
    };
    let mut nested = item("Second step");
    nested.children.push(Block::List {
        ordered: false,
        start: 1,
        items: vec![item("A detail"), item("Another detail")],
    });
    let cell = |text: &str| vec![Span::plain(text)];
    Document {
        blocks: vec![
            Block::Heading {
                level: 1,
                spans: vec![Span::plain("Market visit report")],
            },
            Block::Paragraph {
                spans: vec![
                    Span::plain("This is "),
                    Span::bold("bold"),
                    Span::plain(", "),
                    Span::italic("italic"),
                    Span::plain(" and a "),
                    Span {
                        text: "link".into(),
                        link: Some("https://example.org/page".into()),
                        ..Span::default()
                    },
                    Span::plain("."),
                ],
            },
            Block::Heading {
                level: 2,
                spans: vec![Span::plain("Steps")],
            },
            Block::List {
                ordered: true,
                start: 1,
                items: vec![item("First step"), nested],
            },
            Block::Table {
                header: vec![cell("Item"), cell("Price")],
                rows: vec![
                    vec![cell("Beans"), cell("1200")],
                    vec![cell("Rice"), cell("3000")],
                ],
            },
            Block::Picture {
                name: "missing.png".into(),
                alt: "A picture that is not in this sample".into(),
            },
            Block::PageBreak,
            Block::Heading {
                level: 2,
                spans: vec![Span::plain("Next page")],
            },
            Block::Paragraph {
                spans: vec![Span::plain("The end.")],
            },
        ],
    }
}

#[test]
#[ignore = "writes files to the folder named by KH_SAMPLE_DIR"]
fn write_sample_documents() {
    let dir = PathBuf::from(std::env::var_os("KH_SAMPLE_DIR").expect("set KH_SAMPLE_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let doc = sample();
    assert!(word_count(&doc) > 10);
    std::fs::write(dir.join("sample.md"), to_markdown(&doc)).unwrap();
    let mut word = Vec::new();
    write_docx(&doc, &NoPictures, &mut word).unwrap();
    std::fs::write(dir.join("sample.docx"), word).unwrap();
}
