//! Combining shapes: join, cut out and keep overlap, what they refuse, and the safety limits.

use kh_design::{
    Cap, Colour, CombineMode, Command, Design, DesignError, Editor, FillRule, Item, ItemBody, Join,
    Paint, Segment, Subpath,
};

fn rect(x: i32, y: i32, w: i32, h: i32, fill: Colour) -> Item {
    Item::new(
        0,
        [x, y, w, h],
        ItemBody::Rect {
            fill: Some(fill.into()),
            stroke: Some(Colour::Black.into()),
            stroke_width: 7,
            join: Join::Round,
        },
    )
}

fn ellipse(x: i32, y: i32, w: i32, h: i32) -> Item {
    Item::new(
        0,
        [x, y, w, h],
        ItemBody::Ellipse {
            fill: Some(Colour::Yellow.into()),
            stroke: None,
            stroke_width: 0,
        },
    )
}

fn path_item(subpaths: Vec<Subpath>, rule: FillRule) -> Item {
    Item::new(
        0,
        [0, 0, 1, 1],
        ItemBody::Path {
            fill: Some(Colour::Grey.into()),
            stroke: None,
            stroke_width: 0,
            cap: Cap::Butt,
            join: Join::Miter,
            fill_rule: rule,
            subpaths,
        },
    )
}

fn polygon(points: &[[i32; 2]]) -> Subpath {
    Subpath {
        closed: true,
        start: points[0],
        segments: points[1..].iter().map(|p| Segment::Line(*p)).collect(),
    }
}

fn add(e: &mut Editor, item: Item) -> u32 {
    e.apply(Command::AddItem {
        item,
        page: None,
        parent: None,
    })
    .expect("add");
    e.created()[0]
}

fn editor() -> Editor {
    Editor::new(Design::new("T")).expect("editor")
}

fn combine(e: &mut Editor, ids: &[u32], mode: CombineMode) -> Result<bool, DesignError> {
    e.apply(Command::CombineItems {
        ids: ids.to_vec(),
        mode,
    })
}

fn top_items(e: &Editor) -> &[Item] {
    &e.design().pages[0].items
}

fn message(e: Result<bool, DesignError>) -> String {
    e.expect_err("should be refused").to_string()
}

/// The subpaths of a path item and where its corner is, in whole tenths.
fn subpaths(item: &Item) -> (&[Subpath], i32, i32) {
    match &item.body {
        ItemBody::Path { subpaths, .. } => (subpaths, item.x, item.y),
        _ => panic!("not a path"),
    }
}

/// Outlines of a path item in page hundredths, with curves cut into short lines.
fn outlines(item: &Item) -> Vec<Vec<(f64, f64)>> {
    let (subs, ox, oy) = subpaths(item);
    let (ox, oy) = (f64::from(ox) * 10.0, f64::from(oy) * 10.0);
    subs.iter()
        .map(|s| {
            let at = |p: [i32; 2]| (ox + f64::from(p[0]), oy + f64::from(p[1]));
            let mut out = vec![at(s.start)];
            let mut here = at(s.start);
            for seg in &s.segments {
                match *seg {
                    Segment::Line(p) => {
                        here = at(p);
                        out.push(here);
                    }
                    Segment::Cubic([a, b, c, d, e, f]) => {
                        let (p0, p1, p2, p3) = (here, at([a, b]), at([c, d]), at([e, f]));
                        for n in 1..=24 {
                            let t = f64::from(n) / 24.0;
                            let m = 1.0 - t;
                            let x = m * m * m * p0.0
                                + 3.0 * m * m * t * p1.0
                                + 3.0 * m * t * t * p2.0
                                + t * t * t * p3.0;
                            let y = m * m * m * p0.1
                                + 3.0 * m * m * t * p1.1
                                + 3.0 * m * t * t * p2.1
                                + t * t * t * p3.1;
                            out.push((x, y));
                        }
                        here = at([e, f]);
                    }
                }
            }
            out
        })
        .collect()
}

/// True when the point (page hundredths) is inside, counting winding numbers like the renderer does.
fn covers(item: &Item, x: f64, y: f64) -> bool {
    let mut winding = 0;
    for poly in outlines(item) {
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a.1 <= y) != (b.1 <= y) {
                let at = a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0);
                if at > x {
                    winding += if b.1 > a.1 { 1 } else { -1 };
                }
            }
        }
    }
    winding != 0
}

/// Page hundredths of a point given in tenths of a millimetre.
fn at(x: i32, y: i32) -> (f64, f64) {
    (f64::from(x) * 10.0, f64::from(y) * 10.0)
}

fn star(points: usize, step: usize, radius: f64) -> Vec<[i32; 2]> {
    (0..points)
        .map(|i| {
            let a = (i * step) as f64 / points as f64 * std::f64::consts::TAU;
            [
                (radius + radius * a.cos()).round() as i32,
                (radius + radius * a.sin()).round() as i32,
            ]
        })
        .collect()
}

