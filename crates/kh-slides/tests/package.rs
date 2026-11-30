//! Written files are opened again and checked part by part.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use kh_slides::brand::{DARK_GREEN, GREEN, INK, PALE_GREEN, WHITE, YELLOW};
use kh_slides::{
    Command, Deck, Editor, Layout, Picture, PictureRef, Pictures, Slide, SlidesError, write_pptx,
};
use proptest::prelude::*;

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    b.extend_from_slice(b"IHDR");
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    b
}

fn jpeg(w: u16, h: u16) -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 17, 8];
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    b
}

fn unzip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a zip");
    let mut out = BTreeMap::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).expect("entry");
        let mut data = Vec::new();
        f.read_to_end(&mut data).expect("read");
        out.insert(String::from_utf8_lossy(f.name_raw()).into_owned(), data);
    }
    out
}

fn text(parts: &BTreeMap<String, Vec<u8>>, name: &str) -> String {
    String::from_utf8(
        parts
            .get(name)
            .unwrap_or_else(|| panic!("{name} missing"))
            .clone(),
    )
    .expect("utf8")
}

/// Resolves `target` against the folder of the part that owns the relationships file.
fn resolve(rels_name: &str, target: &str) -> String {
    let owner_dir = rels_name
        .rsplit_once("_rels/")
        .map_or("", |(dir, _)| dir)
        .trim_end_matches('/');
    let mut stack: Vec<&str> = owner_dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            ".." => {
                stack.pop();
            }
            "." | "" => {}
            s => stack.push(s),
        }
    }
    stack.join("/")
}

fn check_package(bytes: &[u8]) {
    let parts = unzip(bytes);
    for (name, data) in &parts {
        if name.ends_with(".xml") || name.ends_with(".rels") {
            let s = std::str::from_utf8(data).expect("utf8");
            roxmltree::Document::parse(s).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
    let ct = text(&parts, "[Content_Types].xml");
    let doc = roxmltree::Document::parse(&ct).expect("types");
    let mut defaults = BTreeSet::new();
    let mut overrides = BTreeSet::new();
    for n in doc.descendants().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "Default" => {
                defaults.insert(n.attribute("Extension").unwrap_or_default().to_string());
            }
            "Override" => {
                overrides.insert(n.attribute("PartName").unwrap_or_default().to_string());
            }
            _ => {}
        }
    }
    for o in &overrides {
        assert!(
            parts.contains_key(o.trim_start_matches('/')),
            "override {o} has no part"
        );
    }
    for name in parts.keys().filter(|n| *n != "[Content_Types].xml") {
        let ext = name.rsplit('.').next().unwrap_or_default();
        assert!(
            overrides.contains(&format!("/{name}")) || defaults.contains(ext),
            "{name} has no content type"
        );
    }
    for (name, data) in parts.iter().filter(|(n, _)| n.ends_with(".rels")) {
        let s = std::str::from_utf8(data).expect("utf8");
        let doc = roxmltree::Document::parse(s).expect("rels");
        let mut ids = BTreeSet::new();
        for r in doc
            .descendants()
            .filter(|n| n.tag_name().name() == "Relationship")
        {
            assert!(
                ids.insert(r.attribute("Id").unwrap_or_default()),
                "{name}: repeated id"
            );
            let target = r.attribute("Target").unwrap_or_default();
            assert!(
                parts.contains_key(&resolve(name, target)),
                "{name}: {target} does not resolve"
            );
        }
    }
    let allowed: BTreeSet<&str> = [GREEN, PALE_GREEN, DARK_GREEN, INK, YELLOW, WHITE].into();
    for (name, data) in parts.iter().filter(|(n, _)| n.ends_with(".xml")) {
        let s = std::str::from_utf8(data).expect("utf8");
        let doc = roxmltree::Document::parse(s).expect("xml");
        for n in doc
            .descendants()
            .filter(|n| n.tag_name().name() == "srgbClr")
        {
            let v = n.attribute("val").unwrap_or_default();
            assert!(
                allowed.contains(v),
                "{name}: colour {v} is not a brand colour"
            );
        }
    }
}

fn full_deck() -> (Deck, Pictures) {
    let mut deck = Deck::new("Harvest & plan");
    let mut slides = vec![
        Slide {
            layout: Layout::Bullets,
            title: "Points".into(),
            body: vec!["One <b> & two".into(), "Three \"quoted\"".into()],
            notes: "Say hello.\nThen the numbers.".into(),
            ..Slide::default()
        },
        Slide {
            layout: Layout::TwoColumns,
            title: "Compare".into(),
            body: vec!["Left".into()],
            right: vec!["Right".into()],
            ..Slide::default()
        },
        Slide {
            layout: Layout::Table,
            title: "Numbers".into(),
            table: vec![
                vec!["Item".into(), "Qty".into()],
                vec!["Sugar".into(), "40".into()],
            ],
            ..Slide::default()
        },
        Slide {
            layout: Layout::Picture,
            title: "Field".into(),
            picture: Some(PictureRef {
                id: "a".into(),
                alt: "A field".into(),
            }),
            ..Slide::default()
        },
        Slide {
            layout: Layout::Picture,
            title: "Again".into(),
            picture: Some(PictureRef {
                id: "b".into(),
                alt: String::new(),
            }),
            ..Slide::default()
        },
    ];
    for (i, s) in slides.iter_mut().enumerate() {
        s.id = i as u32 + 2;
    }
    deck.slides[0].body = vec!["A subtitle".into()];
    deck.slides.extend(slides);
    let mut pics = Pictures::new();
    pics.insert("a".into(), Picture::new(png(800, 400)).expect("png"));
    pics.insert("b".into(), Picture::new(jpeg(300, 600)).expect("jpeg"));
    (deck, pics)
}

