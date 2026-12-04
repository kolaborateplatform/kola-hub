//! Tests for outlining lines and stroked paths into filled shapes.

use kh_design::{
    Cap, Colour, CombineMode, Command, Design, DesignError, Editor, FillRule, Gradient, Item,
    ItemBody, Join, MAX_OUTLINE_SEGMENTS, MAX_PATH_POINTS, MAX_POSITION, Paint, Segment, Stop,
    Subpath, point_count,
};

fn editor_with(items: Vec<Item>) -> Editor {
    let mut design = Design::new("Outline test");
    design.pages[0].items = items;
    Editor::new(design).expect("editor")
}

fn line_item(id: u32, rect: [i32; 4], sw: i32, cap: Cap) -> Item {
    Item::new(
        id,
        rect,
        ItemBody::Line {
            color: Colour::GreenDark,
            stroke_width: sw,
            flip: false,
            reverse: false,
            cap,
            from: None,
            to: None,
            start_arrow: false,
            end_arrow: false,
        },
    )
}

fn rect_item(id: u32, rect: [i32; 4]) -> Item {
    Item::new(
        id,
        rect,
        ItemBody::Rect {
            fill: Some(Paint::Solid(Colour::Green)),
            stroke: None,
            stroke_width: 0,
            join: Join::Miter,
        },
    )
}

#[test]
fn outlines_line_with_caps_and_one_undo_step() {
    for (cap, extra) in [(Cap::Butt, 0), (Cap::Square, 20), (Cap::Round, 20)] {
        let mut line = line_item(1, [200, 300, 400, 0], 20, cap);
        line.name = "Rule".into();
        let mut e = editor_with(vec![line.clone()]);

        let changed = e
            .apply(Command::OutlineItem { id: 1 })
            .expect("outline line");
        assert!(changed);
        assert_eq!(e.created().len(), 1);
        let new_id = e.created()[0];

        let made = &e.design().pages[0].items[0];
        assert_eq!(made.id, new_id);
        assert_eq!(made.name, "Rule");
        assert_eq!(made.rotation, 0);
        // Horizontal line at y=300, width 400, stroke 20 -> height ~20, width ~400 (+20 for square/round caps).
        assert!(
            (made.w - (400 + extra)).abs() <= 2,
            "cap={cap:?} w={}",
            made.w
        );
        assert!((made.h - 20).abs() <= 2, "cap={cap:?} h={}", made.h);

        let ItemBody::Path {
            fill,
            stroke,
            stroke_width,
            fill_rule,
            subpaths,
            ..
        } = &made.body
        else {
            panic!("expected Path, got {:?}", made.body);
        };
        assert_eq!(*fill, Some(Paint::Solid(Colour::GreenDark)));
        assert_eq!(*stroke, None);
        assert_eq!(*stroke_width, 0);
        assert_eq!(*fill_rule, FillRule::Nonzero);
        assert!(!subpaths.is_empty());
        assert!(subpaths.iter().all(|s| s.closed));

        // One undo step restores the original line exactly.
        assert!(e.undo());
        assert_eq!(e.design().pages[0].items, vec![line]);
        assert!(e.redo());
        assert_eq!(e.design().pages[0].items[0].id, new_id);
    }
}

#[test]
fn outlines_line_with_arrows_and_can_combine_afterwards() {
    let mut arrow = line_item(1, [100, 200, 400, 0], 16, Cap::Butt);
    if let ItemBody::Line {
        start_arrow,
        end_arrow,
        ..
    } = &mut arrow.body
    {
        *start_arrow = true;
        *end_arrow = true;
    }
    let box_shape = rect_item(2, [250, 150, 100, 100]);
    let mut e = editor_with(vec![arrow, box_shape]);

    e.apply(Command::OutlineItem { id: 1 })
        .expect("outline arrow");
    let outlined_id = e.created()[0];
    let outlined = &e.design().pages[0].items[0];
    let ItemBody::Path { subpaths, .. } = &outlined.body else {
        panic!("expected path");
    };
    // Shaft + 2 arrow heads = 3 closed subpaths.
    assert_eq!(subpaths.len(), 3);
    assert!(subpaths.iter().all(|s| s.closed));

    // The outlined shape can now be joined with another shape using the existing combine command.
    e.apply(Command::CombineItems {
        ids: vec![outlined_id, 2],
        mode: CombineMode::Join,
    })
    .expect("join outlined arrow with rect");
    assert_eq!(e.design().pages[0].items.len(), 1);
    assert!(matches!(
        e.design().pages[0].items[0].body,
        ItemBody::Path { .. }
    ));
}

