//! The PowerPoint reader: round trip with our own writer, hand-made files from other programs,
//! and hostile files. Every file here is invented.

use std::io::{Cursor, Write};

use kh_slides::{
    Command, Deck, Editor, Layout, LeftOutKind, Pictures, PptxImport, SlidesError, read_pptx,
    write_pptx,
};
use proptest::prelude::*;
use zip::write::SimpleFileOptions;

const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn zip_of(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        zip.start_file(name, SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(data).expect("bytes");
    }
    zip.finish().expect("zip").into_inner()
}

fn read(bytes: Vec<u8>) -> Result<PptxImport, SlidesError> {
    read_pptx(Cursor::new(bytes))
}

fn slide_xml(shapes: &str) -> String {
    format!("<p:sld {NS}><p:cSld><p:spTree>{shapes}</p:spTree></p:cSld></p:sld>")
}

fn rels(items: &[(&str, &str, &str)]) -> Vec<u8> {
    let body: String = items
        .iter()
        .map(|(id, kind, target)| {
            format!("<Relationship Id=\"{id}\" Type=\"{R}/{kind}\" Target=\"{target}\"/>")
        })
        .collect();
    format!("<Relationships xmlns=\"{REL_NS}\">{body}</Relationships>").into_bytes()
}

/// A package whose slides are the given XML strings, in order.
fn deck_of(slides: &[String]) -> Vec<u8> {
    let mut entries = vec![(
        "_rels/.rels".to_string(),
        rels(&[("rId1", "officeDocument", "ppt/presentation.xml")]),
    )];
    let ids: String = (1..=slides.len())
        .map(|n| format!("<p:sldId id=\"{}\" r:id=\"rId{n}\"/>", 255 + n))
        .collect();
    entries.push((
        "ppt/presentation.xml".into(),
        format!("<p:presentation {NS}><p:sldIdLst>{ids}</p:sldIdLst></p:presentation>")
            .into_bytes(),
    ));
    let items: Vec<(String, String)> = (1..=slides.len())
        .map(|n| (format!("rId{n}"), format!("slides/slide{n}.xml")))
        .collect();
    let borrowed: Vec<(&str, &str, &str)> = items
        .iter()
        .map(|(a, b)| (a.as_str(), "slide", b.as_str()))
        .collect();
    entries.push(("ppt/_rels/presentation.xml.rels".into(), rels(&borrowed)));
    for (n, xml) in slides.iter().enumerate() {
        entries.push((
            format!("ppt/slides/slide{}.xml", n + 1),
            xml.clone().into_bytes(),
        ));
    }
    zip_of(&entries)
}

fn title(text: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"T\"/><p:cNvSpPr/><p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>"
    )
}

fn body(idx: u32, paras: &[(u32, &str)]) -> String {
    let ps: String = paras
        .iter()
        .map(|(lvl, t)| format!("<a:p><a:pPr lvl=\"{lvl}\"/><a:r><a:t>{t}</a:t></a:r></a:p>"))
        .collect();
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"B\"/><p:cNvSpPr/><p:nvPr><p:ph idx=\"{idx}\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/>{ps}</p:txBody></p:sp>"
    )
}

fn count(import: &PptxImport, kind: LeftOutKind) -> usize {
    import
        .left_out
        .iter()
        .find(|l| l.kind == kind)
        .map_or(0, |l| l.count)
}