#[test]
fn a_full_deck_writes_a_consistent_package() {
    let (deck, pics) = full_deck();
    let mut out = Vec::new();
    let report = write_pptx(&deck, &pics, &mut out).expect("written");
    assert_eq!(
        (
            report.slides,
            report.pictures_placed,
            report.pictures_missing
        ),
        (6, 2, 0)
    );
    check_package(&out);
    let parts = unzip(&out);
    assert!(
        parts.contains_key("ppt/media/image1.png") && parts.contains_key("ppt/media/image2.jpg")
    );
    assert!(text(&parts, "ppt/slides/slide2.xml").contains("One &lt;b&gt; &amp; two"));
    assert!(text(&parts, "ppt/slides/slide4.xml").contains("<a:tbl>"));
    assert!(text(&parts, "ppt/slides/slide5.xml").contains("r:embed=\"rId2\""));
    assert!(text(&parts, "ppt/notesSlides/notesSlide2.xml").contains("Then the numbers."));
    assert!(!parts.contains_key("ppt/notesSlides/notesSlide3.xml"));
}

#[test]
fn a_missing_picture_is_counted_and_the_file_stays_valid() {
    let (deck, _) = full_deck();
    let mut out = Vec::new();
    let report = write_pptx(&deck, &Pictures::new(), &mut out).expect("written");
    assert_eq!((report.pictures_placed, report.pictures_missing), (0, 2));
    check_package(&out);
}

#[test]
fn a_deck_without_notes_has_no_notes_parts() {
    let mut out = Vec::new();
    write_pptx(&Deck::new("Plain"), &Pictures::new(), &mut out).expect("written");
    check_package(&out);
    assert!(unzip(&out).keys().all(|n| !n.contains("notes")));
}

#[test]
fn text_too_long_for_a_slide_is_reported() {
    let mut deck = Deck::new("T");
    deck.slides[0].layout = Layout::Bullets;
    deck.slides[0].body = vec!["word ".repeat(60); 20];
    let report = write_pptx(&deck, &Pictures::new(), Vec::new()).expect("written");
    assert_eq!(report.overflowing, vec![0]);
}

#[test]
fn a_deck_over_a_limit_is_refused_not_written() {
    let mut deck = Deck::new("T");
    deck.slides[0].notes = "x".repeat(kh_slides::MAX_NOTES_CHARS + 1);
    let err = write_pptx(&deck, &Pictures::new(), Vec::new()).expect_err("refused");
    assert!(matches!(err, SlidesError::OverLimit { .. }));
}

#[test]
fn bad_pictures_are_refused() {
    assert!(Picture::new(b"GIF89a".to_vec()).is_err());
    assert!(Picture::new(png(0, 10)).is_err());
    assert!(Picture::new(png(20_000, 10)).is_err());
    assert!(Picture::new(vec![0xFF, 0xD8, 0xFF]).is_err());
    assert!(Picture::new(vec![0; kh_slides::MAX_PICTURE_BYTES + 1]).is_err());
}

#[test]
fn a_saved_deck_reads_back_and_hostile_json_is_refused() {
    let (deck, _) = full_deck();
    let mut json = Vec::new();
    deck.to_json(&mut json).expect("saved");
    assert!(!String::from_utf8_lossy(&json).contains('/'));
    assert_eq!(Deck::from_json(json.as_slice()).expect("read"), deck);
    assert!(Deck::from_json(&b"{\"version\": 99, \"slides\": [{}]}"[..]).is_err());
    assert!(Deck::from_json(&b"not json"[..]).is_err());
    assert!(Deck::from_json(&b"{\"slides\": []}"[..]).is_err());
    let big = vec![b' '; kh_slides::MAX_DECK_JSON_BYTES + 1];
    assert!(Deck::from_json(big.as_slice()).is_err());
}

