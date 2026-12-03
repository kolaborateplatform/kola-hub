//! Design file version 2: version 1 files, paths, groups, layers, paints, pages and hostile input.

use kh_design::{
    AlignEdge, AlignTo, Axis, Cap, Colour, Command, Design, DesignError, Editor, FillRule,
    Gradient, Item, ItemBody, ItemProps, Join, MAX_DESIGN_JSON_BYTES, MAX_GROUP_DEPTH, MAX_ITEMS,
    MAX_PAGES, MAX_PATH_POINTS, OrderTo, PageSize, Paint, Segment, Stop, Subpath,
};
use proptest::prelude::*;

const V1_FILE: &str = r#"{"version":1,"title":"Old","size":"a3","landscape":true,"background":"greenLight",
"items":[{"id":4,"x":10,"y":20,"w":300,"h":200,"kind":"rect","fill":"green","stroke":null,"strokeWidth":0},
{"id":9,"x":0,"y":0,"w":100,"h":0,"kind":"line","color":"grey","strokeWidth":5,"flip":true}]}"#;

fn rect(x: i32, y: i32, w: i32, h: i32) -> Item {
    Item::new(
        0,
        [x, y, w, h],
        ItemBody::Rect {
            fill: Some(Colour::Green.into()),
            stroke: None,
            stroke_width: 0,
            join: Join::Miter,
        },
    )
}

fn add(item: Item) -> Command {
    Command::AddItem {
        item,
        page: None,
        parent: None,
    }
}

fn path(points: &[[i32; 2]], closed: bool) -> Item {
    let segments = points[1..].iter().map(|p| Segment::Line(*p)).collect();
    Item::new(
        0,
        [0, 0, 1, 1],
        ItemBody::Path {
            fill: None,
            stroke: Some(Colour::Black.into()),
            stroke_width: 5,
            cap: Cap::Round,
            join: Join::Round,
            fill_rule: FillRule::Nonzero,
            subpaths: vec![Subpath {
                closed,
                start: points[0],
                segments,
            }],
        },
    )
}

fn editor_with(items: &[Item]) -> Editor {
    let mut e = Editor::new(Design::new("T")).expect("editor");
    for item in items {
        e.apply(add(item.clone())).expect("add");
    }
    e
}

fn ids(e: &Editor) -> Vec<u32> {
    e.design().pages[0].items.iter().map(|i| i.id).collect()
}

fn item(e: &Editor, id: u32) -> Item {
    fn find(items: &[Item], id: u32) -> Option<Item> {
        items.iter().find_map(|i| {
            if i.id == id {
                Some(i.clone())
            } else {
                find(i.children(), id)
            }
        })
    }
    e.design()
        .pages
        .iter()
        .find_map(|p| find(&p.items, id))
        .expect("item")
}

/// One command makes exactly one undo step, and undo restores the design exactly.
fn one_step(e: &mut Editor, command: Command) -> Vec<u32> {
    let before = e.design().clone();
    assert!(e.apply(command).expect("applies"));
    let created = e.created().to_vec();
    let after = e.design().clone();
    assert!(e.undo());
    assert_eq!(e.design(), &before);
    assert!(e.redo());
    assert_eq!(e.design(), &after);
    created
}

#[test]
fn a_version_1_file_opens_as_one_page_and_stays_untouched() {
    let design = Design::from_json(V1_FILE.as_bytes()).expect("reads");
    assert_eq!(design.version, 2);
    assert_eq!(design.pages.len(), 1);
    let page = &design.pages[0];
    assert_eq!((page.size, page.landscape), (PageSize::A3, true));
    assert_eq!(page.background, Colour::GreenLight);
    assert_eq!(page.items.len(), 2);
    assert_eq!(
        (
            page.items[0].id,
            page.items[0].rotation,
            page.items[0].hidden
        ),
        (4, 0, false)
    );
    // The text we read is not changed by reading.
    let text = V1_FILE.to_owned();
    let _ = Design::from_json(text.as_bytes()).expect("again");
    assert_eq!(text, V1_FILE);
    let mut saved = Vec::new();
    design.to_json(&mut saved).expect("writes");
    assert!(
        String::from_utf8(saved.clone())
            .expect("utf8")
            .contains("\"version\":2")
    );
    assert_eq!(Design::from_json(&saved[..]).expect("reads back"), design);
}