#[test]
fn join_makes_one_path_with_the_bottom_look_and_place() {
    let mut e = editor();
    let a = add(&mut e, rect(100, 100, 400, 300, Colour::Green));
    let b = add(&mut e, rect(300, 200, 400, 300, Colour::Yellow));
    let c = add(&mut e, rect(2000, 2000, 50, 50, Colour::White));
    combine(&mut e, &[b, a], CombineMode::Join).expect("join");
    let items = top_items(&e);
    assert_eq!(items.len(), 2, "one path and the untouched rectangle");
    let made = &items[0];
    assert_eq!(items[1].id, c);
    assert_eq!(e.created(), [made.id]);
    let ItemBody::Path {
        fill,
        stroke,
        stroke_width,
        join,
        ..
    } = &made.body
    else {
        panic!("a path")
    };
    assert_eq!(*fill, Some(Paint::from(Colour::Green)));
    assert_eq!(*stroke, Some(Paint::from(Colour::Black)));
    assert_eq!((*stroke_width, *join), (7, Join::Round));
    assert_eq!((made.x, made.y, made.w, made.h), (100, 100, 600, 400));
    assert!(covers(made, at(150, 150).0, at(150, 150).1));
    assert!(covers(made, at(650, 450).0, at(650, 450).1));
    assert!(
        !covers(made, at(650, 150).0, at(650, 150).1),
        "the corner that neither covers"
    );
    assert_eq!(subpaths(made).0.len(), 1);
}

#[test]
fn it_is_one_undo_step() {
    let mut e = editor();
    let a = add(&mut e, rect(100, 100, 400, 300, Colour::Green));
    let b = add(&mut e, rect(300, 200, 400, 300, Colour::Yellow));
    let before = e.design().clone();
    combine(&mut e, &[a, b], CombineMode::Join).expect("join");
    assert_ne!(e.design(), &before);
    assert!(e.undo());
    assert_eq!(e.design(), &before);
    assert!(e.redo());
    assert_eq!(top_items(&e).len(), 1);
}

#[test]
fn cut_out_makes_a_hole_that_survives_saving() {
    let mut e = editor();
    let big = add(&mut e, rect(100, 100, 1000, 1000, Colour::Green));
    let small = add(&mut e, ellipse(400, 400, 300, 300));
    combine(&mut e, &[small, big], CombineMode::CutOut).expect("cut");
    let made = &top_items(&e)[0];
    assert_eq!(top_items(&e).len(), 1);
    let (subs, _, _) = subpaths(made);
    assert_eq!(subs.len(), 2, "outside and the hole");
    assert!(
        subs.iter()
            .any(|s| s.segments.iter().any(|g| matches!(g, Segment::Cubic(_)))),
        "curves are kept"
    );
    assert!(covers(made, at(150, 150).0, at(150, 150).1));
    assert!(!covers(made, at(550, 550).0, at(550, 550).1), "the hole");
    let mut bytes = Vec::new();
    e.design().to_json(&mut bytes).expect("write");
    let again = Design::from_json(bytes.as_slice()).expect("read");
    assert_eq!(&again, e.design());
}

#[test]
fn keep_overlap_leaves_only_the_shared_area() {
    let mut e = editor();
    let a = add(&mut e, rect(100, 100, 400, 300, Colour::Green));
    let b = add(&mut e, rect(300, 200, 400, 300, Colour::Yellow));
    combine(&mut e, &[a, b], CombineMode::KeepOverlap).expect("overlap");
    let made = &top_items(&e)[0];
    assert_eq!((made.x, made.y, made.w, made.h), (300, 200, 200, 200));
}

#[test]
fn turned_shapes_are_combined_where_they_are_drawn() {
    let mut e = editor();
    let a = add(&mut e, rect(100, 100, 400, 100, Colour::Green));
    let mut turned = rect(100, 100, 400, 100, Colour::Yellow);
    turned.rotation = 900;
    let b = add(&mut e, turned);
    // A quarter turn about the middle (300, 150) makes it 100 wide and 400 tall.
    combine(&mut e, &[a, b], CombineMode::KeepOverlap).expect("overlap");
    let made = &top_items(&e)[0];
    assert_eq!((made.x, made.y, made.w, made.h), (250, 100, 100, 100));
    assert_eq!(made.rotation, 0);
}

