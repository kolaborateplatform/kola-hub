//! Connectors (attached lines) and arrow heads: geometry, undo/redo, copy, groups, rotated targets and hostile files.

use kh_design::{
    AlignEdge, AlignTo, Cap, Colour, Command, Design, DesignError, Editor, Item, ItemBody, Join,
    PageSize, line_endpoints,
};

fn editor() -> Editor {
    Editor::new(Design::new("Connectors")).expect("editor")
}

fn rect(x: i32, y: i32, w: i32, h: i32) -> Item {
    Item::new(
        0,
        [x, y, w, h],
        ItemBody::Rect {
            fill: Some(Colour::GreenLight.into()),
            stroke: Some(Colour::GreenDark.into()),
            stroke_width: 8,
            join: Join::Miter,
        },
    )
}

fn plain_line(x: i32, y: i32, w: i32, h: i32) -> Item {
    Item::new(
        0,
        [x, y, w, h],
        ItemBody::Line {
            color: Colour::GreenDark,
            stroke_width: 16,
            flip: false,
            reverse: false,
            cap: Cap::Round,
            from: None,
            to: None,
            start_arrow: false,
            end_arrow: false,
        },
    )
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

fn find_item(design: &Design, id: u32) -> Option<&Item> {
    fn search(items: &[Item], id: u32) -> Option<&Item> {
        for item in items {
            if item.id == id {
                return Some(item);
            }
            if let Some(found) = search(item.children(), id) {
                return Some(found);
            }
        }
        None
    }
    design.pages.iter().find_map(|p| search(&p.items, id))
}

#[test]
fn old_line_without_connector_fields_opens_and_saves_unchanged() {
    let raw = r#"{"version":2,"title":"Old","pages":[{"id":1,"name":"","size":"a4","landscape":false,"background":"white","items":[{"id":1,"x":100,"y":200,"w":300,"h":40,"kind":"line","color":"black","strokeWidth":10,"flip":false}]}]}"#;
    let design = Design::from_json(raw.as_bytes()).expect("opens");
    let mut out = Vec::new();
    design.to_json(&mut out).expect("save");
    let saved = String::from_utf8(out).expect("utf8");
    for field in [
        "\"from\"",
        "\"to\"",
        "\"startArrow\"",
        "\"endArrow\"",
        "\"reverse\"",
    ] {
        assert!(
            !saved.contains(field),
            "unset field {field} must be omitted: {saved}"
        );
    }
    let line = &design.pages[0].items[0];
    assert_eq!(line_endpoints(line), Some(((100, 200), (400, 240))));
}

#[test]
fn connect_joins_facing_side_midpoints_and_follows_move_resize_align_undo_redo() {
    let mut e = editor();
    // Box A: [100..300, 100..200], right mid = (300, 150)
    let a = add(&mut e, rect(100, 100, 200, 100));
    // Box B: [600..800, 100..200], left mid = (600, 150)
    let b = add(&mut e, rect(600, 100, 200, 100));

    assert!(
        e.apply(Command::ConnectItems {
            from: a,
            to: b,
            start_arrow: false,
            end_arrow: true,
        })
        .expect("connect")
    );
    let line_id = e.created()[0];
    let line = find_item(e.design(), line_id).expect("line");
    assert_eq!(line_endpoints(line), Some(((300, 150), (600, 150))));
    assert_eq!((line.x, line.y, line.w, line.h), (300, 150, 300, 0));

    // Move B down below A: B = [100..300, 500..600] -> A bottom mid (200, 200), B top mid (200, 500).
    e.apply(Command::MoveItems {
        ids: vec![b],
        dx: -500,
        dy: 400,
    })
    .expect("move B");
    let line = find_item(e.design(), line_id).expect("line");
    assert_eq!(line_endpoints(line), Some(((200, 200), (200, 500))));
    assert_eq!((line.x, line.y, line.w, line.h), (200, 200, 0, 300));

    // Resize A via SetItem: A becomes [100..500, 100..300], bottom mid = (300, 300).
    let mut resized_a = find_item(e.design(), a).expect("a").clone();
    resized_a.w = 400;
    resized_a.h = 200;
    e.apply(Command::SetItem {
        id: a,
        item: resized_a,
    })
    .expect("resize A");
    let line = find_item(e.design(), line_id).expect("line");
    assert_eq!(line_endpoints(line), Some(((300, 300), (200, 500))));

    // Align A and B to left edge -> both at x=100; B center x=200, A center x=300.
    e.apply(Command::AlignItems {
        ids: vec![a, b],
        edge: AlignEdge::Right,
        to: AlignTo::Selection,
    })
    .expect("align");
    // B moved right to x=300..500 (top mid 400, 500), A bottom mid (300, 300).
    let line = find_item(e.design(), line_id).expect("line");
    assert_eq!(line_endpoints(line), Some(((300, 300), (400, 500))));

    // Undo align -> back to ((300, 300), (200, 500)).
    assert!(e.undo());
    let line = find_item(e.design(), line_id).expect("line");
    assert_eq!(line_endpoints(line), Some(((300, 300), (200, 500))));

    // Undo resize -> back to ((200, 200), (200, 500)).
    assert!(e.undo());
    let line = find_item(e.design(), line_id).expect("line");
    assert_eq!(line_endpoints(line), Some(((200, 200), (200, 500))));

    // Undo move -> back to ((300, 150), (600, 150)).
    assert!(e.undo());
    let line = find_item(e.design(), line_id).expect("line");
    assert_eq!(line_endpoints(line), Some(((300, 150), (600, 150))));

    // Undo connect -> line is gone in one undo step.
    assert!(e.undo());
    assert!(find_item(e.design(), line_id).is_none());

    // Redo connect -> line is back with exact geometry.
    assert!(e.redo());
    let line = find_item(e.design(), line_id).expect("line");
    assert_eq!(line_endpoints(line), Some(((300, 150), (600, 150))));
}

#[test]
fn moving_from_past_to_preserves_which_end_is_which() {
    let mut e = editor();
    let a = add(&mut e, rect(100, 100, 200, 100));
    let b = add(&mut e, rect(600, 100, 200, 100));
    e.apply(Command::ConnectItems {
        from: a,
        to: b,
        start_arrow: false,
        end_arrow: true,
    })
    .expect("connect");
    let line_id = e.created()[0];

    // Move A to the right and below B: A = [1000..1200, 400..500], left mid (1000, 450); B right mid (800, 150).
    e.apply(Command::MoveItems {
        ids: vec![a],
        dx: 900,
        dy: 300,
    })
    .expect("move A");
    let line = find_item(e.design(), line_id).expect("line");
    assert_eq!(line_endpoints(line), Some(((1000, 450), (800, 150))));
    let ItemBody::Line {
        reverse,
        end_arrow,
        start_arrow,
        ..
    } = line.body
    else {
        panic!("not a line");
    };
    assert!(reverse, "start is now to the right of end");
    assert!(!start_arrow && end_arrow);

    // Move A directly above B: A = [600..800, 0..100] -> start (700, 100), end (700, 100) -> Wait, put A below B:
    // Move A to [600..800, 400..500]: A top mid = (700, 400), B bottom mid = (700, 200) (straight UP!).
    e.apply(Command::MoveItems {
        ids: vec![a],
        dx: -400,
        dy: 0,
    })
    .expect("move A below B");
    let line = find_item(e.design(), line_id).expect("line");
    assert_eq!(line_endpoints(line), Some(((700, 400), (700, 200))));
}

#[test]
fn single_end_attachment_and_detach() {
    let mut e = editor();
    let a = add(&mut e, rect(100, 100, 200, 100));
    let l = add(&mut e, plain_line(500, 500, 200, 0));

    // Attach start (`from`) to A while end stays at (700, 500).
    let mut attached = find_item(e.design(), l).expect("l").clone();
    if let ItemBody::Line { from, .. } = &mut attached.body {
        *from = Some(a);
    }
    e.apply(Command::SetItem {
        id: l,
        item: attached,
    })
    .expect("attach");
    let line = find_item(e.design(), l).expect("l");
    // A right mid (300, 150) is closer to (700, 500) than bottom mid (200, 200)?
    // Check: (300-700)^2+(150-500)^2 = 160000+122500 = 282500; (200-700)^2+(200-500)^2 = 250000+90000 = 340000 -> right mid!
    assert_eq!(line_endpoints(line), Some(((300, 150), (700, 500))));

    // Move A right by 50 -> start moves to (350, 150), free end stays at (700, 500).
    e.apply(Command::MoveItems {
        ids: vec![a],
        dx: 50,
        dy: 0,
    })
    .expect("move A");
    let line = find_item(e.design(), l).expect("l");
    assert_eq!(line_endpoints(line), Some(((350, 150), (700, 500))));

    // Detach start -> stays at ((350, 150), (700, 500)) and no longer follows A.
    let mut detached = line.clone();
    if let ItemBody::Line { from, .. } = &mut detached.body {
        *from = None;
    }
    e.apply(Command::SetItem {
        id: l,
        item: detached,
    })
    .expect("detach");
    e.apply(Command::MoveItems {
        ids: vec![a],
        dx: 100,
        dy: 100,
    })
    .expect("move A again");
    let line = find_item(e.design(), l).expect("l");
    assert_eq!(line_endpoints(line), Some(((350, 150), (700, 500))));
}

#[test]
fn deleting_attached_target_leaves_line_where_it_was_detached() {
    let mut e = editor();
    let a = add(&mut e, rect(100, 100, 200, 100));
    let b = add(&mut e, rect(600, 100, 200, 100));
    e.apply(Command::ConnectItems {
        from: a,
        to: b,
        start_arrow: true,
        end_arrow: true,
    })
    .expect("connect");
    let l = e.created()[0];
    let before = find_item(e.design(), l).expect("l").clone();

    e.apply(Command::RemoveItem { id: a }).expect("delete A");
    let after = find_item(e.design(), l).expect("l still exists");
    assert_eq!(line_endpoints(after), line_endpoints(&before));
    let ItemBody::Line { from, to, .. } = after.body else {
        panic!("not a line");
    };
    assert_eq!(from, None);
    assert_eq!(to, Some(b));

    // Undo restores A and re-attaches `from`.
    assert!(e.undo());
    let restored = find_item(e.design(), l).expect("l");
    let ItemBody::Line { from, to, .. } = restored.body else {
        panic!("not a line");
    };
    assert_eq!(from, Some(a));
    assert_eq!(to, Some(b));
}

#[test]
fn copying_and_duplicating_remaps_attachments_to_copies() {
    let mut e = editor();
    let a = add(&mut e, rect(100, 100, 200, 100));
    let b = add(&mut e, rect(600, 100, 200, 100));
    e.apply(Command::ConnectItems {
        from: a,
        to: b,
        start_arrow: false,
        end_arrow: true,
    })
    .expect("connect");
    let l = e.created()[0];

    // Copy A, B and L together in one step.
    e.apply(Command::CopyItems { ids: vec![a, b, l] })
        .expect("copy items");
    let created = e.created().to_vec();
    assert_eq!(created.len(), 3);
    let (a2, b2, l2) = (created[0], created[1], created[2]);
    let line2 = find_item(e.design(), l2).expect("line2");
    let ItemBody::Line { from, to, .. } = line2.body else {
        panic!("not a line");
    };
    assert_eq!((from, to), (Some(a2), Some(b2)));
    assert_eq!(line_endpoints(line2), Some(((350, 200), (650, 200))));

    // Copying ONLY the line detaches the copy so it doesn't snap back onto the originals.
    e.apply(Command::CopyItem { id: l })
        .expect("copy lone line");
    let lone_id = e.created()[0];
    let lone = find_item(e.design(), lone_id).expect("lone");
    let ItemBody::Line { from, to, .. } = lone.body else {
        panic!("not a line");
    };
    assert_eq!((from, to), (None, None));
    assert_eq!(line_endpoints(lone), Some(((350, 200), (650, 200))));

    // Duplicate the whole page: copied lines on page 2 point to copied targets on page 2.
    let p1 = e.design().pages[0].id;
    e.apply(Command::DuplicatePage { page: p1 })
        .expect("dup page");
    let page2 = &e.design().pages[1];
    let p2_ids: Vec<u32> = page2.items.iter().map(|i| i.id).collect();
    let p2_line = page2
        .items
        .iter()
        .find(|i| {
            matches!(
                i.body,
                ItemBody::Line {
                    from: Some(_),
                    to: Some(_),
                    ..
                }
            )
        })
        .expect("connected line on page 2");
    let ItemBody::Line {
        from: Some(f2),
        to: Some(t2),
        ..
    } = p2_line.body
    else {
        panic!("expected attached");
    };
    assert!(p2_ids.contains(&f2) && p2_ids.contains(&t2));
    assert_ne!(f2, a);
    assert_ne!(t2, b);
}

#[test]
fn works_inside_groups_and_with_rotated_targets() {
    let mut e = editor();
    // Square A: [100..300, 100..300], centre (200, 200), side length 200.
    let a = add(&mut e, rect(100, 100, 200, 200));
    // Square B: [600..800, 100..300], centre (700, 200).
    let b = add(&mut e, rect(600, 100, 200, 200));
    e.apply(Command::ConnectItems {
        from: a,
        to: b,
        start_arrow: false,
        end_arrow: true,
    })
    .expect("connect");
    let l = e.created()[0];

    // Rotate A by 45 degrees (450 tenths): its 4 side midpoints sit at 200 +/- 70.71.
    e.apply(Command::RotateItems {
        ids: vec![a],
        by: 450,
    })
    .expect("rotate A 45 deg");
    let line = find_item(e.design(), l).expect("line");
    let (start, end) = line_endpoints(line).expect("endpoints");
    assert_eq!(start.0, 271);
    assert!(start.1 == 129 || start.1 == 271);
    assert_eq!(end, (600, 200));

    // Rotate A another 45 degrees (total 90 deg): right-facing side midpoint is back at (300, 200).
    e.apply(Command::RotateItems {
        ids: vec![a],
        by: 450,
    })
    .expect("rotate A 90 deg");
    let line = find_item(e.design(), l).expect("line");
    assert_eq!(line_endpoints(line), Some(((300, 200), (600, 200))));

    // Group A, B and L together, copy the group, and verify copied line inside copied group points to copied A and B.
    e.apply(Command::GroupItems { ids: vec![a, b, l] })
        .expect("group");
    let g = e.created()[0];
    e.apply(Command::MoveItems {
        ids: vec![g],
        dx: 100,
        dy: 50,
    })
    .expect("move group");
    let line = find_item(e.design(), l).expect("line in group");
    assert_eq!(line_endpoints(line), Some(((400, 250), (700, 250))));

    e.apply(Command::CopyItem { id: g }).expect("copy group");
    let g2 = e.created()[0];
    let group2 = find_item(e.design(), g2).expect("group2");
    let child_ids: Vec<u32> = group2.children().iter().map(|c| c.id).collect();
    let line2 = group2
        .children()
        .iter()
        .find(|c| matches!(c.body, ItemBody::Line { .. }))
        .expect("line in group2");
    let ItemBody::Line {
        from: Some(f2),
        to: Some(t2),
        ..
    } = line2.body
    else {
        panic!("expected attached line in copied group");
    };
    assert!(child_ids.contains(&f2) && child_ids.contains(&t2));
    assert_ne!(f2, a);
    assert_ne!(t2, b);
}

#[test]
fn overlapping_targets_do_not_error() {
    let mut e = editor();
    let a = add(&mut e, rect(100, 100, 200, 100));
    let b = add(&mut e, rect(100, 100, 200, 100));
    e.apply(Command::ConnectItems {
        from: a,
        to: b,
        start_arrow: false,
        end_arrow: false,
    })
    .expect("connect overlapping");
    let l = e.created()[0];
    let line = find_item(e.design(), l).expect("line");
    assert!(line.w > 0 || line.h > 0);
}

#[test]
fn bad_connect_and_set_item_commands_are_refused() {
    let mut e = editor();
    let a = add(&mut e, rect(100, 100, 200, 100));
    let l = add(&mut e, plain_line(100, 300, 200, 0));
    e.apply(Command::AddPage {
        after: None,
        size: PageSize::A4,
        landscape: false,
        background: Colour::White,
    })
    .expect("add page 2");
    let p2 = e.created()[0];
    e.apply(Command::AddItem {
        item: rect(100, 100, 200, 100),
        page: Some(p2),
        parent: None,
    })
    .expect("add on page 2");
    let on_p2 = e.created()[0];

    // Missing id
    assert!(matches!(
        e.apply(Command::ConnectItems {
            from: a,
            to: 999,
            start_arrow: false,
            end_arrow: false,
        }),
        Err(DesignError::NoSuchItem(999))
    ));
    // Self connect
    assert!(
        e.apply(Command::ConnectItems {
            from: a,
            to: a,
            start_arrow: false,
            end_arrow: false,
        })
        .is_err()
    );
    // Line to shape
    assert!(
        e.apply(Command::ConnectItems {
            from: a,
            to: l,
            start_arrow: false,
            end_arrow: false,
        })
        .is_err()
    );
    // Different pages
    assert!(
        e.apply(Command::ConnectItems {
            from: a,
            to: on_p2,
            start_arrow: false,
            end_arrow: false,
        })
        .is_err()
    );

    // SetItem attaching line to itself
    let mut bad = find_item(e.design(), l).expect("l").clone();
    if let ItemBody::Line { from, .. } = &mut bad.body {
        *from = Some(l);
    }
    assert!(e.apply(Command::SetItem { id: l, item: bad }).is_err());
}

#[test]
fn hostile_files_are_handled_without_panic() {
    let cases = [
        // Missing target id
        r#"{"version":2,"title":"H","pages":[{"id":1,"name":"","size":"a4","landscape":false,"background":"white","items":[{"id":1,"x":10,"y":20,"w":100,"h":0,"kind":"line","color":"black","strokeWidth":10,"flip":false,"from":999,"to":888}]}]}"#,
        // Self attachment
        r#"{"version":2,"title":"H","pages":[{"id":1,"name":"","size":"a4","landscape":false,"background":"white","items":[{"id":1,"x":10,"y":20,"w":100,"h":0,"kind":"line","color":"black","strokeWidth":10,"flip":false,"from":1,"to":1}]}]}"#,
        // Line attached to another line
        r#"{"version":2,"title":"H","pages":[{"id":1,"name":"","size":"a4","landscape":false,"background":"white","items":[{"id":1,"x":10,"y":20,"w":100,"h":0,"kind":"line","color":"black","strokeWidth":10,"flip":false},{"id":2,"x":10,"y":40,"w":100,"h":0,"kind":"line","color":"black","strokeWidth":10,"flip":false,"from":1}]}]}"#,
        // Target id on another page
        r#"{"version":2,"title":"H","pages":[{"id":1,"name":"","size":"a4","landscape":false,"background":"white","items":[{"id":1,"x":10,"y":20,"w":100,"h":0,"kind":"line","color":"black","strokeWidth":10,"flip":false,"from":2}]},{"id":2,"name":"","size":"a4","landscape":false,"background":"white","items":[{"id":2,"x":100,"y":100,"w":200,"h":100,"kind":"rect","fill":"green","stroke":null,"strokeWidth":0}]}]}"#,
        // Both ends on the same target
        r#"{"version":2,"title":"H","pages":[{"id":1,"name":"","size":"a4","landscape":false,"background":"white","items":[{"id":1,"x":100,"y":100,"w":200,"h":100,"kind":"rect","fill":"green","stroke":null,"strokeWidth":0},{"id":2,"x":10,"y":20,"w":100,"h":0,"kind":"line","color":"black","strokeWidth":10,"flip":false,"from":1,"to":1}]}]}"#,
    ];
    for raw in cases {
        let design = Design::from_json(raw.as_bytes()).expect("hostile file opens safely");
        design.check().expect("checked");
        // Verify no dangling/invalid attachments remain.
        for page in &design.pages {
            for item in &page.items {
                if let ItemBody::Line { from, to, .. } = item.body {
                    if let Some(f) = from {
                        assert_ne!(f, item.id);
                    }
                    if let Some(t) = to {
                        assert_ne!(t, item.id);
                    }
                    if from.is_some() {
                        assert_ne!(from, to);
                    }
                }
            }
        }
    }
}

#[test]
fn a_line_with_an_impossible_position_is_refused_without_a_panic() {
    let json = r##"{"version":2,"title":"t","pages":[{"id":1,"name":"","size":"a4","landscape":false,"background":"white","items":[{"id":2,"x":2147483647,"y":2147483647,"w":10,"h":10,"rotation":0,"kind":"line","color":"#000000","strokeWidth":5,"flip":false,"from":9}]}]}"##;
    assert!(kh_design::Design::from_json(json.as_bytes()).is_err());
}
