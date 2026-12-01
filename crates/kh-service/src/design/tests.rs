use std::fs;

use kh_design::{Colour, OrderTo};
use kh_store::ProjectId;

use super::*;
use crate::projects::tests::shell_with_project;
use crate::slides::tests::png;

fn setup() -> (tempfile::TempDir, tempfile::TempDir, Shell, ProjectId) {
    let (data, folder, shell, view) = shell_with_project();
    (data, folder, shell, view.id)
}

fn open_new(shell: &Shell, project: &ProjectId, title: &str) -> (SavedFile, DesignOpened) {
    let made = design_create(shell, project, title, Template::Blank).expect("create");
    let opened = design_open(shell, project, &made.id).expect("open");
    (made, opened)
}

fn rect() -> Item {
    Item {
        id: 0,
        x: 100,
        y: 100,
        w: 500,
        h: 300,
        body: ItemBody::Rect {
            fill: Some(Colour::Green),
            stroke: None,
            stroke_width: 0,
        },
    }
}

fn add_rect() -> Command {
    Command::AddItem { item: rect() }
}

#[test]
fn new_designs_are_listed_and_never_replace_another_file() {
    let (_d, folder, shell, project) = setup();
    let first = design_create(&shell, &project, "Market day", Template::Poster).expect("first");
    let second = design_create(&shell, &project, "Market day", Template::Poster).expect("second");
    assert_eq!(first.name, "Market day.khdesign");
    assert_eq!(second.name, "Market day 2.khdesign");
    assert_eq!(
        design_create(&shell, &project, "///", Template::Blank)
            .expect("blank")
            .name,
        "Design.khdesign"
    );
    fs::write(folder.path().join("notes.txt"), "n").expect("txt");
    let rows = design_list(&shell, &project).expect("list");
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| r.name.ends_with(".khdesign")));
    for bad in ["  ".to_owned(), "x".repeat(200)] {
        let err = design_create(&shell, &project, &bad, Template::Blank).expect_err("title");
        assert_eq!(err.code, "bad-title");
    }
}