#[test]
fn a_turned_ellipse_and_a_group_work_too() {
    let mut e = editor();
    let a = add(&mut e, rect(0, 0, 300, 300, Colour::Green));
    let mut turned = ellipse(200, 100, 400, 100);
    turned.rotation = 450;
    let b = add(&mut e, turned);
    let c = add(&mut e, rect(1000, 0, 100, 100, Colour::White));
    let d = add(&mut e, rect(1200, 0, 100, 100, Colour::White));
    e.apply(Command::GroupItems { ids: vec![c, d] })
        .expect("group");
    let group = e.created()[0];
    combine(&mut e, &[a, b, group], CombineMode::Join).expect("join");
    let made = &top_items(&e)[0];
    assert_eq!(top_items(&e).len(), 1);
    assert_eq!(subpaths(made).0.len(), 3, "the shape and the two squares");
}

#[test]
fn a_shape_inside_a_group_can_be_chosen_by_itself() {
    let mut e = editor();
    let a = add(&mut e, rect(0, 0, 300, 300, Colour::Green));
    let b = add(&mut e, rect(200, 0, 300, 300, Colour::Yellow));
    let c = add(&mut e, rect(900, 900, 100, 100, Colour::White));
    e.apply(Command::GroupItems { ids: vec![b, c] })
        .expect("group");
    combine(&mut e, &[a, b], CombineMode::Join).expect("join");
    let items = top_items(&e);
    assert_eq!(
        items.len(),
        2,
        "the joined path, then the group left with the square"
    );
    assert!(matches!(items[0].body, ItemBody::Path { .. }));
    assert_eq!(items[1].children().len(), 1);
}

#[test]
fn the_star_case_keeps_its_hole_and_joins_with_a_far_square() {
    let mut e = editor();
    let points = star(5, 2, 500.0);
    let pentagram = add(&mut e, path_item(vec![polygon(&points)], FillRule::Evenodd));
    let far = add(&mut e, rect(1500, 0, 200, 200, Colour::Green));
    combine(&mut e, &[pentagram, far], CombineMode::Join).expect("join");
    let made = &top_items(&e)[0];
    let (subs, _, _) = subpaths(made);
    // With the even-odd rule a five-point star is five separate tips round an empty middle.
    assert_eq!(subs.len(), 6, "five tips and the square");
    assert!(
        !covers(made, 500.0, 500.0),
        "the middle of a pentagram is empty"
    );
    assert!(covers(made, 900.0, 500.0), "a tip is filled");
    assert!(
        covers(made, at(1600, 100).0, at(1600, 100).1),
        "the far square"
    );
}

#[test]
fn a_star_with_too_many_crossings_is_refused_and_nothing_changes() {
    let mut e = editor();
    let wild = add(
        &mut e,
        path_item(vec![polygon(&star(3001, 1000, 4000.0))], FillRule::Evenodd),
    );
    let other = add(&mut e, rect(0, 0, 1000, 1000, Colour::Green));
    let before = e.design().clone();
    let text = message(combine(&mut e, &[wild, other], CombineMode::Join));
    assert!(text.contains("too detailed"), "{text}");
    assert_eq!(e.design(), &before);
    assert!(!e.can_redo());
    assert!(e.undo(), "only the two adds are in the history");
    assert!(e.undo());
    assert!(!e.undo());
}

#[test]
fn a_result_over_the_point_limit_is_refused() {
    let mut e = editor();
    let round = |cx: i32| {
        let points: Vec<[i32; 2]> = (0..3000)
            .map(|i| {
                let a = f64::from(i) / 3000.0 * std::f64::consts::TAU;
                [
                    (4000.0 + 4000.0 * a.cos()) as i32,
                    (4000.0 + 4000.0 * a.sin()) as i32,
                ]
            })
            .collect();
        let mut item = path_item(vec![polygon(&points)], FillRule::Nonzero);
        item.x = cx;
        item
    };
    let a = add(&mut e, round(0));
    let b = add(&mut e, round(1000));
    let before = e.design().clone();
    let text = message(combine(&mut e, &[a, b], CombineMode::Join));
    assert!(text.contains("too many points"), "{text}");
    assert_eq!(e.design(), &before);
}

#[test]
fn an_empty_result_says_so_and_changes_nothing() {
    let mut e = editor();
    let low = add(&mut e, rect(100, 100, 200, 200, Colour::Green));
    let high = add(&mut e, rect(50, 50, 400, 400, Colour::Yellow));
    let apart = add(&mut e, rect(2000, 2000, 100, 100, Colour::White));
    let before = e.design().clone();
    let cut = message(combine(&mut e, &[low, high], CombineMode::CutOut));
    assert!(cut.contains("nothing would be left"), "{cut}");
    let none = message(combine(&mut e, &[low, apart], CombineMode::KeepOverlap));
    assert!(none.contains("do not overlap"), "{none}");
    assert_eq!(e.design(), &before);
}