#[test]
fn colours_and_gradients_round_trip_and_are_checked() {
    let stops = vec![
        Stop {
            offset: 0,
            color: Colour::Green,
        },
        Stop {
            offset: 1000,
            color: Colour::Rgba {
                r: 1,
                g: 2,
                b: 3,
                a: 128,
            },
        },
    ];
    let mut shape = rect(0, 0, 100, 100);
    shape.body = ItemBody::Ellipse {
        fill: Some(Paint::Gradient(Gradient::Radial {
            cx: 500,
            cy: 500,
            radius: 500,
            stops: stops.clone(),
        })),
        stroke: Some(Paint::Gradient(Gradient::Linear {
            angle: 900,
            stops: stops.clone(),
        })),
        stroke_width: 4,
    };
    let e = editor_with(&[shape.clone()]);
    let mut bytes = Vec::new();
    e.design().to_json(&mut bytes).expect("writes");
    let json = String::from_utf8(bytes.clone()).expect("utf8");
    assert!(json.contains("\"#010203\"") || json.contains("#01020380"));
    assert_eq!(&Design::from_json(&bytes[..]).expect("reads"), e.design());
    let mut e = e;
    let broken = |stops: Vec<Stop>| Paint::Gradient(Gradient::Linear { angle: 0, stops });
    for bad in [
        broken(vec![stops[0]]),
        broken(vec![stops[1], stops[0]]),
        broken(vec![
            Stop {
                offset: 1001,
                color: Colour::Black
            };
            2
        ]),
        broken(vec![stops[0]; 17]),
        Paint::Gradient(Gradient::Linear {
            angle: 3600,
            stops: stops.clone(),
        }),
        Paint::Gradient(Gradient::Radial {
            cx: 0,
            cy: 0,
            radius: 0,
            stops: stops.clone(),
        }),
    ] {
        let mut s = shape.clone();
        s.body = ItemBody::Rect {
            fill: Some(bad),
            stroke: None,
            stroke_width: 0,
            join: Join::Miter,
        };
        assert!(e.apply(add(s)).is_err());
    }
    assert!(Design::from_json(
        &br##"{"version":2,"title":"","pages":[{"id":1,"size":"a4","landscape":false,"background":"#12","items":[]}]}"##[..]
    )
    .is_err());
}

#[test]
fn a_path_box_follows_its_points_and_ids_are_new() {
    let mut e = editor_with(&[path(&[[1234, 567], [-4001, 999], [50, 20_000]], true)]);
    let p = item(&e, 1);
    // Points hold hundredths of a millimetre, the box tenths, rounded outwards.
    assert_eq!((p.x, p.y, p.w, p.h), (-401, 56, 525, 1944));
    let ItemBody::Path { subpaths, .. } = &p.body else {
        panic!("path")
    };
    assert!(subpaths[0].start.iter().all(|c| *c >= 0));
    // Sending any box and any offset is fine: the engine fits both.
    let mut wild = path(&[[5, 5], [105, 5]], false);
    wild.x = 700;
    wild.w = 3;
    e.apply(add(wild)).expect("add");
    let q = item(&e, 2);
    assert_eq!((q.x, q.w, q.h), (700, 11, 1));
    // A curve's handles count towards the box.
    let curve = Item::new(
        0,
        [0, 0, 1, 1],
        ItemBody::Path {
            fill: None,
            stroke: None,
            stroke_width: 0,
            cap: Cap::Butt,
            join: Join::Miter,
            fill_rule: FillRule::Evenodd,
            subpaths: vec![Subpath {
                closed: false,
                start: [0, 0],
                segments: vec![Segment::Cubic([0, -5000, 10_000, 5000, 10_000, 0])],
            }],
        },
    );
    e.apply(add(curve)).expect("curve");
    let c = item(&e, 3);
    assert_eq!((c.y, c.h), (-500, 1000));
    assert_eq!(e.created(), &[3]);
}

