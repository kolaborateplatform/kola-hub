//! Limits, every command, undo, refused changes, templates and hostile files.

use kh_design::{
    Align, Cap, Colour, Command, Design, DesignError, Editor, Item, ItemBody, Join,
    MAX_DESIGN_JSON_BYTES, MAX_ITEMS, OrderTo, PageSize, PictureAdjust, PictureFit, TEXT_MARGIN,
    Template,
};
use proptest::prelude::*;

fn add(item: Item) -> Command {
    Command::AddItem {
        item,
        page: None,
        parent: None,
    }
}

fn text(at: i32) -> Item {
    Item::new(
        0,
        [at, at, 500, 200],
        ItemBody::Text {
            text: "Hello".to_owned(),
            size: 100,
            bold: false,
            align: Align::Left,
            color: Colour::Black,
        },
    )
}

fn picture(id: &str) -> Item {
    Item::new(
        0,
        [0, 0, 400, 300],
        ItemBody::Picture {
            picture_id: id.to_owned(),
            alt: String::new(),
            fit: PictureFit::Cover,
            adjust: PictureAdjust::default(),
        },
    )
}

fn line(w: i32, h: i32) -> Item {
    Item::new(
        0,
        [0, 0, w, h],
        ItemBody::Line {
            color: Colour::Grey,
            stroke_width: 5,
            flip: false,
            reverse: false,
            cap: Cap::Butt,
            from: None,
            to: None,
            start_arrow: false,
            end_arrow: false,
        },
    )
}

fn editor() -> Editor {
    Editor::new(Design::new("Test")).expect("editor")
}

fn ids(e: &Editor) -> Vec<u32> {
    e.design().pages[0].items.iter().map(|i| i.id).collect()
}

#[test]
fn page_sizes_follow_the_table() {
    let table = [
        (PageSize::A5, (1480, 2100)),
        (PageSize::A4, (2100, 2970)),
        (PageSize::A3, (2970, 4200)),
        (PageSize::Square, (2000, 2000)),
    ];
    for (size, (w, h)) in table {
        assert_eq!(size.dimensions(false), (w, h));
        let sideways = if size == PageSize::Square {
            (w, h)
        } else {
            (h, w)
        };
        assert_eq!(size.dimensions(true), sideways);
    }
    assert_eq!(PageSize::A4.pixels(false), (2480, 3508));
    assert_eq!(PageSize::A3.pixels(true), (4961, 3508));
    assert_eq!(PageSize::Square.pixels(true), (1080, 1080));
}

#[test]
fn add_set_remove_copy_and_order() {
    let mut e = editor();
    for at in [0, 10, 20] {
        assert!(e.apply(add(text(at))).expect("add"));
    }
    assert_eq!(ids(&e), [1, 2, 3]);
    e.apply(Command::SetItem {
        id: 2,
        item: text(99),
    })
    .expect("set");
    assert_eq!(
        (
            e.design().pages[0].items[1].id,
            e.design().pages[0].items[1].x
        ),
        (2, 99)
    );
    e.apply(Command::CopyItem { id: 1 }).expect("copy");
    let copy = &e.design().pages[0].items[3];
    assert_eq!((copy.id, copy.x, copy.y), (4, 50, 50));
    e.apply(Command::OrderItem {
        id: 4,
        to: OrderTo::Back,
    })
    .expect("back");
    assert_eq!(ids(&e), [4, 1, 2, 3]);
    e.apply(Command::OrderItem {
        id: 4,
        to: OrderTo::Forward,
    })
    .expect("forward");
    assert_eq!(ids(&e), [1, 4, 2, 3]);
    e.apply(Command::OrderItem {
        id: 3,
        to: OrderTo::Backward,
    })
    .expect("backward");
    assert_eq!(ids(&e), [1, 4, 3, 2]);
    e.apply(Command::OrderItem {
        id: 1,
        to: OrderTo::Front,
    })
    .expect("front");
    assert_eq!(ids(&e), [4, 3, 2, 1]);
    e.apply(Command::RemoveItem { id: 3 }).expect("remove");
    assert_eq!(ids(&e), [4, 2, 1]);
    e.apply(Command::SetPage {
        page: None,
        name: None,
        size: PageSize::A3,
        landscape: true,
        background: Colour::GreenLight,
    })
    .expect("page");
    e.apply(Command::SetTitle {
        title: "New".to_owned(),
    })
    .expect("title");
    let d = e.design();
    assert_eq!(
        (
            d.pages[0].dimensions(),
            d.pages[0].background,
            d.title.as_str()
        ),
        ((4200, 2970), Colour::GreenLight, "New")
    );
}