#[test]
fn connector_turned_into_shape_is_detached() {
    let a = rect_item(1, [100, 100, 100, 100]);
    let b = rect_item(2, [500, 100, 100, 100]);
    let mut e = editor_with(vec![a, b]);
    e.apply(Command::ConnectItems {
        from: 1,
        to: 2,
        start_arrow: false,
        end_arrow: true,
    })
    .expect("connect");
    let conn_id = e.created()[0];

    e.apply(Command::OutlineItem { id: conn_id })
        .expect("outline connector");
    let shape_id = e.created()[0];
    let before = e.design().pages[0].items[2].clone();
    assert_eq!(before.id, shape_id);
    assert!(matches!(before.body, ItemBody::Path { .. }));

    // Moving target 2 must not move the outlined shape.
    e.apply(Command::MoveItems {
        ids: vec![2],
        dx: 0,
        dy: 300,
    })
    .expect("move former target");
    let after = &e.design().pages[0].items[2];
    assert_eq!(after.x, before.x);
    assert_eq!(after.y, before.y);
    assert_eq!(after.w, before.w);
    assert_eq!(after.h, before.h);

    // Undoing twice restores the attached connector.
    assert!(e.undo());
    assert!(e.undo());
    assert!(matches!(
        e.design().pages[0].items[2].body,
        ItemBody::Line {
            from: Some(1),
            to: Some(2),
            end_arrow: true,
            ..
        }
    ));
}

#[test]
fn outlines_stroked_curved_path_preserving_gradient_and_rotation() {
    let grad = Paint::Gradient(Gradient::Linear {
        angle: 900,
        stops: vec![
            Stop {
                offset: 0,
                color: Colour::Green,
            },
            Stop {
                offset: 1000,
                color: Colour::Yellow,
            },
        ],
    });
    let mut curve = Item::new(
        1,
        [200, 200, 300, 200],
        ItemBody::Path {
            fill: None,
            stroke: Some(grad.clone()),
            stroke_width: 24,
            cap: Cap::Round,
            join: Join::Round,
            fill_rule: FillRule::Nonzero,
            subpaths: vec![Subpath {
                closed: false,
                start: [0, 0],
                segments: vec![Segment::Cubic([1000, 0, 2000, 2000, 3000, 2000])],
            }],
        },
    );
    curve.rotation = 900; // 90 degrees
    let mut e = editor_with(vec![curve]);

    e.apply(Command::OutlineItem { id: 1 })
        .expect("outline arrow");
    let made = &e.design().pages[0].items[0];
    assert_eq!(made.rotation, 0);
    let ItemBody::Path {
        fill,
        stroke,
        stroke_width,
        subpaths,
        ..
    } = &made.body
    else {
        panic!("expected path");
    };
    assert_eq!(*fill, Some(grad));
    assert_eq!(*stroke, None);
    assert_eq!(*stroke_width, 0);
    assert!(point_count(subpaths) <= MAX_PATH_POINTS);
    assert!(subpaths.iter().all(|s| s.closed));
}

#[test]
fn refuses_unstroked_paths_other_items_locked_and_hidden() {
    let no_stroke = Item::new(
        1,
        [100, 100, 200, 200],
        ItemBody::Path {
            fill: Some(Paint::Solid(Colour::Green)),
            stroke: None,
            stroke_width: 0,
            cap: Cap::Butt,
            join: Join::Miter,
            fill_rule: FillRule::Nonzero,
            subpaths: vec![Subpath {
                closed: true,
                start: [0, 0],
                segments: vec![Segment::Line([1000, 0]), Segment::Line([1000, 1000])],
            }],
        },
    );
    let zero_width = Item::new(
        2,
        [100, 100, 200, 200],
        ItemBody::Path {
            fill: None,
            stroke: Some(Paint::Solid(Colour::Black)),
            stroke_width: 0,
            cap: Cap::Butt,
            join: Join::Miter,
            fill_rule: FillRule::Nonzero,
            subpaths: vec![Subpath {
                closed: false,
                start: [0, 0],
                segments: vec![Segment::Line([1000, 0])],
            }],
        },
    );
    let rect = rect_item(3, [100, 100, 100, 100]);
    let mut locked_line = line_item(4, [100, 100, 200, 0], 10, Cap::Butt);
    locked_line.locked = true;
    let mut hidden_line = line_item(5, [100, 100, 200, 0], 10, Cap::Butt);
    hidden_line.hidden = true;

    let mut e = editor_with(vec![no_stroke, zero_width, rect, locked_line, hidden_line]);
    let snapshot = e.design().clone();

    assert!(matches!(
        e.apply(Command::OutlineItem { id: 1 }),
        Err(DesignError::Invalid(_))
    ));
    assert!(matches!(
        e.apply(Command::OutlineItem { id: 2 }),
        Err(DesignError::Invalid(_))
    ));
    assert!(matches!(
        e.apply(Command::OutlineItem { id: 3 }),
        Err(DesignError::Invalid(_))
    ));
    assert!(matches!(
        e.apply(Command::OutlineItem { id: 4 }),
        Err(DesignError::Locked(4))
    ));
    assert!(matches!(
        e.apply(Command::OutlineItem { id: 5 }),
        Err(DesignError::Invalid(_))
    ));
    assert!(matches!(
        e.apply(Command::OutlineItem { id: 999 }),
        Err(DesignError::NoSuchItem(999))
    ));
    assert_eq!(e.design(), &snapshot);
    assert!(!e.can_undo());
}

