use std::fs;

use kh_design::{Colour, Join, OrderTo, Paint};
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
    Item::new(
        0,
        [100, 100, 500, 300],
        ItemBody::Rect {
            fill: Some(Paint::Solid(Colour::Green)),
            stroke: None,
            stroke_width: 0,
            join: Join::Miter,
        },
    )
}

fn add_to(item: Item) -> Command {
    Command::AddItem {
        item,
        page: None,
        parent: None,
    }
}

fn add_rect() -> Command {
    add_to(rect())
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
    let err = design_apply(&shell, &id, add_to(wide)).expect_err("big");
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
fn an_svg_made_by_the_window_is_checked_and_never_overwrites() {
    let (_d, folder, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Poster");
    let id = opened.session_id;
    let good = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
    let first = design_save_svg(&shell, &id, good).expect("first");
    let second = design_save_svg(&shell, &id, good).expect("second");
    assert_eq!(first.name, "Poster.svg");
    assert_eq!(second.name, "Poster 2.svg");
    assert_eq!(
        fs::read_to_string(folder.path().join("Poster.svg")).expect("read"),
        good
    );
    let err = design_save_svg(&shell, &id, "<html></html>").expect_err("not svg");
    assert_eq!(err.code, "bad-picture");
    let huge = "A".repeat(MAX_SVG_BYTES + 1);
    let err = design_save_svg(&shell, &id, &huge).expect_err("huge");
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

/// A small valid SVG page for PDF session tests.
fn svg_page(label: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2100 2970" width="2100" height="2970">
        <rect x="0" y="0" width="2100" height="2970" fill="#ffffff"/>
        <text x="100" y="200" fill="#111111" font-family="Poppins" font-size="80">{label}</text>
        </svg>"##
    )
}

fn working_files(folder: &std::path::Path) -> usize {
    let dir = folder.join(kh_store::names::WORK_DIR).join("design-tmp");
    fs::read_dir(dir).map_or(0, |entries| entries.count())
}

fn pdf_files(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("read")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".pdf"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_pdf_is_saved_beside_the_design_and_never_over_another_file() {
    let (_d, folder, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Certificate");
    let id = opened.session_id;
    fs::write(folder.path().join("Certificate.pdf"), "mine").expect("existing");
    design_pdf_begin(&shell, &id, 2).expect("begin");
    assert_eq!(
        design_pdf_page(&shell, &id, &svg_page("Page 1"), 2100, 2970).expect("one"),
        1
    );
    assert_eq!(
        design_pdf_page(&shell, &id, &svg_page("Page 2"), 2970, 2100).expect("two"),
        2
    );
    let saved = design_pdf_finish(&shell, &id).expect("finish");
    assert_eq!(saved.name, "Certificate 2.pdf");
    assert_eq!(
        fs::read(folder.path().join("Certificate.pdf")).expect("kept"),
        b"mine"
    );
    let bytes = fs::read(folder.path().join("Certificate 2.pdf")).expect("pdf");
    assert!(bytes.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/FontFile2"));
    assert!(text.contains("/ToUnicode"));
    assert_eq!(working_files(folder.path()), 0);
    let err = design_pdf_finish(&shell, &id).expect_err("again");
    assert_eq!(err.code, "no-pdf");
}

#[test]
fn page_count_rules_are_kept_and_a_refusal_leaves_nothing() {
    let (_d, folder, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Certificate");
    let id = opened.session_id;
    for pages in [0, 501] {
        let err = design_pdf_begin(&shell, &id, pages).expect_err("count");
        assert_eq!(err.code, "too-big");
    }
    let err = design_pdf_page(&shell, &id, &svg_page("Hi"), 2100, 2970).expect_err("no pdf");
    assert_eq!(err.code, "no-pdf");

    design_pdf_begin(&shell, &id, 2).expect("begin");
    design_pdf_page(&shell, &id, &svg_page("One"), 2100, 2970).expect("one");
    let err = design_pdf_finish(&shell, &id).expect_err("short");
    assert_eq!(err.code, "pdf-incomplete");

    design_pdf_begin(&shell, &id, 1).expect("begin");
    design_pdf_page(&shell, &id, &svg_page("One"), 2100, 2970).expect("one");
    let err = design_pdf_page(&shell, &id, &svg_page("Two"), 2100, 2970).expect_err("extra");
    assert_eq!(err.code, "too-big");
    assert!(pdf_files(folder.path()).is_empty());
}

#[test]
fn a_bad_page_drops_the_whole_pdf() {
    let (_d, folder, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Certificate");
    let id = opened.session_id;
    let cases = [
        ("not xml".to_owned(), "bad-drawing"),
        (svg_page("Hello 🎉"), "unsupported-text"),
    ];
    for (page, code) in cases {
        design_pdf_begin(&shell, &id, 1).expect("begin");
        let err = design_pdf_page(&shell, &id, &page, 2100, 2970).expect_err("page");
        assert_eq!(err.code, code);
        let err = design_pdf_finish(&shell, &id).expect_err("gone");
        assert_eq!(err.code, "no-pdf");
    }
    assert!(pdf_files(folder.path()).is_empty());
}

#[test]
fn cancelling_closing_and_starting_again_leave_no_working_file() {
    let (_d, folder, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Certificate");
    let id = opened.session_id;
    design_pdf_cancel(&shell, &id).expect("nothing to cancel");
    design_pdf_begin(&shell, &id, 1).expect("begin");
    design_pdf_begin(&shell, &id, 1).expect("begin again");
    design_pdf_cancel(&shell, &id).expect("cancel");
    design_pdf_begin(&shell, &id, 1).expect("begin");
    design_pdf_page(&shell, &id, &svg_page("One"), 2100, 2970).expect("page");
    design_close(&shell, &id).expect("close");
    design_pdf_cancel(&shell, &id).expect("closed design");
    assert!(pdf_files(folder.path()).is_empty());
}

#[test]
fn leftovers_of_an_earlier_run_are_removed_when_a_design_is_opened() {
    let (_d, folder, shell, project) = setup();
    let dir = folder
        .path()
        .join(kh_store::names::WORK_DIR)
        .join("design-tmp");
    fs::create_dir_all(&dir).expect("dir");
    fs::write(dir.join("pdf-1-0.tmp"), "old").expect("old");
    let (_, _opened) = open_new(&shell, &project, "Certificate");
    assert_eq!(working_files(folder.path()), 0);
}

const V1_FILE: &str = r#"{"version":1,"title":"Old","size":"a5","landscape":true,"background":"greenLight","items":[{"id":4,"x":100,"y":100,"w":500,"h":300,"kind":"rect","fill":"yellow","stroke":null,"strokeWidth":0}]}"#;

#[test]
fn a_version_1_file_opens_as_one_page_and_the_file_is_not_touched() {
    let (_d, folder, shell, project) = setup();
    let path = folder.path().join("Old.khdesign");
    fs::write(&path, V1_FILE).expect("v1");
    let row = design_list(&shell, &project).expect("list").remove(0);
    let opened = design_open(&shell, &project, &row.id).expect("open");
    let state = &opened.state;
    assert_eq!((state.pages.len(), state.page), (1, 1));
    assert_eq!(state.size, kh_design::PageSize::A5);
    assert_eq!(state.items.len(), 1);
    assert!(!state.unsaved);
    let id = opened.session_id;
    design_apply(&shell, &id, add_rect()).expect("edit");
    let saved = design_save(&shell, &id).expect("save");
    assert_eq!(fs::read_to_string(&path).expect("same"), V1_FILE);
    let copy = fs::read_to_string(folder.path().join(&saved.name)).expect("copy");
    assert!(copy.contains("\"version\":2") && copy.contains("\"pages\""));
}

#[test]
fn pages_are_shown_one_at_a_time_and_selecting_one_is_not_an_edit() {
    let (_d, _f, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Poster");
    let id = opened.session_id;
    design_apply(&shell, &id, add_rect()).expect("add");
    let state = design_apply(
        &shell,
        &id,
        Command::AddPage {
            after: None,
            size: kh_design::PageSize::A5,
            landscape: false,
            background: Colour::White,
        },
    )
    .expect("page");
    assert_eq!((state.pages.len(), state.page), (2, 2));
    assert_eq!(state.created, [2]);
    assert!(state.items.is_empty());
    let state = design_apply(&shell, &id, add_rect()).expect("on page 2");
    assert_eq!(state.items.len(), 1);
    assert_eq!(state.created.len(), 1);
    let state = design_select_page(&shell, &id, 1).expect("select");
    assert_eq!((state.page, state.items.len()), (1, 1));
    let steps = state.can_undo;
    assert!(steps);
    assert_eq!(
        design_select_page(&shell, &id, 9).expect_err("none").code,
        "no-such-page"
    );
    // Taking back the page change brings the view back to a page that exists.
    design_select_page(&shell, &id, 2).expect("select");
    design_undo(&shell, &id).expect("undo item");
    let state = design_undo(&shell, &id).expect("undo page");
    assert_eq!((state.pages.len(), state.page), (1, 1));
}

#[test]
fn locked_items_and_bad_commands_have_their_own_codes() {
    let (_d, _f, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Poster");
    let id = opened.session_id;
    design_apply(&shell, &id, add_rect()).expect("add");
    design_apply(
        &shell,
        &id,
        Command::SetItemProps {
            ids: vec![1],
            props: kh_design::ItemProps {
                locked: Some(true),
                ..Default::default()
            },
        },
    )
    .expect("lock");
    let err = design_apply(
        &shell,
        &id,
        Command::MoveItems {
            ids: vec![1],
            dx: 5,
            dy: 5,
        },
    )
    .expect_err("locked");
    assert_eq!(err.code, "locked");
    let err = design_apply(&shell, &id, Command::GroupItems { ids: vec![1] });
    assert!(err.is_err());
}

const LOGO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50">
  <rect width="40" height="50" fill="#1a7f4b"/>
  <text x="50" y="25">Market</text>
  <circle cx="75" cy="25" r="20" fill="#ffcc00"/></svg>"##;

#[test]
fn a_drawing_becomes_one_group_in_one_undo_step_and_the_file_is_not_changed() {
    let (_d, folder, shell, project) = setup();
    let path = folder.path().join("logo.svg");
    fs::write(&path, LOGO_SVG).expect("svg");
    fs::write(folder.path().join("notes.txt"), "n").expect("txt");
    let rows = design_list_drawings(&shell, &project).expect("list");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "logo.svg");
    let (_, opened) = open_new(&shell, &project, "Poster");
    let id = opened.session_id;
    let added = design_add_svg(&shell, &id, &rows[0].id).expect("add");
    assert_eq!(added.skipped.words, 1);
    assert_eq!(added.skipped.pictures, 0);
    assert_eq!(added.state.items.len(), 1);
    assert_eq!(added.state.created.len(), 1, "the new group");
    let group = &added.state.items[0].item;
    assert!(matches!(group.body, ItemBody::Group { .. }));
    assert!(group.w <= added.state.width && group.h <= added.state.height);
    assert!(added.state.unsaved);
    let undone = design_undo(&shell, &id).expect("undo");
    assert!(undone.items.is_empty(), "one step takes it all back");
    assert_eq!(fs::read_to_string(&path).expect("read"), LOGO_SVG);
}

#[test]
fn a_hostile_drawing_is_refused_in_plain_words_and_changes_nothing() {
    let (_d, folder, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Poster");
    let id = opened.session_id;
    let cases = [
        (
            "entities.svg",
            r#"<!DOCTYPE svg [<!ENTITY a "x">]><svg xmlns="http://www.w3.org/2000/svg" width="5" height="5"><rect width="1" height="1"/></svg>"#,
            "bad-drawing",
        ),
        ("notxml.svg", "this is not a drawing", "bad-drawing"),
        (
            "empty.svg",
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="5" height="5"/>"#,
            "bad-drawing",
        ),
    ];
    for (name, text, _) in cases {
        fs::write(folder.path().join(name), text).expect("svg");
    }
    let big = vec![b' '; MAX_SVG_FILE_BYTES + 10];
    fs::write(folder.path().join("big.svg"), big).expect("big");
    let rows = design_list_drawings(&shell, &project).expect("list");
    assert_eq!(rows.len(), 4);
    for row in &rows {
        let err = design_add_svg(&shell, &id, &row.id).expect_err(&row.name);
        assert_eq!(err.code, "bad-drawing", "{}", row.name);
        assert!(!err.message.contains(&row.name));
    }
    let state = design_state(&shell, &id).expect("state");
    assert!(state.items.is_empty());
    assert!(!state.can_undo, "refusals leave no step behind");
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len());
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[4..]);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

/// Builds a small valid uncompressed RGBA PNG in memory so no binary fixtures are committed.
fn encoded_rgba_png(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((height * (1 + width * 4)) as usize);
    for y in 0..height {
        raw.push(0);
        for x in 0..width {
            raw.extend_from_slice(&pixel(x, y));
        }
    }
    assert!(raw.len() <= u16::MAX as usize);
    let len = raw.len() as u16;
    let mut zlib = Vec::with_capacity(raw.len() + 11);
    zlib.extend_from_slice(&[0x78, 0x01, 0x01]);
    zlib.extend_from_slice(&len.to_le_bytes());
    zlib.extend_from_slice(&(!len).to_le_bytes());
    zlib.extend_from_slice(&raw);
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

    let mut out = PNG_SIGNATURE.to_vec();
    out.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
    out.extend_from_slice(&png_chunk(b"IDAT", &zlib));
    out.extend_from_slice(&png_chunk(b"IEND", &[]));
    out
}

#[test]
fn tracing_a_picture_adds_one_group_in_one_undo_step_and_leaves_the_file_unchanged() {
    let (_d, folder, shell, project) = setup();
    let bytes = encoded_rgba_png(64, 64, |x, y| {
        if (16..48).contains(&x) && (16..48).contains(&y) {
            [26, 127, 75, 255]
        } else {
            [255, 255, 255, 255]
        }
    });
    let path = folder.path().join("badge.png");
    fs::write(&path, &bytes).expect("png");
    let rows = design_list_pictures(&shell, &project).expect("list");
    assert_eq!(rows.len(), 1);
    let (_, opened) = open_new(&shell, &project, "Poster");
    let id = opened.session_id;

    let added = design_trace_picture(&shell, &id, &rows[0].id, TraceMode::Logo).expect("logo");
    assert_eq!(added.state.items.len(), 1);
    assert_eq!(added.state.created.len(), 1);
    let group = &added.state.items[0].item;
    assert!(matches!(group.body, ItemBody::Group { .. }));
    assert!(group.w <= added.state.width && group.h <= added.state.height);
    assert!(added.state.unsaved);

    let undone = design_undo(&shell, &id).expect("undo");
    assert!(
        undone.items.is_empty(),
        "one undo step removes traced shapes"
    );

    let line =
        design_trace_picture(&shell, &id, &rows[0].id, TraceMode::LineArt).expect("line art");
    assert_eq!(line.state.items.len(), 1);
    assert_eq!(fs::read(&path).expect("read"), bytes);
}

#[test]
fn hostile_and_untraceable_pictures_return_plain_errors_and_change_nothing() {
    let (_d, folder, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Poster");
    let id = opened.session_id;

    fs::write(folder.path().join("not-a-pic.png"), b"plain text").expect("text");
    fs::write(
        folder.path().join("too-big.png"),
        vec![0u8; MAX_TRACE_FILE_BYTES + 10],
    )
    .expect("big");
    let blank = encoded_rgba_png(32, 32, |_, _| [0, 0, 0, 0]);
    fs::write(folder.path().join("blank.png"), &blank).expect("blank");
    fs::write(folder.path().join("broken.png"), png(10, 10)).expect("broken");

    let rows = design_list_pictures(&shell, &project).expect("list");
    assert_eq!(rows.len(), 4);
    for row in &rows {
        let err = design_trace_picture(&shell, &id, &row.id, TraceMode::Logo).expect_err(&row.name);
        assert_eq!(err.code, "bad-trace", "{}", row.name);
        assert!(
            !err.message.contains("SVG"),
            "{}: {}",
            row.name,
            err.message
        );
        assert!(!err.message.contains(&row.name));
        if row.name == "too-big.png" {
            assert!(err.message.contains("8 MB"), "{}", err.message);
        }
        if row.name == "not-a-pic.png" {
            assert!(err.message.contains("PNG"), "{}", err.message);
        }
    }
    let state = design_state(&shell, &id).expect("state");
    assert!(state.items.is_empty());
    assert!(!state.can_undo, "refusals leave no step behind");
}