#[test]
fn ids_are_never_reused_while_an_item_holds_them() {
    let mut e = editor();
    e.apply(add(text(0))).expect("add");
    e.apply(add(text(0))).expect("add");
    e.apply(Command::RemoveItem { id: 1 }).expect("remove");
    e.apply(add(Item { id: 2, ..text(0) })).expect("add");
    assert_eq!(ids(&e), [2, 3]);
}

#[test]
fn undo_and_redo_walk_the_history_and_nothing_to_do_is_fine() {
    let mut e = editor();
    assert!(!e.undo() && !e.redo());
    e.apply(add(text(0))).expect("add");
    e.apply(add(text(5))).expect("add");
    assert!(e.undo());
    assert_eq!(e.design().pages[0].items.len(), 1);
    assert!(e.can_redo());
    assert!(e.redo());
    assert_eq!(e.design().pages[0].items.len(), 2);
    e.undo();
    e.apply(add(text(9))).expect("branch");
    assert!(!e.can_redo());
}

#[test]
fn history_is_capped_at_one_hundred_steps() {
    let mut e = editor();
    for n in 0..120 {
        e.apply(Command::SetTitle {
            title: n.to_string(),
        })
        .expect("title");
    }
    let mut steps = 0;
    while e.undo() {
        steps += 1;
    }
    assert_eq!(steps, 100);
}

#[test]
fn a_refused_change_changes_nothing_not_even_history() {
    let mut e = editor();
    e.apply(add(text(0))).expect("add");
    e.undo();
    let before = e.design().clone();
    let refused = [
        Command::SetItem {
            id: 7,
            item: text(0),
        },
        Command::RemoveItem { id: 7 },
        Command::CopyItem { id: 7 },
        Command::OrderItem {
            id: 7,
            to: OrderTo::Front,
        },
        add(Item { w: 0, ..text(0) }),
        Command::SetTitle {
            title: "x".repeat(121),
        },
    ];
    for command in refused {
        assert!(e.apply(command).is_err());
    }
    assert_eq!(e.design(), &before);
    assert!(e.can_redo() && !e.can_undo());
}

#[test]
fn a_change_that_does_nothing_is_not_kept_in_history() {
    let mut e = editor();
    e.apply(add(text(0))).expect("add");
    assert!(
        !e.apply(Command::OrderItem {
            id: 1,
            to: OrderTo::Front
        })
        .expect("front")
    );
    assert!(e.undo());
    assert!(!e.can_undo());
}

#[test]
fn limits_are_enforced_on_every_field() {
    let mut e = editor();
    let bad = |item: Item| {
        let mut design = Design::default();
        design.pages[0].items.push(item);
        Editor::new(design).is_err()
    };
    assert!(bad(Item {
        x: 10_001,
        ..text(0)
    }));
    assert!(bad(Item {
        y: -10_001,
        ..text(0)
    }));
    assert!(bad(Item {
        w: 10_001,
        ..text(0)
    }));
    assert!(bad(Item { h: 0, ..text(0) }));
    assert!(bad(line(0, 0)));
    assert!(!bad(line(0, 10)) && !bad(line(10, 0)));
    assert!(bad(line(-1, 5)));
    assert!(bad(Item {
        body: ItemBody::Text {
            text: "x".repeat(2001),
            size: 100,
            bold: false,
            align: Align::Left,
            color: Colour::Black
        },
        ..text(0)
    }));
    assert!(bad(Item {
        body: ItemBody::Text {
            text: String::new(),
            size: 19,
            bold: false,
            align: Align::Left,
            color: Colour::Black
        },
        ..text(0)
    }));
    assert!(bad(Item {
        body: ItemBody::Text {
            text: String::new(),
            size: 2001,
            bold: false,
            align: Align::Left,
            color: Colour::Black
        },
        ..text(0)
    }));
    assert!(bad(Item {
        body: ItemBody::Rect {
            fill: None,
            stroke: None,
            stroke_width: 201,
            join: Join::Miter
        },
        ..text(0)
    }));
    assert!(bad(Item {
        body: ItemBody::Picture {
            picture_id: "x".repeat(65),
            alt: String::new(),
            fit: PictureFit::Cover,
            adjust: PictureAdjust::default()
        },
        ..text(0)
    }));
    assert!(bad(Item {
        body: ItemBody::Picture {
            picture_id: "a".to_owned(),
            alt: "x".repeat(301),
            fit: PictureFit::Cover,
            adjust: PictureAdjust::default()
        },
        ..text(0)
    }));
    assert!(
        e.apply(Command::SetTitle {
            title: "x".repeat(120)
        })
        .is_ok()
    );
    for _ in 0..MAX_ITEMS {
        e.apply(add(text(0))).expect("add");
    }
    let over = e.apply(add(text(0))).expect_err("one over");
    assert!(matches!(over, DesignError::OverLimit { .. }));
    assert!(e.apply(Command::CopyItem { id: 1 }).is_err());
}