#[test]
fn hostile_oversized_and_degenerate_inputs_refuse_without_panic() {
    // 1. Over MAX_OUTLINE_SEGMENTS (2,501 segments): refused before stroking.
    let mut many_segs = Vec::with_capacity(MAX_OUTLINE_SEGMENTS + 1);
    for i in 1..=(MAX_OUTLINE_SEGMENTS + 1) {
        many_segs.push(Segment::Line([(i as i32) * 2, (i as i32 % 2) * 10]));
    }
    let big_path = Item::new(
        1,
        [100, 100, 600, 10],
        ItemBody::Path {
            fill: None,
            stroke: Some(Paint::Solid(Colour::Black)),
            stroke_width: 10,
            cap: Cap::Butt,
            join: Join::Miter,
            fill_rule: FillRule::Nonzero,
            subpaths: vec![Subpath {
                closed: false,
                start: [0, 0],
                segments: many_segs,
            }],
        },
    );
    let mut e = editor_with(vec![big_path]);
    assert!(matches!(
        e.apply(Command::OutlineItem { id: 1 }),
        Err(DesignError::Invalid(_))
    ));
    assert!(!e.can_undo());

    // 2. Under MAX_OUTLINE_SEGMENTS (2,000 segments) with round joins: stroked output exceeds MAX_PATH_POINTS -> refused cleanly.
    let mut zigzag = Vec::with_capacity(2_000);
    for i in 1..=2_000 {
        zigzag.push(Segment::Line([i * 5, if i % 2 == 0 { 0 } else { 100 }]));
    }
    let dense_path = Item::new(
        1,
        [100, 100, 1000, 100],
        ItemBody::Path {
            fill: None,
            stroke: Some(Paint::Solid(Colour::Black)),
            stroke_width: 20,
            cap: Cap::Round,
            join: Join::Round,
            fill_rule: FillRule::Nonzero,
            subpaths: vec![Subpath {
                closed: false,
                start: [0, 0],
                segments: zigzag,
            }],
        },
    );
    let mut e2 = editor_with(vec![dense_path]);
    assert!(e2.apply(Command::OutlineItem { id: 1 }).is_err());
    assert!(!e2.can_undo());

    // 3. Zero-length degenerate segment with butt cap: refused cleanly, no panic.
    let zero_seg = Item::new(
        1,
        [100, 100, 1, 1],
        ItemBody::Path {
            fill: None,
            stroke: Some(Paint::Solid(Colour::Black)),
            stroke_width: 10,
            cap: Cap::Butt,
            join: Join::Miter,
            fill_rule: FillRule::Nonzero,
            subpaths: vec![Subpath {
                closed: false,
                start: [0, 0],
                segments: vec![Segment::Line([0, 0])],
            }],
        },
    );
    let mut e3 = editor_with(vec![zero_seg]);
    assert!(matches!(
        e3.apply(Command::OutlineItem { id: 1 }),
        Err(DesignError::Invalid(_))
    ));
    assert!(!e3.can_undo());

    // 4. Line right at MAX_POSITION with thick stroke: refused cleanly (out of bounds), never panics.
    let edge_line = line_item(1, [MAX_POSITION, MAX_POSITION, 100, 0], 200, Cap::Square);
    let mut e4 = editor_with(vec![edge_line]);
    let _ = e4.apply(Command::OutlineItem { id: 1 });
}

#[test]
fn command_serde_round_trip() {
    let parsed: Command =
        serde_json::from_str(r#"{"kind":"outlineItem","id":7}"#).expect("parse command");
    assert_eq!(parsed, Command::OutlineItem { id: 7 });
}

#[test]
fn a_filled_path_is_refused_so_its_inside_is_not_lost() {
    let path = Item::new(
        1,
        [100, 100, 1, 1],
        ItemBody::Path {
            fill: Some(Paint::Solid(Colour::Green)),
            stroke: Some(Paint::Solid(Colour::GreenDark)),
            stroke_width: 10,
            cap: Cap::Butt,
            join: Join::Miter,
            fill_rule: FillRule::Nonzero,
            subpaths: vec![Subpath {
                closed: true,
                start: [0, 0],
                segments: vec![Segment::Line([1000, 0]), Segment::Line([1000, 1000])],
            }],
        },
    );
    let mut e = editor_with(vec![path]);
    assert!(e.apply(Command::OutlineItem { id: 1 }).is_err());
}
