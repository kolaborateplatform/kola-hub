//! Picture crop, turn, mirror and tone: limits, older files, hostile files and undo.

use kh_design::{Command, Design, DesignError, Editor, Item, ItemBody, PictureAdjust, PictureFit};

fn picture_json(adjust: &str) -> String {
    format!(
        r#"{{"version":2,"title":"T","pages":[{{"id":1,"name":"","size":"a4","landscape":false,"background":"white","items":[
{{"id":2,"x":0,"y":0,"w":400,"h":300,"kind":"picture","pictureId":"p","alt":"","fit":"cover"{adjust}}}]}}]}}"#
    )
}

fn read(adjust: &str) -> Result<Design, DesignError> {
    Design::from_json(picture_json(adjust).as_bytes())
}

fn adjusted(adjust: PictureAdjust) -> Item {
    Item::new(
        0,
        [0, 0, 400, 300],
        ItemBody::Picture {
            picture_id: "p".to_owned(),
            alt: String::new(),
            fit: PictureFit::Cover,
            adjust,
        },
    )
}

fn adjust_of(design: &Design) -> PictureAdjust {
    match &design.pages[0].items[0].body {
        ItemBody::Picture { adjust, .. } => *adjust,
        _ => panic!("not a picture"),
    }
}

#[test]
fn an_older_picture_without_settings_opens_unchanged() {
    let design = read("").expect("opens");
    assert!(adjust_of(&design).is_default());
    let mut saved = Vec::new();
    design.to_json(&mut saved).expect("write");
    let text = String::from_utf8(saved).expect("utf8");
    assert!(
        !text.contains("adjust"),
        "nothing is written for a plain picture"
    );
}

#[test]
fn settings_survive_a_save_and_read() {
    let wanted = PictureAdjust {
        crop_left: 100,
        crop_top: 200,
        crop_right: 300,
        crop_bottom: 400,
        turn: 3,
        mirror: true,
        brightness: -100,
        contrast: 100,
        mono: true,
    };
    let mut editor = Editor::new(Design::new("T")).expect("editor");
    editor
        .apply(Command::AddItem {
            item: adjusted(wanted),
            page: None,
            parent: None,
        })
        .expect("add");
    let mut bytes = Vec::new();
    editor.design().to_json(&mut bytes).expect("write");
    let back = Design::from_json(bytes.as_slice()).expect("read");
    assert_eq!(adjust_of(&back), wanted);
}

#[test]
fn a_file_may_hold_only_some_settings() {
    let design = read(r#","adjust":{"cropLeft":250,"mono":true}"#).expect("opens");
    let got = adjust_of(&design);
    assert_eq!((got.crop_left, got.crop_right, got.turn), (250, 0, 0));
    assert!(got.mono);
}

#[test]
fn values_out_of_range_are_refused() {
    for bad in [
        r#","adjust":{"cropLeft":-1}"#,
        r#","adjust":{"cropTop":1001}"#,
        r#","adjust":{"cropLeft":500,"cropRight":451}"#,
        r#","adjust":{"cropTop":500,"cropBottom":451}"#,
        r#","adjust":{"turn":4}"#,
        r#","adjust":{"turn":-1}"#,
        r#","adjust":{"brightness":101}"#,
        r#","adjust":{"brightness":-101}"#,
        r#","adjust":{"contrast":101}"#,
        r#","adjust":{"contrast":-101}"#,
    ] {
        assert!(read(bad).is_err(), "{bad} must be refused");
    }
}

#[test]
fn the_edge_of_each_limit_is_allowed() {
    for good in [
        r#","adjust":{"cropLeft":475,"cropRight":475,"cropTop":950}"#,
        r#","adjust":{"turn":3,"brightness":100,"contrast":-100}"#,
    ] {
        assert!(read(good).is_ok(), "{good} must open");
    }
}

#[test]
fn fractions_huge_and_odd_values_are_refused_without_a_crash() {
    for bad in [
        r#","adjust":{"cropLeft":0.5}"#,
        r#","adjust":{"cropLeft":1e999}"#,
        r#","adjust":{"brightness":1e308}"#,
        r#","adjust":{"contrast":NaN}"#,
        r#","adjust":{"contrast":Infinity}"#,
        r#","adjust":{"contrast":-Infinity}"#,
        r#","adjust":{"cropLeft":99999999999999999999}"#,
        r#","adjust":{"cropLeft":"100"}"#,
        r#","adjust":{"mono":1}"#,
        r#","adjust":{"mirror":null}"#,
        r#","adjust":"big""#,
    ] {
        assert!(read(bad).is_err(), "{bad} must be refused");
    }
}

#[test]
fn a_refused_settings_change_leaves_the_design_and_undo_alone() {
    let mut editor = Editor::new(Design::new("T")).expect("editor");
    editor
        .apply(Command::AddItem {
            item: adjusted(PictureAdjust::default()),
            page: None,
            parent: None,
        })
        .expect("add");
    let id = editor.design().pages[0].items[0].id;
    let before = editor.design().clone();
    let bad = PictureAdjust {
        turn: 9,
        ..PictureAdjust::default()
    };
    let mut item = adjusted(bad);
    item.id = id;
    assert!(editor.apply(Command::SetItem { id, item }).is_err());
    assert_eq!(*editor.design(), before);
}

#[test]
fn one_change_of_settings_is_one_undo_step() {
    let mut editor = Editor::new(Design::new("T")).expect("editor");
    editor
        .apply(Command::AddItem {
            item: adjusted(PictureAdjust::default()),
            page: None,
            parent: None,
        })
        .expect("add");
    let id = editor.design().pages[0].items[0].id;
    let mut item = editor.design().pages[0].items[0].clone();
    item.w = 200;
    item.body = ItemBody::Picture {
        picture_id: "p".to_owned(),
        alt: String::new(),
        fit: PictureFit::Cover,
        adjust: PictureAdjust {
            crop_right: 500,
            mono: true,
            ..PictureAdjust::default()
        },
    };
    editor.apply(Command::SetItem { id, item }).expect("set");
    assert!(adjust_of(editor.design()).mono);
    assert!(editor.undo());
    assert!(adjust_of(editor.design()).is_default());
    assert_eq!(editor.design().pages[0].items[0].w, 400);
    assert!(editor.redo());
    assert_eq!(adjust_of(editor.design()).crop_right, 500);
}

#[test]
fn copying_a_picture_keeps_its_settings() {
    let wanted = PictureAdjust {
        turn: 2,
        brightness: 10,
        ..PictureAdjust::default()
    };
    let mut editor = Editor::new(Design::new("T")).expect("editor");
    editor
        .apply(Command::AddItem {
            item: adjusted(wanted),
            page: None,
            parent: None,
        })
        .expect("add");
    let id = editor.design().pages[0].items[0].id;
    editor.apply(Command::CopyItem { id }).expect("copy");
    let copy = &editor.design().pages[0].items[1];
    assert!(matches!(&copy.body, ItemBody::Picture { adjust, .. } if *adjust == wanted));
}