#[test]
fn copies_stay_on_the_allowed_ground() {
    let mut e = editor();
    e.apply(add(text(9_990))).expect("add");
    e.apply(Command::CopyItem { id: 1 }).expect("copy");
    assert_eq!(e.design().pages[0].items[1].x, 10_000);
}

#[test]
fn at_most_fifty_different_pictures() {
    let mut e = editor();
    for n in 0..50 {
        e.apply(add(picture(&format!("p{n}")))).expect("add");
    }
    e.apply(add(picture("p3"))).expect("same picture again");
    let err = e.apply(add(picture("p50"))).expect_err("51st");
    assert!(matches!(err, DesignError::TooManyPictures(50)));
}

#[test]
fn reading_refuses_big_newer_broken_and_duplicate_files() {
    let read = |bytes: &[u8]| Design::from_json(bytes);
    assert!(matches!(
        read(b"{\"version\":3}"),
        Err(DesignError::NewerVersion(3))
    ));
    assert!(matches!(read(b"not json"), Err(DesignError::Unreadable(_))));
    assert!(matches!(
        read(b"{\"items\":[{\"id\":1}]}"),
        Err(DesignError::Unreadable(_))
    ));
    let big = vec![b' '; MAX_DESIGN_JSON_BYTES + 1];
    assert!(matches!(read(&big), Err(DesignError::OverLimit { .. })));
    let item = r#"{"id":1,"x":0,"y":0,"w":5,"h":5,"kind":"rect","fill":null,"stroke":null,"strokeWidth":0}"#;
    let twice = format!("{{\"items\":[{item},{item}]}}");
    assert!(matches!(
        read(twice.as_bytes()),
        Err(DesignError::DuplicateId)
    ));
    let float = item.replace("\"w\":5", "\"w\":5.5");
    assert!(read(format!("{{\"items\":[{float}]}}").as_bytes()).is_err());
    let deep = format!("{}{}", "[".repeat(5000), "]".repeat(5000));
    assert!(read(deep.as_bytes()).is_err());
}

#[test]
fn a_saved_design_reads_back_the_same() {
    let design = Design::from_template(Template::Certificate, "Course");
    let mut bytes = Vec::new();
    design.to_json(&mut bytes).expect("write");
    assert_eq!(Design::from_json(&bytes[..]).expect("read"), design);
    let json = String::from_utf8(bytes).expect("utf8");
    assert!(json.contains("\"strokeWidth\"") && json.contains("\"kind\":\"text\""));
}

#[test]
fn every_template_passes_the_check_and_stays_on_the_page() {
    let all = [
        Template::Blank,
        Template::Poster,
        Template::Flyer,
        Template::Certificate,
        Template::Social,
    ];
    for template in all {
        let design = Design::from_template(template, "T");
        design.check().expect("template is valid");
        let (pw, ph) = design.pages[0].dimensions();
        for item in &design.pages[0].items {
            assert!(
                item.x >= 0 && item.y >= 0 && item.x + item.w <= pw && item.y + item.h <= ph,
                "{template:?} item {}",
                item.id
            );
            if matches!(item.body, ItemBody::Text { .. }) {
                let near = item.x < TEXT_MARGIN
                    || item.y < TEXT_MARGIN
                    || item.x + item.w > pw - TEXT_MARGIN
                    || item.y + item.h > ph - TEXT_MARGIN;
                assert!(!near, "{template:?} text {} is too near an edge", item.id);
            }
            assert!(!matches!(item.body, ItemBody::Picture { .. }));
        }
        assert_eq!(
            design.pages[0].items.is_empty(),
            template == Template::Blank
        );
    }
    let certificate = Design::from_template(Template::Certificate, "C");
    assert!(
        certificate.pages[0]
            .items
            .iter()
            .any(|i| matches!(&i.body, ItemBody::Text { text, .. } if text.contains("{Name}")))
    );
    assert!(certificate.pages[0].landscape);
    assert_eq!(
        Design::from_template(Template::Social, "S").pages[0].size,
        PageSize::Square
    );
}