#[test]
fn our_own_file_reads_back_with_its_text_tables_and_notes() {
    let mut editor = Editor::new(Deck::new("Harvest plan")).expect("deck");
    for layout in [Layout::Bullets, Layout::TwoColumns, Layout::Table] {
        editor
            .apply(Command::AddSlide {
                index: None,
                layout,
            })
            .expect("add");
    }
    let mut deck = editor.deck().clone();
    deck.slides[0].body = vec!["Season one".into()];
    deck.slides[1].title = "Targets".into();
    deck.slides[1].body = vec!["Plant early".into(), "Weigh sacks & <log> them".into()];
    deck.slides[1].notes = "Say hello.\nThen the numbers.".into();
    deck.slides[2].title = "Two lists".into();
    deck.slides[2].body = vec!["Left one".into()];
    deck.slides[2].right = vec!["Right one".into(), "Right two".into()];
    deck.slides[3].title = "Prices".into();
    deck.slides[3].table = vec![
        vec!["Crop".into(), "UGX".into()],
        vec!["Maize".into(), "1200".into()],
    ];
    let mut file = Vec::new();
    write_pptx(&deck, &Pictures::new(), &mut file).expect("write");
    let got = read(file).expect("read");
    assert_eq!(got.deck.slides.len(), 4);
    let titles: Vec<&str> = got.deck.slides.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Harvest plan", "Targets", "Two lists", "Prices"]);
    assert_eq!(got.deck.slides[0].layout, Layout::Title);
    assert_eq!(got.deck.slides[0].body, ["Season one"]);
    assert_eq!(got.deck.slides[1].body, deck.slides[1].body);
    assert_eq!(got.deck.slides[1].notes, deck.slides[1].notes);
    assert_eq!(got.deck.slides[2].layout, Layout::TwoColumns);
    assert_eq!(got.deck.slides[2].body, ["Left one"]);
    assert_eq!(got.deck.slides[2].right, ["Right one", "Right two"]);
    assert_eq!(got.deck.slides[3].layout, Layout::Table);
    assert_eq!(got.deck.slides[3].table, deck.slides[3].table);
    assert_eq!(got.deck.title, "Harvest plan");
    got.deck
        .check()
        .expect("a read deck is always a valid deck");
}

#[test]
fn what_cannot_be_kept_is_counted_not_hidden() {
    let rich = format!(
        "{}{}{}{}{}{}{}",
        title("Mixed"),
        body(1, &[(0, "Top"), (1, "Indented"), (2, "Deeper")]),
        "<p:pic><p:nvPicPr><p:cNvPr id=\"9\" name=\"P\"/></p:nvPicPr></p:pic>",
        "<p:graphicFrame><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"/></a:graphic></p:graphicFrame>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"8\" name=\"Arrow\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/></p:sp>",
        "<p:sp><p:nvSpPr><p:cNvPr id=\"7\" name=\"Box\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/><p:txBody><a:p><a:r><a:rPr b=\"1\"/><a:t>Loud</a:t></a:r></a:p></p:txBody></p:sp>",
        "<p:timing/>"
    );
    let hidden = format!(
        "<p:sld {NS} show=\"0\"><p:cSld><p:spTree>{}</p:spTree></p:cSld></p:sld>",
        title("Quiet")
    );
    let got = read(deck_of(&[slide_xml(&rich), hidden])).expect("read");
    let first = &got.deck.slides[0];
    assert_eq!(first.body, ["Top", "Indented", "Deeper", "Loud"]);
    assert_eq!(count(&got, LeftOutKind::NestedBullets), 2);
    assert_eq!(count(&got, LeftOutKind::Pictures), 1);
    assert_eq!(count(&got, LeftOutKind::Charts), 1);
    assert_eq!(count(&got, LeftOutKind::Shapes), 1);
    assert_eq!(count(&got, LeftOutKind::TextStyle), 1);
    assert_eq!(count(&got, LeftOutKind::Animations), 1);
    assert_eq!(count(&got, LeftOutKind::HiddenSlides), 1);
    assert_eq!(got.deck.slides.len(), 2);
}

#[test]
fn text_over_the_limits_is_cut_and_counted() {
    let long = "x".repeat(5_000);
    let many: Vec<(u32, &str)> = (0..30).map(|_| (0, "line")).collect();
    let xml = slide_xml(&format!(
        "{}{}{}",
        title(&long),
        body(1, &[(0, &long)]),
        body(2, &many)
    ));
    let got = read(deck_of(&[xml])).expect("read");
    let slide = &got.deck.slides[0];
    assert_eq!(slide.title.chars().count(), 120);
    assert!(slide.body.iter().all(|l| l.chars().count() <= 300));
    assert!(slide.body.len() <= 20 && slide.right.len() <= 20);
    assert!(count(&got, LeftOutKind::CutText) >= 12);
    got.deck.check().expect("valid");
}