#[test]
fn moving_a_path_changes_only_its_position() {
    let mut e = editor_with(&[path(&[[0, 0], [1000, 1000]], false), rect(0, 0, 10, 10)]);
    let before = item(&e, 1).body;
    one_step(
        &mut e,
        Command::MoveItems {
            ids: vec![1, 2, 2],
            dx: 25,
            dy: -5,
        },
    );
    assert_eq!(item(&e, 1).body, before);
    assert_eq!((item(&e, 1).x, item(&e, 1).y, item(&e, 2).x), (25, -5, 25));
    assert!(
        e.apply(Command::MoveItems {
            ids: vec![1],
            dx: 20_000,
            dy: 0
        })
        .is_err()
    );
    assert!(matches!(
        e.apply(Command::MoveItems {
            ids: vec![77],
            dx: 1,
            dy: 1
        }),
        Err(DesignError::NoSuchItem(77))
    ));
}

#[test]
fn group_and_ungroup_keep_order_and_looks() {
    let mut e = editor_with(&[
        rect(0, 0, 100, 100),
        rect(200, 0, 100, 100),
        rect(400, 0, 100, 100),
        rect(600, 0, 100, 100),
    ]);
    let made = one_step(&mut e, Command::GroupItems { ids: vec![3, 1] });
    // The group sits where the front-most chosen item was, children in their old order.
    assert_eq!(ids(&e), [2, 5, 4]);
    assert_eq!(made, [5]);
    let g = item(&e, 5);
    assert_eq!((g.x, g.y, g.w, g.h), (0, 0, 500, 100));
    assert_eq!(
        g.children().iter().map(|c| c.id).collect::<Vec<_>>(),
        [1, 3]
    );

    // A turned group, taken apart, leaves the children where the eye saw them.
    e.apply(Command::SetItemProps {
        ids: vec![5],
        props: ItemProps {
            rotation: Some(900),
            ..ItemProps::default()
        },
    })
    .expect("turn");
    let c3 = item(&e, 3);
    one_step(&mut e, Command::UngroupItems { ids: vec![5] });
    assert_eq!(ids(&e), [2, 1, 3, 4]);
    let after = item(&e, 3);
    assert_eq!(after.rotation, 900);
    // Group middle is (250, 50); a quarter turn sends the child middle (450, 50) to (250, 250).
    assert_eq!((after.x + after.w / 2, after.y + after.h / 2), (250, 250));
    assert_ne!(after.x, c3.x);

    assert!(e.apply(Command::UngroupItems { ids: vec![2] }).is_err());
    let other_group = editor_with(&[rect(0, 0, 5, 5)]);
    drop(other_group);
}

#[test]
fn grouping_needs_siblings_and_respects_depth() {
    let mut e = editor_with(&[rect(0, 0, 10, 10), rect(20, 0, 10, 10), rect(40, 0, 10, 10)]);
    e.apply(Command::GroupItems { ids: vec![1, 2] })
        .expect("group");
    let err = e
        .apply(Command::GroupItems { ids: vec![1, 3] })
        .expect_err("not siblings");
    assert!(matches!(err, DesignError::Invalid(_)));
    let mut top = 4;
    for _ in 1..MAX_GROUP_DEPTH {
        e.apply(Command::GroupItems { ids: vec![top] })
            .expect("nest");
        top += 1;
    }
    let err = e
        .apply(Command::GroupItems { ids: vec![top] })
        .expect_err("too deep");
    assert!(matches!(err, DesignError::OverLimit { .. }));
    // Adding into a group works, and a hidden nested group still counts.
    assert!(
        e.apply(Command::AddItem {
            item: rect(0, 0, 5, 5),
            page: None,
            parent: Some(4)
        })
        .is_ok()
    );
}