#[test]
fn editing_adds_copies_moves_removes_and_undoes() {
    let mut ed = Editor::new(Deck::new("T")).expect("editor");
    let add = |layout| Command::AddSlide {
        index: None,
        layout,
    };
    ed.apply(add(Layout::Bullets)).expect("add");
    ed.apply(add(Layout::Table)).expect("add");
    ed.apply(Command::CopySlide { index: 1 }).expect("copy");
    let ids: Vec<u32> = ed.deck().slides.iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), 4);
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 4);
    ed.apply(Command::MoveSlide { from: 3, to: 0 })
        .expect("move");
    assert_eq!(ed.deck().slides[0].id, ids[3]);
    ed.apply(Command::RemoveSlide { index: 0 }).expect("remove");
    assert_eq!(ed.deck().slides.len(), 3);
    assert!(ed.apply(Command::RemoveSlide { index: 9 }).is_err());
    for _ in 0..5 {
        ed.undo();
    }
    assert_eq!(ed.deck().slides.len(), 1);
    assert!(!ed.can_undo() && ed.can_redo());
    assert!(ed.redo());
    ed.apply(add(Layout::Picture)).expect("add");
    assert!(!ed.can_redo(), "a new change drops the redo steps");
}

#[test]
fn an_inserted_slide_gets_a_new_id_and_is_one_undo_step() {
    let mut ed = Editor::new(Deck::new("T")).expect("editor");
    let mut slide = Slide::new(1, Layout::Table);
    slide.title = "Numbers".to_owned();
    ed.apply(Command::InsertSlide {
        index: Some(1),
        slide,
    })
    .expect("insert");
    let slides = &ed.deck().slides;
    assert_eq!(slides.len(), 2);
    assert_ne!(slides[1].id, slides[0].id);
    assert_eq!(slides[1].title, "Numbers");
    assert!(ed.undo());
    assert_eq!(ed.deck().slides.len(), 1);
}

#[test]
fn the_last_slide_stays_and_a_refused_change_leaves_no_trace() {
    let mut ed = Editor::new(Deck::new("T")).expect("editor");
    assert!(ed.apply(Command::RemoveSlide { index: 0 }).is_err());
    let mut s = Slide::new(0, Layout::Bullets);
    s.title = "x".repeat(kh_slides::MAX_TITLE_CHARS + 1);
    assert!(ed.apply(Command::SetSlide { index: 0, slide: s }).is_err());
    assert!(!ed.can_undo());
    for _ in 1..kh_slides::MAX_SLIDES {
        ed.apply(Command::AddSlide {
            index: Some(0),
            layout: Layout::Bullets,
        })
        .expect("add");
    }
    assert!(
        ed.apply(Command::AddSlide {
            index: None,
            layout: Layout::Title
        })
        .is_err()
    );
}

#[test]
fn slides_fit_at_the_largest_size_that_works() {
    let mut s = Slide::new(1, Layout::Bullets);
    s.title = "Short".into();
    s.body = vec!["One".into(), "Two".into()];
    let small = kh_slides::fit_slide(&s);
    assert_eq!((small.body_pt, small.overflow), (28, false));
    s.body = vec!["a fairly long point about the harvest ".repeat(2); 6];
    let big = kh_slides::fit_slide(&s);
    assert!(big.body_pt < 28 && !big.overflow, "{big:?}");
    s.body = vec!["word ".repeat(80); 20];
    assert!(kh_slides::fit_slide(&s).overflow);
}

fn text_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        "(?s).{0,40}",
        "[<>&\"'\\x00-\\x1f\\u{FFFE}\\u{FFFF}]{0,10}",
        "\\PC{0,400}",
    ]
}

fn slide_strategy() -> impl Strategy<Value = Slide> {
    let layout = prop_oneof![
        Just(Layout::Title),
        Just(Layout::Bullets),
        Just(Layout::TwoColumns),
        Just(Layout::Table),
        Just(Layout::Picture),
    ];
    let lines = || proptest::collection::vec(text_strategy(), 0..8);
    let table = proptest::collection::vec(proptest::collection::vec(text_strategy(), 0..8), 0..18);
    let picture =
        proptest::option::of(
            (text_strategy(), text_strategy()).prop_map(|(id, alt)| PictureRef {
                id: if id.len() % 2 == 0 { "a".into() } else { id },
                alt,
            }),
        );
    (
        layout,
        text_strategy(),
        lines(),
        lines(),
        table,
        picture,
        text_strategy(),
    )
        .prop_map(
            |(layout, title, body, right, table, picture, notes)| Slide {
                id: 0,
                layout,
                title,
                body,
                right,
                table,
                picture,
                notes,
            },
        )
}

proptest! {
    #[test]
    fn any_deck_writes_without_panic_and_a_written_file_is_consistent(
        slides in proptest::collection::vec(slide_strategy(), 0..6),
        title in text_strategy(),
    ) {
        let mut deck = Deck { title, slides, ..Deck::default() };
        for (i, s) in deck.slides.iter_mut().enumerate() {
            s.id = i as u32;
        }
        let mut pics = Pictures::new();
        pics.insert("a".into(), Picture::new(png(40, 30)).expect("png"));
        let mut out = Vec::new();
        if write_pptx(&deck, &pics, &mut out).is_ok() {
            check_package(&out);
        }
    }
}

#[test]
fn pictures_with_too_many_pixels_are_refused() {
    assert!(Picture::new(png(8_000, 5_000)).is_ok());
    assert!(Picture::new(png(8_000, 5_001)).is_err());
    assert!(Picture::new(png(9_000, 10)).is_err());
}