#[test]
fn more_slides_than_a_deck_holds_are_counted() {
    let slides: Vec<String> = (0..230)
        .map(|n| slide_xml(&title(&format!("S{n}"))))
        .collect();
    let got = read(deck_of(&slides)).expect("read");
    assert_eq!(got.deck.slides.len(), 200);
    assert_eq!(count(&got, LeftOutKind::ExtraSlides), 30);
}

#[test]
fn sections_that_repeat_the_slide_ids_do_not_count_as_slides() {
    let mut zip = deck_of(&[slide_xml(&title("One")), slide_xml(&title("Two"))]);
    // PowerPoint's sections list every slide id again, with no link to a slide part.
    let entries: Vec<(String, Vec<u8>)> = {
        let mut archive = zip::ZipArchive::new(Cursor::new(std::mem::take(&mut zip))).expect("zip");
        (0..archive.len())
            .map(|i| {
                let mut f = archive.by_index(i).expect("entry");
                let mut data = Vec::new();
                std::io::Read::read_to_end(&mut f, &mut data).expect("read");
                (f.name().expect("name").to_string(), data)
            })
            .collect()
    };
    let entries: Vec<(String, Vec<u8>)> = entries
        .into_iter()
        .map(|(name, data)| {
            if name == "ppt/presentation.xml" {
                let text = String::from_utf8(data).expect("utf8").replace(
                    "</p:sldIdLst>",
                    "</p:sldIdLst><p:extLst><p:ext><p14:sectionLst xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\"><p14:section name=\"A\"><p14:sldIdLst><p14:sldId id=\"256\"/><p14:sldId id=\"257\"/></p14:sldIdLst></p14:section></p14:sectionLst></p:ext></p:extLst>",
                );
                (name, text.into_bytes())
            } else {
                (name, data)
            }
        })
        .collect();
    let got = read(zip_of(&entries)).expect("read");
    assert_eq!(got.deck.slides.len(), 2);
    assert_eq!(count(&got, LeftOutKind::SkippedSlides), 0);
}

#[test]
fn a_bad_slide_is_skipped_and_the_rest_still_open() {
    let good = slide_xml(&title("Fine"));
    let got = read(deck_of(&["<p:sld><unclosed".to_string(), good])).expect("read");
    assert_eq!(got.deck.slides.len(), 1);
    assert_eq!(count(&got, LeftOutKind::SkippedSlides), 1);
}

fn refused(bytes: Vec<u8>) -> SlidesError {
    read(bytes).expect_err("must be refused")
}

#[test]
fn files_that_are_not_decks_are_refused_in_plain_words() {
    assert!(matches!(
        refused(b"hello".to_vec()),
        SlidesError::BadPptx(_)
    ));
    assert!(matches!(refused(Vec::new()), SlidesError::BadPptx(_)));
    let mut ole = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    ole.extend_from_slice(&[0; 512]);
    let message = refused(ole).to_string();
    assert!(
        message.contains("password") || message.contains(".ppt"),
        "{message}"
    );
    assert!(matches!(refused(zip_of(&[])), SlidesError::BadPptx(_)));
    let no_slides = deck_of(&[]);
    assert!(matches!(refused(no_slides), SlidesError::BadPptx(_)));
}

#[test]
fn a_document_type_is_refused() {
    let evil = "<!DOCTYPE x [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;\">]><p:sld><p:cSld>&b;</p:cSld></p:sld>";
    // The only slide is bad, so there is nothing to open, and nothing was expanded.
    assert!(matches!(
        refused(deck_of(&[evil.to_string()])),
        SlidesError::BadPptx(_)
    ));
    // The same trick in the main part stops the file.
    let mut entries = vec![(
        "_rels/.rels".to_string(),
        rels(&[("rId1", "officeDocument", "ppt/presentation.xml")]),
    )];
    entries.push(("ppt/presentation.xml".into(), evil.as_bytes().to_vec()));
    assert!(matches!(refused(zip_of(&entries)), SlidesError::BadPptx(_)));
}

#[test]
fn deep_nesting_is_refused() {
    let deep = format!("{}{}", "<a:x>".repeat(500), "</a:x>".repeat(500));
    assert!(matches!(
        refused(deck_of(&[slide_xml(&deep)])),
        SlidesError::BadPptx(_)
    ));
}