fn arbitrary_text() -> impl Strategy<Value = String> {
    proptest::string::string_regex("[ -~\\n\u{e9}\u{4e2d}]{0,40}").expect("regex")
}

fn arbitrary_item() -> impl Strategy<Value = Item> {
    let number = || {
        prop_oneof![
            Just(-10_001),
            Just(-1),
            Just(0),
            Just(1),
            Just(10_000),
            Just(10_001),
            any::<i32>(),
            -50..300i32
        ]
    };
    (
        any::<u32>(),
        number(),
        number(),
        number(),
        number(),
        arbitrary_text(),
        number(),
        0..4u8,
    )
        .prop_map(|(id, x, y, w, h, s, n, kind)| {
            Item::new(
                id,
                [x, y, w, h],
                match kind {
                    0 => ItemBody::Text {
                        text: s,
                        size: n,
                        bold: true,
                        align: Align::Right,
                        color: Colour::Yellow,
                    },
                    1 => ItemBody::Rect {
                        fill: Some(Colour::Green.into()),
                        stroke: None,
                        stroke_width: n,
                        join: Join::Round,
                    },
                    2 => ItemBody::Line {
                        color: Colour::Grey,
                        stroke_width: n,
                        flip: true,
                        reverse: false,
                        cap: Cap::Round,
                        from: None,
                        to: None,
                        start_arrow: false,
                        end_arrow: false,
                    },
                    _ => ItemBody::Picture {
                        picture_id: s,
                        alt: String::new(),
                        fit: PictureFit::Contain,
                        adjust: PictureAdjust::default(),
                    },
                },
            )
        })
}

proptest! {
    #[test]
    fn hostile_bytes_never_panic_and_a_read_design_is_valid(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        if let Ok(design) = Design::from_json(&bytes[..]) {
            prop_assert!(design.check().is_ok());
        }
    }

    #[test]
    fn mutated_designs_never_panic_and_only_valid_ones_are_read(
        template in 0..5usize,
        cut in 0..2000usize,
        byte in any::<u8>(),
    ) {
        let all = [Template::Blank, Template::Poster, Template::Flyer, Template::Certificate, Template::Social];
        let mut bytes = Vec::new();
        Design::from_template(all[template], "T").to_json(&mut bytes).expect("write");
        if !bytes.is_empty() {
            let at = cut % bytes.len();
            bytes[at] = byte;
        }
        if let Ok(design) = Design::from_json(&bytes[..]) {
            prop_assert!(design.check().is_ok());
        }
    }

    #[test]
    fn any_item_is_either_refused_or_leaves_a_valid_design(item in arbitrary_item(), id in any::<u32>()) {
        let mut e = editor();
        let _ = e.apply(add(item.clone()));
        let _ = e.apply(Command::SetItem { id, item });
        let _ = e.apply(Command::CopyItem { id: 1 });
        prop_assert!(e.design().check().is_ok());
    }
}

/// Average width of a Poppins letter as a share of its size, measured in the window on the template texts.
const LETTER_WIDTH: f64 = 0.53;
/// Line height as a share of the letter size, as the window draws it.
const LINE_HEIGHT: f64 = 1.25;

#[test]
fn template_words_fit_their_boxes() {
    let all = [
        Template::Poster,
        Template::Flyer,
        Template::Certificate,
        Template::Social,
    ];
    for template in all {
        for item in Design::from_template(template, "Check")
            .pages
            .remove(0)
            .items
        {
            let ItemBody::Text { text, size, .. } = &item.body else {
                continue;
            };
            let (size, wide) = (f64::from(*size), f64::from(item.w));
            let lines: f64 = text
                .split('\n')
                .map(|l| (l.chars().count() as f64 * size * LETTER_WIDTH / wide).ceil())
                .sum();
            assert!(
                lines * size * LINE_HEIGHT <= f64::from(item.h) + size * 0.15,
                "{template:?}: {text:?} does not fit its box"
            );
        }
    }
}