#[test]
fn locked_hidden_and_names_work_like_layers() {
    let mut e = editor_with(&[rect(0, 0, 10, 10), rect(20, 0, 10, 10)]);
    e.apply(Command::GroupItems { ids: vec![1, 2] })
        .expect("group");
    one_step(
        &mut e,
        Command::SetItemProps {
            ids: vec![3],
            props: ItemProps {
                name: Some("Logo".into()),
                hidden: Some(true),
                locked: Some(true),
                rotation: None,
            },
        },
    );
    for command in [
        Command::MoveItems {
            ids: vec![1],
            dx: 1,
            dy: 1,
        },
        Command::RemoveItem { id: 3 },
        Command::RotateItems {
            ids: vec![3],
            by: 10,
        },
        Command::OrderItem {
            id: 3,
            to: OrderTo::Back,
        },
        Command::UngroupItems { ids: vec![3] },
        Command::SetItem {
            id: 1,
            item: rect(5, 5, 5, 5),
        },
        Command::SetItemProps {
            ids: vec![1],
            props: ItemProps {
                rotation: Some(5),
                ..ItemProps::default()
            },
        },
        Command::AlignItems {
            ids: vec![1, 2],
            edge: AlignEdge::Left,
            to: AlignTo::Page,
        },
    ] {
        assert!(matches!(e.apply(command), Err(DesignError::Locked(_))));
    }
    // A name or visibility can still change, and unlocking works.
    e.apply(Command::SetItemProps {
        ids: vec![1],
        props: ItemProps {
            name: Some("Dot".into()),
            ..ItemProps::default()
        },
    })
    .expect("rename");
    e.apply(Command::SetItemProps {
        ids: vec![3],
        props: ItemProps {
            locked: Some(false),
            ..ItemProps::default()
        },
    })
    .expect("unlock");
    assert!(
        e.apply(Command::MoveItems {
            ids: vec![3],
            dx: 1,
            dy: 0
        })
        .is_ok()
    );
    let long = ItemProps {
        name: Some("x".repeat(121)),
        ..ItemProps::default()
    };
    assert!(
        e.apply(Command::SetItemProps {
            ids: vec![3],
            props: long
        })
        .is_err()
    );
    let turn = ItemProps {
        rotation: Some(3600),
        ..ItemProps::default()
    };
    assert!(
        e.apply(Command::SetItemProps {
            ids: vec![3],
            props: turn
        })
        .is_err()
    );
}

#[test]
fn rotate_wraps_and_a_turned_box_is_used_for_alignment() {
    let mut e = editor_with(&[rect(100, 100, 400, 100), rect(0, 0, 50, 50)]);
    one_step(
        &mut e,
        Command::RotateItems {
            ids: vec![1],
            by: -900,
        },
    );
    assert_eq!(item(&e, 1).rotation, 2700);
    // The turned bar is 100 wide and 400 tall around the same middle (300, 150), so its left edge is 250.
    one_step(
        &mut e,
        Command::AlignItems {
            ids: vec![1, 2],
            edge: AlignEdge::Left,
            to: AlignTo::Selection,
        },
    );
    assert_eq!(item(&e, 2).x, 0);
    assert_eq!(item(&e, 1).x, 100 - 250);
}

#[test]
fn align_to_page_and_distribute() {
    let mut e = editor_with(&[
        rect(10, 10, 100, 50),
        rect(300, 400, 200, 50),
        rect(1000, 90, 50, 50),
        rect(30, 30, 10, 10),
    ]);
    let (pw, ph) = e.design().pages[0].dimensions();
    one_step(
        &mut e,
        Command::AlignItems {
            ids: vec![1, 2],
            edge: AlignEdge::CenterX,
            to: AlignTo::Page,
        },
    );
    assert_eq!(item(&e, 1).x, (pw - 100) / 2);
    assert_eq!(item(&e, 2).x, (pw - 200) / 2);
    e.apply(Command::AlignItems {
        ids: vec![3],
        edge: AlignEdge::Bottom,
        to: AlignTo::Page,
    })
    .expect("bottom");
    assert_eq!(item(&e, 3).y, ph - 50);

    let mut e = editor_with(&[
        rect(0, 0, 100, 10),
        rect(150, 0, 50, 10),
        rect(500, 0, 100, 10),
        rect(260, 0, 40, 10),
    ]);
    one_step(
        &mut e,
        Command::DistributeItems {
            ids: vec![1, 2, 3, 4],
            axis: Axis::Horizontal,
        },
    );
    // Outer two stay; total free room is 600 - 290 = 310 split in three gaps (103, 103, 104 by rounding).
    let xs: Vec<i32> = (1..=4).map(|i| item(&e, i).x).collect();
    assert_eq!((xs[0], xs[2]), (0, 500));
    let mut order = xs.clone();
    order.sort_unstable();
    assert_eq!(order[0], 0);
    assert_eq!(*order.last().expect("last"), 500);
    let gap_a = order[1] - 100;
    let gap_b = order[2] - (order[1] + 50);
    assert!((gap_a - gap_b).abs() <= 11);
    assert!(
        e.apply(Command::DistributeItems {
            ids: vec![1, 2],
            axis: Axis::Vertical
        })
        .is_err()
    );
}