#[test]
fn lines_text_pictures_and_open_paths_are_refused_in_plain_words() {
    let mut e = editor();
    let base = add(&mut e, rect(0, 0, 500, 500, Colour::Green));
    let line = add(
        &mut e,
        Item::new(
            0,
            [0, 0, 300, 0],
            ItemBody::Line {
                color: Colour::Black,
                stroke_width: 5,
                flip: false,
                reverse: false,
                cap: Cap::Butt,
                from: None,
                to: None,
                start_arrow: false,
                end_arrow: false,
            },
        ),
    );
    let text = add(
        &mut e,
        Item::new(
            0,
            [0, 0, 300, 100],
            ItemBody::Text {
                text: "Hi".into(),
                size: 100,
                bold: false,
                align: kh_design::Align::Left,
                color: Colour::Black,
            },
        ),
    );
    let picture = add(
        &mut e,
        Item::new(
            0,
            [0, 0, 300, 300],
            ItemBody::Picture {
                picture_id: "p".into(),
                alt: String::new(),
                fit: kh_design::PictureFit::Cover,
                adjust: kh_design::PictureAdjust::default(),
            },
        ),
    );
    let open = add(
        &mut e,
        path_item(
            vec![Subpath {
                closed: false,
                ..polygon(&[[0, 0], [1000, 0], [1000, 1000]])
            }],
            FillRule::Nonzero,
        ),
    );
    let before = e.design().clone();
    for other in [line, text, picture] {
        let said = message(combine(&mut e, &[base, other], CombineMode::Join));
        assert!(said.contains("Lines, text and pictures cannot"), "{said}");
    }
    let said = message(combine(&mut e, &[base, open], CombineMode::Join));
    assert!(said.contains("Open lines"), "{said}");
    assert_eq!(e.design(), &before);
}

#[test]
fn one_shape_locked_or_hidden_or_turned_group_members_are_refused() {
    let mut e = editor();
    let a = add(&mut e, rect(0, 0, 300, 300, Colour::Green));
    let b = add(&mut e, rect(200, 0, 300, 300, Colour::Yellow));
    assert!(message(combine(&mut e, &[a], CombineMode::Join)).contains("two or more"));
    assert!(message(combine(&mut e, &[a, a], CombineMode::Join)).contains("two or more"));
    e.apply(Command::SetItemProps {
        ids: vec![b],
        props: kh_design::ItemProps {
            hidden: Some(true),
            ..Default::default()
        },
    })
    .expect("hide");
    assert!(message(combine(&mut e, &[a, b], CombineMode::Join)).contains("hidden"));
    e.apply(Command::SetItemProps {
        ids: vec![b],
        props: kh_design::ItemProps {
            hidden: Some(false),
            locked: Some(true),
            ..Default::default()
        },
    })
    .expect("lock");
    assert!(matches!(
        combine(&mut e, &[a, b], CombineMode::Join),
        Err(DesignError::Locked(_))
    ));
    assert!(matches!(
        combine(&mut e, &[a, 999], CombineMode::Join),
        Err(DesignError::NoSuchItem(999))
    ));
}

#[test]
fn shapes_inside_a_turned_group_are_refused() {
    let mut e = editor();
    let a = add(&mut e, rect(0, 0, 300, 300, Colour::Green));
    let b = add(&mut e, rect(200, 0, 300, 300, Colour::Yellow));
    let c = add(&mut e, rect(900, 900, 100, 100, Colour::White));
    e.apply(Command::GroupItems { ids: vec![b, c] })
        .expect("group");
    let group = e.created()[0];
    e.apply(Command::RotateItems {
        ids: vec![group],
        by: 300,
    })
    .expect("turn");
    let said = message(combine(&mut e, &[a, b], CombineMode::Join));
    assert!(said.contains("Ungroup first"), "{said}");
    // The turned group itself can be chosen.
    combine(&mut e, &[a, group], CombineMode::Join).expect("join with the group");
}

#[test]
fn the_command_reads_from_plain_json() {
    let command: Command =
        serde_json::from_str(r#"{"kind":"combineItems","ids":[1,2],"mode":"keepOverlap"}"#)
            .expect("json");
    assert_eq!(
        command,
        Command::CombineItems {
            ids: vec![1, 2],
            mode: CombineMode::KeepOverlap
        }
    );
}

#[test]
fn a_big_curvy_pair_still_combines() {
    let blob = |wobble: f64| {
        let points: Vec<[i32; 2]> = (0..2000)
            .map(|i| {
                let a = f64::from(i) / 2000.0 * std::f64::consts::TAU;
                let r = 3000.0 + 300.0 * (a * 7.0 + wobble).sin();
                [(4000.0 + r * a.cos()) as i32, (4000.0 + r * a.sin()) as i32]
            })
            .collect();
        path_item(vec![polygon(&points)], FillRule::Nonzero)
    };
    let mut e = editor();
    let a = add(&mut e, blob(0.0));
    let b = add(&mut e, blob(1.0));
    combine(&mut e, &[a, b], CombineMode::CutOut).expect("cut");
    assert!(!top_items(&e).is_empty());
}