#[test]
fn a_part_that_unpacks_far_beyond_its_size_is_refused() {
    // 40 MB of spaces packs to a few kilobytes: over the part limit.
    let huge = format!("<p:sld {NS}>{}</p:sld>", " ".repeat(40 << 20));
    assert!(
        refused(deck_of(&[huge]))
            .to_string()
            .contains("far more data")
    );
    // 20 MB is under the part limit, but the packing ratio is absurd.
    let dense = format!("<p:sld {NS}>{}</p:sld>", " ".repeat(20 << 20));
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let deflated =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let plain = |name: &str, data: Vec<u8>, zip: &mut zip::ZipWriter<Cursor<Vec<u8>>>| {
        zip.start_file(name, deflated).expect("entry");
        zip.write_all(&data).expect("bytes");
    };
    plain(
        "_rels/.rels",
        rels(&[("rId1", "officeDocument", "ppt/presentation.xml")]),
        &mut zip,
    );
    plain(
        "ppt/presentation.xml",
        format!("<p:presentation {NS}><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>").into_bytes(),
        &mut zip,
    );
    plain(
        "ppt/_rels/presentation.xml.rels",
        rels(&[("rId1", "slide", "slides/slide1.xml")]),
        &mut zip,
    );
    plain("ppt/slides/slide1.xml", dense.into_bytes(), &mut zip);
    let bytes = zip.finish().expect("zip").into_inner();
    assert!(bytes.len() < 1 << 20);
    assert!(refused(bytes).to_string().contains("far more data"));
}

#[test]
fn many_parts_are_refused() {
    let mut entries: Vec<(String, Vec<u8>)> =
        (0..2_100).map(|n| (format!("f{n}"), Vec::new())).collect();
    entries.push(("_rels/.rels".into(), Vec::new()));
    assert!(matches!(
        refused(zip_of(&entries)),
        SlidesError::OverLimit { .. }
    ));
}

#[test]
fn relationships_cannot_leave_the_file() {
    let secret = (
        "secret.xml".to_string(),
        slide_xml(&title("Outside")).into_bytes(),
    );
    for target in [
        "../../secret.xml",
        "/../secret.xml",
        "C:\\secret.xml",
        "http://example.test/s.xml",
        "..\\secret.xml",
    ] {
        let mut entries = vec![(
            "_rels/.rels".to_string(),
            rels(&[("rId1", "officeDocument", "ppt/presentation.xml")]),
        )];
        entries.push((
            "ppt/presentation.xml".into(),
            format!("<p:presentation {NS}><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>").into_bytes(),
        ));
        entries.push((
            "ppt/_rels/presentation.xml.rels".into(),
            rels(&[("rId1", "slide", target)]),
        ));
        entries.push(secret.clone());
        assert!(
            matches!(refused(zip_of(&entries)), SlidesError::BadPptx(_)),
            "{target}"
        );
    }
}

#[test]
fn an_external_slide_link_is_never_followed() {
    let entries = vec![
        ("_rels/.rels".to_string(), rels(&[("rId1", "officeDocument", "ppt/presentation.xml")])),
        (
            "ppt/presentation.xml".to_string(),
            format!("<p:presentation {NS}><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>").into_bytes(),
        ),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            format!("<Relationships xmlns=\"{REL_NS}\"><Relationship Id=\"rId1\" Type=\"{R}/slide\" Target=\"slides/slide1.xml\" TargetMode=\"External\"/></Relationships>").into_bytes(),
        ),
        ("ppt/slides/slide1.xml".to_string(), slide_xml(&title("Linked")).into_bytes()),
    ];
    assert!(matches!(refused(zip_of(&entries)), SlidesError::BadPptx(_)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let _ = read(bytes);
    }

    #[test]
    fn a_damaged_real_file_never_panics(flips in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..24)) {
        let mut deck = Deck::new("Base");
        deck.slides[0].body = vec!["one".into(), "two".into()];
        let mut file = Vec::new();
        write_pptx(&deck, &Pictures::new(), &mut file).expect("write");
        for (at, byte) in flips {
            let i = at.index(file.len());
            file[i] = byte;
        }
        if let Ok(got) = read(file) {
            got.deck.check().expect("anything that opens is a valid deck");
        }
    }
}