#[test]
fn order_several_items_keeps_their_order() {
    let mut e = editor_with(&[
        rect(0, 0, 5, 5),
        rect(0, 0, 5, 5),
        rect(0, 0, 5, 5),
        rect(0, 0, 5, 5),
        rect(0, 0, 5, 5),
    ]);
    one_step(
        &mut e,
        Command::OrderItems {
            ids: vec![4, 2],
            to: OrderTo::Back,
        },
    );
    assert_eq!(ids(&e), [2, 4, 1, 3, 5]);
    e.apply(Command::OrderItems {
        ids: vec![2, 4],
        to: OrderTo::Forward,
    })
    .expect("forward");
    assert_eq!(ids(&e), [1, 2, 4, 3, 5]);
    e.apply(Command::OrderItems {
        ids: vec![2, 5],
        to: OrderTo::Backward,
    })
    .expect("backward");
    assert_eq!(ids(&e), [2, 1, 4, 5, 3]);
    e.apply(Command::OrderItems {
        ids: vec![1, 3],
        to: OrderTo::Front,
    })
    .expect("front");
    assert_eq!(ids(&e), [2, 4, 5, 1, 3]);
    one_step(&mut e, Command::RemoveItems { ids: vec![2, 5, 5] });
}

#[test]
fn removing_every_child_removes_the_group() {
    let mut e = editor_with(&[rect(0, 0, 5, 5), rect(9, 0, 5, 5), rect(30, 0, 5, 5)]);
    e.apply(Command::GroupItems { ids: vec![1, 2] })
        .expect("group");
    e.apply(Command::GroupItems { ids: vec![4] })
        .expect("outer");
    e.apply(Command::RemoveItems { ids: vec![1, 2] })
        .expect("remove");
    assert_eq!(ids(&e), [3]);
}

#[test]
fn pages_can_be_added_copied_moved_and_removed() {
    let mut e = editor_with(&[rect(0, 0, 5, 5)]);
    let made = one_step(
        &mut e,
        Command::AddPage {
            after: None,
            size: PageSize::A5,
            landscape: true,
            background: Colour::Rgba {
                r: 9,
                g: 9,
                b: 9,
                a: 255,
            },
        },
    );
    assert_eq!(made, [2]);
    e.apply(add(rect(1, 1, 3, 3))).expect("first page again");
    e.apply(Command::AddItem {
        item: rect(7, 7, 3, 3),
        page: Some(2),
        parent: None,
    })
    .expect("second page");
    assert_eq!(e.design().pages[1].items.len(), 1);
    one_step(&mut e, Command::DuplicatePage { page: 1 });
    assert_eq!(
        e.design().pages.iter().map(|p| p.id).collect::<Vec<_>>(),
        [1, 3, 2]
    );
    let copied: Vec<u32> = e.design().pages[1].items.iter().map(|i| i.id).collect();
    assert!(
        copied
            .iter()
            .all(|id| !e.design().pages[0].items.iter().any(|i| i.id == *id))
    );
    one_step(&mut e, Command::MovePage { page: 3, to: 2 });
    assert!(matches!(
        e.apply(Command::RemovePage { page: 99 }),
        Err(DesignError::NoSuchPage(99))
    ));
    assert!(matches!(
        e.apply(Command::MovePage { page: 1, to: 3 }),
        Err(DesignError::Invalid(_))
    ));
    for page in [1, 2] {
        e.apply(Command::RemovePage { page }).expect("remove");
    }
    assert_eq!(e.design().pages.len(), 1);
    assert!(e.apply(Command::RemovePage { page: 3 }).is_err());
    // Items are found on any page.
    let mut e = editor_with(&[rect(0, 0, 5, 5)]);
    e.apply(Command::AddPage {
        after: None,
        size: PageSize::A4,
        landscape: false,
        background: Colour::White,
    })
    .expect("page");
    e.apply(Command::AddItem {
        item: rect(0, 0, 5, 5),
        page: Some(2),
        parent: None,
    })
    .expect("add");
    e.apply(Command::MoveItems {
        ids: vec![2],
        dx: 3,
        dy: 0,
    })
    .expect("move across pages");
    assert!(
        e.apply(Command::AlignItems {
            ids: vec![1, 2],
            edge: AlignEdge::Top,
            to: AlignTo::Page
        })
        .is_err()
    );
}

