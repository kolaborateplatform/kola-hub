//! Markdown round trips.
#![allow(clippy::unwrap_used)]

use kh_docs::{
    Block, Document, ListItem, MarkdownDroppedKind, Span, parse_markdown, parse_markdown_report,
    to_markdown,
};
use proptest::prelude::*;

fn word() -> impl Strategy<Value = String> {
    // Letters at the edges, punctuation in the middle, so emphasis marks stay valid.
    "[a-zA-Z0-9]([a-zA-Z0-9 .,#*_\\[\\]<>|&`~!()+-]{0,10}[a-zA-Z0-9])?"
}

fn span() -> impl Strategy<Value = Span> {
    (
        word(),
        any::<bool>(),
        any::<bool>(),
        prop::option::of("[a-z]{1,8}"),
    )
        .prop_map(|(text, bold, italic, link)| Span {
            text,
            bold,
            italic,
            link: link.map(|l| format!("https://example.org/{l}")),
        })
}

fn spans() -> impl Strategy<Value = Vec<Span>> {
    prop::collection::vec(span(), 1..4)
}

fn block() -> impl Strategy<Value = Block> {
    prop_oneof![
        (1u8..=6, spans()).prop_map(|(level, spans)| Block::Heading { level, spans }),
        spans().prop_map(|spans| Block::Paragraph { spans }),
        (
            any::<bool>(),
            0u32..20,
            prop::collection::vec(spans(), 1..4)
        )
            .prop_map(|(ordered, start, items)| Block::List {
                ordered,
                start,
                items: items
                    .into_iter()
                    .map(|spans| ListItem {
                        spans,
                        children: vec![]
                    })
                    .collect(),
            }),
        (
            prop::collection::vec(spans(), 1..4),
            prop::collection::vec(prop::collection::vec(spans(), 1..4), 0..3)
        )
            .prop_map(|(header, rows)| Block::Table { header, rows }),
        Just(Block::PageBreak),
        ("[a-z]{1,6}\\.png", "[a-z]{0,6}").prop_map(|(name, alt)| Block::Picture {
            name: format!("pictures/{name}"),
            alt
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]
    #[test]
    fn markdown_round_trips(blocks in prop::collection::vec(block(), 0..6)) {
        let doc = Document { blocks }.normalized();
        let text = to_markdown(&doc);
        let back = parse_markdown(&text).unwrap();
        prop_assert_eq!(&back, &doc, "markdown was:\n{}", text);
    }

    #[test]
    fn parser_never_panics(text in "\\PC{0,400}") {
        let _ = parse_markdown(&text);
    }
}

#[test]
fn nested_lists_round_trip() {
    let md = "- one\n  - two\n    1. three\n    2. four\n- five\n";
    let doc = parse_markdown(md).unwrap();
    assert_eq!(to_markdown(&doc), md);
}

#[test]
fn deep_lists_do_not_overflow() {
    let md: String = (0..2000)
        .map(|i| format!("{}- x\n", "  ".repeat(i.min(500))))
        .collect();
    let doc = parse_markdown(&md).unwrap();
    let _ = to_markdown(&doc);
}

#[test]
fn page_break_and_picture() {
    let doc =
        parse_markdown("Hello\n\n<!-- pagebreak -->\n\n![A cat](pictures/cat.png)\n").unwrap();
    assert!(matches!(doc.blocks[1], Block::PageBreak));
    assert!(matches!(&doc.blocks[2], Block::Picture { name, .. } if name == "pictures/cat.png"));
}

#[test]
fn unsafe_picture_names_become_text() {
    let doc = parse_markdown("![x](../../secret.png)\n\n![y](/etc/passwd)\n").unwrap();
    assert!(
        doc.blocks
            .iter()
            .all(|b| !matches!(b, Block::Picture { .. }))
    );
}

#[test]
fn dropped_markdown_marks_are_reported() {
    let md = "> Quoted line\n\nUse `code` and ~~old~~ text.\n\n```rust\nlet x = 1;\n```\n\n---\n\n<div>raw</div>\n\nHi <span>there</span>.\n";
    let read = parse_markdown_report(md).unwrap();
    let count = |kind: MarkdownDroppedKind| {
        read.dropped
            .iter()
            .find(|d| d.kind == kind)
            .map_or(0, |d| d.count)
    };
    assert_eq!(count(MarkdownDroppedKind::BlockQuotes), 1);
    assert_eq!(count(MarkdownDroppedKind::Code), 2);
    assert_eq!(count(MarkdownDroppedKind::HorizontalRules), 1);
    assert_eq!(count(MarkdownDroppedKind::Strikethrough), 1);
    assert!(count(MarkdownDroppedKind::RawHtml) >= 2);
}

#[test]
fn docs_own_markdown_reports_nothing_dropped() {
    let doc = Document {
        blocks: vec![
            Block::Heading {
                level: 1,
                spans: vec![Span::plain("Title")],
            },
            Block::Paragraph {
                spans: vec![Span::bold("a"), Span::italic("b")],
            },
            Block::PageBreak,
            Block::Paragraph {
                spans: vec![Span::plain("end")],
            },
        ],
    };
    let text = to_markdown(&doc);
    assert!(text.contains("<!---->"), "expected separator in {text:?}");
    let read = parse_markdown_report(&text).unwrap();
    assert!(read.dropped.is_empty(), "{:?}", read.dropped);
    assert_eq!(read.document, doc.normalized());
}