#[test]
fn changes_undo_redo_and_refused_changes_leave_the_design_alone() {
    let (_d, _f, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Poster");
    let id = opened.session_id;
    assert!(!opened.state.unsaved);
    let state = design_apply(&shell, &id, add_rect()).expect("add");
    assert_eq!(state.items.len(), 1);
    assert!(state.unsaved && state.can_undo && !state.can_redo);
    let item = state.items[0].item.id;
    let state = design_apply(
        &shell,
        &id,
        Command::OrderItem {
            id: item,
            to: OrderTo::Front,
        },
    )
    .expect("order");
    // Already in front: nothing changed, so nothing new to take back.
    assert!(state.can_undo);
    assert!(design_undo(&shell, &id).expect("undo").items.is_empty());
    assert_eq!(design_redo(&shell, &id).expect("redo").items.len(), 1);
    let err = design_apply(&shell, &id, Command::RemoveItem { id: 999 }).expect_err("none");
    assert_eq!(err.code, "no-such-item");
    let mut wide = rect();
    wide.w = 99_999;
    let err = design_apply(&shell, &id, Command::AddItem { item: wide }).expect_err("big");
    assert_eq!(err.code, "too-big");
    assert_eq!(design_state(&shell, &id).expect("state").items.len(), 1);
}

#[test]
fn unsaved_changes_survive_a_crash_and_saving_clears_them() {
    let (_d, folder, shell, project) = setup();
    let (made, opened) = open_new(&shell, &project, "Poster");
    design_apply(&shell, &opened.session_id, add_rect()).expect("add");
    let journal = folder
        .path()
        .join(kh_store::names::WORK_DIR)
        .join(JOURNAL_DIR)
        .join(format!("{}.json", made.id.as_str()));
    assert!(journal.exists());
    design_close(&shell, &opened.session_id).expect("close");
    let again = design_open(&shell, &project, &made.id).expect("reopen");
    assert!(again.recovered && again.state.unsaved);
    assert_eq!(again.state.items.len(), 1);
    let original = fs::read(folder.path().join(&made.name)).expect("original");
    let saved = design_save(&shell, &again.session_id).expect("save");
    assert_eq!(saved.name, "Poster (saved).khdesign");
    assert_eq!(
        fs::read(folder.path().join(&made.name)).expect("same"),
        original
    );
    assert!(!journal.exists());
}

#[test]
fn a_damaged_safety_copy_is_ignored_and_a_read_only_open_never_reads_it() {
    let (_d, folder, shell, project) = setup();
    let (made, opened) = open_new(&shell, &project, "Poster");
    design_apply(&shell, &opened.session_id, add_rect()).expect("add");
    design_close(&shell, &opened.session_id).expect("close");
    let read_only = design_open_read_only(&shell, &project, &made.id).expect("read only");
    assert!(!read_only.recovered && read_only.state.items.is_empty());
    design_apply(&shell, &read_only.session_id, add_rect()).expect("edit");
    design_close(&shell, &read_only.session_id).expect("close");
    let journal = folder
        .path()
        .join(kh_store::names::WORK_DIR)
        .join(JOURNAL_DIR)
        .join(format!("{}.json", made.id.as_str()));
    fs::write(journal, "{ not json").expect("break");
    let again = design_open(&shell, &project, &made.id).expect("open");
    assert!(!again.recovered);
}

#[test]
fn files_that_are_not_designs_are_refused_without_panics() {
    let (_d, folder, shell, project) = setup();
    fs::write(folder.path().join("a.khdesign"), "{ nope").expect("bad");
    fs::write(
        folder.path().join("b.khdesign"),
        r#"{"version":99,"title":"x"}"#,
    )
    .expect("new");
    fs::write(folder.path().join("c.txt"), "words").expect("txt");
    let rows = crate::projects::files_list(&shell, &project).expect("files");
    let code_of = |name: &str| {
        let row = rows.iter().find(|r| r.name == name).expect("row");
        design_open(&shell, &project, &row.id)
            .expect_err("refused")
            .code
    };
    assert_eq!(code_of("a.khdesign"), "design-unreadable");
    assert_eq!(code_of("b.khdesign"), "newer-version");
    assert_eq!(code_of("c.txt"), "not-a-design");
}

#[test]
fn open_designs_are_capped_and_one_file_opens_once() {
    let (_d, _f, shell, project) = setup();
    let mut made = Vec::new();
    for n in 0..=MAX_DESIGNS {
        made.push(design_create(&shell, &project, &format!("D{n}"), Template::Blank).expect("c"));
    }
    for file in &made[..MAX_DESIGNS] {
        design_open(&shell, &project, &file.id).expect("open");
    }
    let twice = design_open(&shell, &project, &made[0].id).expect_err("twice");
    assert_eq!(twice.code, "already-open");
    let many = design_open(&shell, &project, &made[MAX_DESIGNS].id).expect_err("many");
    assert_eq!(many.code, "too-many-open");
}

#[test]
fn pictures_are_placed_in_the_middle_and_only_used_ones_can_be_read() {
    let (_d, folder, shell, project) = setup();
    fs::write(folder.path().join("wide.png"), png(400, 100)).expect("png");
    fs::write(folder.path().join("other.png"), png(10, 10)).expect("png");
    let pictures = design_list_pictures(&shell, &project).expect("pictures");
    assert_eq!(pictures.len(), 2);
    let wide = pictures
        .iter()
        .find(|p| p.name == "wide.png")
        .expect("wide");
    let other = pictures.iter().find(|p| p.name == "other.png").expect("o");
    let (_, opened) = open_new(&shell, &project, "Poster");
    let id = opened.session_id;
    let state = design_add_picture(&shell, &id, &wide.id, "  a banner ").expect("add");
    let view = &state.items[0];
    let item = &view.item;
    assert!(!view.picture_missing);
    assert!((item.x * 2 + item.w - state.width).abs() <= 1);
    assert!((item.y * 2 + item.h - state.height).abs() <= 1);
    assert_eq!(item.w, state.width * 6 / 10);
    assert_eq!(state.pictures.len(), 1);
    let data = design_picture_data(&shell, &id, &wide.id).expect("data");
    assert_eq!(data.mime, "image/png");
    let err = design_picture_data(&shell, &id, &other.id).expect_err("unused");
    assert_eq!(err.code, "not-found");
    fs::write(folder.path().join("bad.png"), b"nothing").expect("bad");
    let rows = design_list_pictures(&shell, &project).expect("again");
    let bad = rows
        .iter()
        .find(|p| p.name == "bad.png")
        .map(|p| p.id.clone());
    if let Some(bad) = bad {
        let err = design_add_picture(&shell, &id, &bad, "").expect_err("bad");
        assert_eq!(err.code, "bad-picture");
    }
}

#[test]
fn a_picture_made_by_the_window_is_checked_and_never_overwrites() {
    let (_d, folder, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Poster");
    let id = opened.session_id;
    let good = base64(&png(4, 4));
    let first = design_save_picture(&shell, &id, &good).expect("first");
    let second = design_save_picture(&shell, &id, &good).expect("second");
    assert_eq!(first.name, "Poster.png");
    assert_eq!(second.name, "Poster 2.png");
    assert!(folder.path().join("Poster.png").exists());
    let not_png = base64(b"GIF89a....");
    let err = design_save_picture(&shell, &id, &not_png).expect_err("type");
    assert_eq!(err.code, "bad-picture");
    let err = design_save_picture(&shell, &id, "@@@@").expect_err("text");
    assert_eq!(err.code, "bad-picture");
    let huge = "A".repeat(MAX_PICTURE_BASE64_CHARS + 1);
    let err = design_save_picture(&shell, &id, &huge).expect_err("huge");
    assert_eq!(err.code, "too-big");
}

#[test]
fn a_table_is_cut_to_the_limits_and_says_so() {
    let (_d, folder, shell, project) = setup();
    let mut csv = String::from("Name,Course\n");
    for n in 0..(MAX_TABLE_ROWS + 5) {
        csv.push_str(&format!("Person {n},{}\n", "x".repeat(400)));
    }
    fs::write(folder.path().join("people.csv"), csv).expect("csv");
    fs::write(folder.path().join("empty.png"), png(1, 1)).expect("png");
    let rows = crate::projects::files_list(&shell, &project).expect("files");
    let find = |name: &str| {
        rows.iter()
            .find(|r| r.name == name)
            .expect("row")
            .id
            .clone()
    };
    let table = design_table(&shell, &project, &find("people.csv"), None).expect("table");
    assert_eq!(table.columns, ["Name", "Course"]);
    assert_eq!(table.rows.len(), MAX_TABLE_ROWS);
    assert!(table.truncated && table.sheets.is_empty());
    assert_eq!(table.rows[0][1].chars().count(), MAX_TABLE_CELL_CHARS);
    let err = design_table(&shell, &project, &find("empty.png"), None).expect_err("kind");
    assert_eq!(err.code, "bad-table");
}

#[test]
fn nothing_that_crosses_to_the_interface_holds_a_path() {
    let (_d, folder, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Poster");
    let text = serde_json::to_string(&opened).expect("json");
    let root = folder.path().to_string_lossy().into_owned();
    assert!(!text.contains(&root));
}