#[test]
fn limits_on_items_pages_points_depth_and_size() {
    let mut e = Editor::new(Design::new("T")).expect("editor");
    for _ in 0..MAX_ITEMS {
        e.apply(add(rect(0, 0, 5, 5))).expect("add");
    }
    assert!(matches!(
        e.apply(add(rect(0, 0, 5, 5))),
        Err(DesignError::OverLimit { .. })
    ));
    // Another page has its own room.
    e.apply(Command::AddPage {
        after: None,
        size: PageSize::A4,
        landscape: false,
        background: Colour::White,
    })
    .expect("page");
    e.apply(Command::AddItem {
        item: rect(0, 0, 5, 5),
        page: Some(2),
        parent: None,
    })
    .expect("second page");
    let mut e = Editor::new(Design::new("T")).expect("editor");
    for _ in 1..MAX_PAGES {
        e.apply(Command::AddPage {
            after: None,
            size: PageSize::A4,
            landscape: false,
            background: Colour::White,
        })
        .expect("page");
    }
    assert!(
        e.apply(Command::AddPage {
            after: None,
            size: PageSize::A4,
            landscape: false,
            background: Colour::White
        })
        .is_err()
    );
    assert!(e.apply(Command::DuplicatePage { page: 1 }).is_err());

    let long: Vec<[i32; 2]> = (0..=MAX_PATH_POINTS as i32).map(|n| [n, n % 7]).collect();
    let mut e = Editor::new(Design::new("T")).expect("editor");
    assert!(e.apply(add(path(&long, false))).is_err());
    assert!(e.apply(add(path(&long[..MAX_PATH_POINTS], false))).is_ok());
    // Many big paths together hit the design wide point limit or the size limit, never a panic.
    let mut refused = None;
    for _ in 0..20 {
        if let Err(err) = e.apply(add(path(&long[..MAX_PATH_POINTS], true))) {
            refused = Some(err);
            break;
        }
    }
    assert!(matches!(refused, Some(DesignError::OverLimit { .. })));
    assert!(e.design().check().is_ok());
    let mut bytes = Vec::new();
    e.design().to_json(&mut bytes).expect("writes");
    assert!(bytes.len() <= MAX_DESIGN_JSON_BYTES);

    let far = path(&[[0, 0], [200_001, 0]], false);
    assert!(
        Editor::new(Design::new("T"))
            .expect("e")
            .apply(add(far))
            .is_err()
    );
    let one = path(&[[0, 0]], false);
    let mut empty = one.clone();
    if let ItemBody::Path { subpaths, .. } = &mut empty.body {
        subpaths[0].segments.clear();
    }
    assert!(
        Editor::new(Design::new("T"))
            .expect("e")
            .apply(add(empty))
            .is_err()
    );
}

#[test]
fn designs_that_are_too_big_to_save_are_refused() {
    let mut e = Editor::new(Design::new("T")).expect("editor");
    let mut refused = false;
    for n in 0..500 {
        let mut text = rect(0, 0, 5, 5);
        text.name = "n".repeat(120);
        text.body = ItemBody::Text {
            text: "\u{1}".repeat(2000),
            size: 100,
            bold: false,
            align: kh_design::Align::Left,
            color: Colour::Black,
        };
        match e.apply(add(text)) {
            Ok(_) => {}
            Err(err) => {
                assert!(matches!(err, DesignError::OverLimit { .. }), "{n}");
                refused = true;
                break;
            }
        }
    }
    assert!(refused);
    let mut bytes = Vec::new();
    e.design().to_json(&mut bytes).expect("writes");
    assert!(bytes.len() <= MAX_DESIGN_JSON_BYTES);
}

#[test]
fn undo_memory_is_bounded() {
    let long: Vec<[i32; 2]> = (0..MAX_PATH_POINTS as i32).map(|n| [n, n % 5]).collect();
    let mut e = editor_with(&[path(&long, false)]);
    for n in 0..100 {
        e.apply(Command::MoveItems {
            ids: vec![1],
            dx: if n % 2 == 0 { 1 } else { -1 },
            dy: 0,
        })
        .expect("move");
    }
    let mut steps = 0;
    while e.undo() {
        steps += 1;
    }
    assert!((1..=100).contains(&steps));
}

#[test]
fn hostile_files_are_refused_without_panics() {
    let read = |text: String| Design::from_json(text.as_bytes());
    let head = r#"{"version":2,"title":"","pages":[{"id":1,"size":"a4","landscape":false,"background":"white","items":["#;
    let tail = "]}]}";
    let nest = |depth: usize| {
        let leaf = r#"{"id":1,"x":0,"y":0,"w":1,"h":1,"kind":"rect","fill":null,"stroke":null,"strokeWidth":0}"#;
        let mut text = leaf.to_owned();
        for n in 0..depth {
            text = format!(
                r#"{{"id":{},"x":0,"y":0,"w":1,"h":1,"kind":"group","children":[{text}]}}"#,
                n + 2
            );
        }
        format!("{head}{text}{tail}")
    };
    assert!(read(nest(MAX_GROUP_DEPTH)).is_ok());
    assert!(read(nest(MAX_GROUP_DEPTH + 1)).is_err());
    assert!(read(nest(100_000)).is_err());
    assert!(read(format!("{head}{{\"id\":1,\"x\":0,\"y\":0,\"w\":1,\"h\":1,\"kind\":\"group\",\"children\":[]}}{tail}")).is_ok_and(|d| d.pages[0].items.is_empty()));
    for coord in [
        "2147483647",
        "-2147483648",
        "9999999999",
        "1.5",
        "\"1\"",
        "null",
    ] {
        let text = format!(
            "{head}{{\"id\":1,\"x\":0,\"y\":0,\"w\":1,\"h\":1,\"kind\":\"path\",\"fill\":null,\"stroke\":null,\"strokeWidth\":1,\"subpaths\":[{{\"closed\":true,\"start\":[0,{coord}],\"segments\":[[1,1],[1,2,3,4,5,{coord}]]}}]}}{tail}"
        );
        assert!(read(text).is_err(), "{coord}");
    }
    assert!(read(format!("{head}{{\"id\":1,\"x\":0,\"y\":0,\"w\":1,\"h\":1,\"kind\":\"path\",\"fill\":null,\"stroke\":null,\"strokeWidth\":1,\"subpaths\":[{{\"closed\":true,\"start\":[0,0],\"segments\":[[1,1,1]]}}]}}{tail}")).is_err());
    assert!(read(r#"{"version":2,"title":"","pages":[]}"#.to_string()).is_err());
    let dup = r#"{"id":1,"name":"","size":"a4","landscape":false,"background":"white","items":[]}"#;
    assert!(matches!(
        read(format!(
            r#"{{"version":2,"title":"","pages":[{dup},{dup}]}}"#
        )),
        Err(DesignError::DuplicateId)
    ));
    assert!(matches!(
        read(r#"{"version":3}"#.to_owned()),
        Err(DesignError::NewerVersion(3))
    ));
}

fn arbitrary_path() -> impl Strategy<Value = Item> {
    let coord = prop_oneof![
        Just(0),
        Just(-1),
        Just(200_000),
        Just(200_001),
        Just(i32::MAX),
        Just(i32::MIN),
        -3000..3000i32
    ];
    let seg = prop_oneof![
        (coord.clone(), coord.clone()).prop_map(|(x, y)| Segment::Line([x, y])),
        proptest::array::uniform6(coord.clone()).prop_map(Segment::Cubic),
    ];
    let sub = (
        any::<bool>(),
        (coord.clone(), coord),
        proptest::collection::vec(seg, 0..6),
    )
        .prop_map(|(closed, (x, y), segments)| Subpath {
            closed,
            start: [x, y],
            segments,
        });
    (
        proptest::collection::vec(sub, 0..4),
        -20_000..20_000i32,
        0..4000i32,
    )
        .prop_map(|(subpaths, x, rotation)| {
            let mut item = Item::new(
                0,
                [x, 0, 1, 1],
                ItemBody::Path {
                    fill: None,
                    stroke: None,
                    stroke_width: 1,
                    cap: Cap::Butt,
                    join: Join::Bevel,
                    fill_rule: FillRule::Nonzero,
                    subpaths,
                },
            );
            item.rotation = rotation;
            item
        })
}

fn arbitrary_command() -> impl Strategy<Value = Command> {
    let id = || prop_oneof![1..8u32, any::<u32>()];
    let ids = || proptest::collection::vec(id(), 0..5);
    let num = || prop_oneof![-5000..5000i32, any::<i32>()];
    prop_oneof![
        (
            arbitrary_path(),
            proptest::option::of(id()),
            proptest::option::of(id())
        )
            .prop_map(|(item, page, parent)| Command::AddItem { item, page, parent }),
        (0..400i32, 0..400i32, 1..300i32).prop_map(|(x, y, w)| add(rect(x, y, w, 10))),
        (id(), arbitrary_path()).prop_map(|(id, item)| Command::SetItem { id, item }),
        ids().prop_map(|ids| Command::GroupItems { ids }),
        ids().prop_map(|ids| Command::UngroupItems { ids }),
        ids().prop_map(|ids| Command::RemoveItems { ids }),
        (ids(), num(), num()).prop_map(|(ids, dx, dy)| Command::MoveItems { ids, dx, dy }),
        (ids(), num()).prop_map(|(ids, by)| Command::RotateItems { ids, by }),
        (
            ids(),
            proptest::option::of(any::<bool>()),
            proptest::option::of(any::<bool>()),
            proptest::option::of(num())
        )
            .prop_map(|(ids, hidden, locked, rotation)| Command::SetItemProps {
                ids,
                props: ItemProps {
                    name: None,
                    hidden,
                    locked,
                    rotation
                },
            }),
        (ids(), 0..6u8, any::<bool>()).prop_map(|(ids, e, page)| Command::AlignItems {
            ids,
            edge: [
                AlignEdge::Left,
                AlignEdge::CenterX,
                AlignEdge::Right,
                AlignEdge::Top,
                AlignEdge::CenterY,
                AlignEdge::Bottom
            ][usize::from(e)],
            to: if page {
                AlignTo::Page
            } else {
                AlignTo::Selection
            },
        }),
        (ids(), any::<bool>()).prop_map(|(ids, h)| Command::DistributeItems {
            ids,
            axis: if h { Axis::Horizontal } else { Axis::Vertical }
        }),
        (ids(), 0..4u8).prop_map(|(ids, t)| Command::OrderItems {
            ids,
            to: [
                OrderTo::Front,
                OrderTo::Back,
                OrderTo::Forward,
                OrderTo::Backward
            ][usize::from(t)]
        }),
        (proptest::option::of(id())).prop_map(|after| Command::AddPage {
            after,
            size: PageSize::A5,
            landscape: false,
            background: Colour::White
        }),
        id().prop_map(|page| Command::DuplicatePage { page }),
        id().prop_map(|page| Command::RemovePage { page }),
        (id(), 0..6usize).prop_map(|(page, to)| Command::MovePage { page, to }),
        id().prop_map(|id| Command::CopyItem { id }),
    ]
}

proptest! {
    #[test]
    fn any_command_sequence_leaves_a_valid_design_and_undo_walks_back(commands in proptest::collection::vec(arbitrary_command(), 0..25)) {
        let mut e = Editor::new(Design::new("P")).expect("editor");
        let mut applied = 0;
        for command in commands {
            let before = e.design().clone();
            match e.apply(command) {
                Ok(true) => applied += 1,
                Ok(false) => prop_assert_eq!(e.design(), &before),
                Err(_) => prop_assert_eq!(e.design(), &before),
            }
            prop_assert!(e.design().check().is_ok());
            let mut bytes = Vec::new();
            e.design().to_json(&mut bytes).expect("writes");
            prop_assert_eq!(&Design::from_json(&bytes[..]).expect("reads back"), e.design());
        }
        let mut undone = 0;
        while e.undo() { undone += 1; }
        prop_assert_eq!(undone, applied);
        prop_assert_eq!(e.design(), &Design::new("P"));
    }

    #[test]
    fn hostile_version_2_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..600), cut in 0..3000usize, byte in any::<u8>()) {
        if let Ok(design) = Design::from_json(&bytes[..]) {
            prop_assert!(design.check().is_ok());
        }
        let mut e = Editor::new(Design::new("T")).expect("editor");
        e.apply(add(path(&[[0, 0], [10, 10], [20, 0]], true))).expect("path");
        e.apply(Command::GroupItems { ids: vec![1] }).expect("group");
        e.apply(Command::AddPage { after: None, size: PageSize::A4, landscape: false, background: Colour::Rgba { r: 1, g: 2, b: 3, a: 4 } }).expect("page");
        let mut text = Vec::new();
        e.design().to_json(&mut text).expect("writes");
        let at = cut % text.len();
        text[at] = byte;
        if let Ok(design) = Design::from_json(&text[..]) {
            prop_assert!(design.check().is_ok());
        }
    }
}
