//! Docs service tests, and the writer of sample results for the interface type check.

use std::fmt::Write as _;
use std::fs;

use kh_docs::{Block, FindOptions, Span};
use serde::Serialize;

use crate::docs::{self, MAX_DOC_SESSIONS};
use crate::projects::tests::shell_with_project;
use crate::projects::{ProjectView, project_open_folder};
use crate::{Shell, projects};

const NOTE: &str = "# Plan\n\nBuy **two** pens. Pens are cheap.\n\n- one\n- two\n";
/// The first bytes of a PNG that is 2 by 3 pixels. The engine reads only the header.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x02\0\0\0\x03\x08\x06\0\0\0";

fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("json")
}

fn file_id(shell: &Shell, view: &ProjectView, name: &str) -> kh_store::FileId {
    let files = projects::files_list(shell, &view.id).expect("files");
    files
        .iter()
        .find(|f| f.name == name)
        .expect("listed")
        .id
        .clone()
}

fn open_note(shell: &Shell, view: &ProjectView) -> docs::DocSessionView {
    let id = file_id(shell, view, "note.md");
    docs::docs_open(shell, &view.id, &id).expect("open")
}

fn paragraph(text: &str) -> Block {
    Block::Paragraph {
        spans: vec![Span::plain(text)],
    }
}

#[test]
fn edit_undo_and_save_keep_the_original_and_paths_out() {
    let (data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("note.md"), NOTE).expect("note");
    let opened = open_note(&shell, &view);
    assert_eq!(opened.state.word_count, 9);
    assert_eq!(opened.state.outline[0].text, "Plan");
    let id = opened.session_id.clone();

    let mut doc = opened.document.clone();
    doc.blocks.push(paragraph("Added line."));
    let changed = docs::docs_set(&shell, &id, doc).expect("set");
    assert!(changed.state.dirty && changed.state.can_undo);
    assert_eq!(changed.state.word_count, 11);
    let undone = docs::docs_undo(&shell, &id).expect("undo");
    assert_eq!(undone.document, opened.document);
    assert!(undone.state.can_redo);
    let redone = docs::docs_redo(&shell, &id).expect("redo");
    assert_eq!(redone.document, changed.document);

    let saved = docs::docs_save(&shell, &id).expect("save");
    assert_eq!(saved.file.name, "note (edited).md");
    assert!(!saved.state.dirty);
    assert_eq!(
        fs::read_to_string(folder.path().join("note.md")).expect("read"),
        NOTE
    );
    let text = fs::read_to_string(folder.path().join("note (edited).md")).expect("saved");
    assert!(text.contains("Added line."));
    let again = docs::docs_save(&shell, &id).expect("save again");
    assert_eq!(again.file.name, "note (edited 2).md");
    for out in [json(&opened), json(&changed), json(&saved)] {
        assert!(!out.contains(&*folder.path().to_string_lossy()), "{out}");
        assert!(!out.contains(&*data.path().to_string_lossy()), "{out}");
    }
    docs::docs_close(&shell, &id).expect("close");
    assert_eq!(shell.docs.count(), 0);
}

#[test]
fn edits_come_back_after_a_crash_and_a_changed_file_drops_them() {
    let (data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("note.md"), NOTE).expect("note");
    let opened = open_note(&shell, &view);
    let mut doc = opened.document.clone();
    doc.blocks.push(paragraph("Typed before the crash."));
    docs::docs_set(&shell, &opened.session_id, doc.clone()).expect("set");
    let rows = docs::docs_list(&shell, &view.id).expect("list");
    assert!(rows[0].has_recovery);
    drop(shell);

    let shell = Shell::new(data.path().to_path_buf()).expect("shell");
    let view = project_open_folder(&shell, folder.path()).expect("project");
    let back = open_note(&shell, &view);
    assert!(back.state.recovered && back.state.dirty);
    assert!(json(&back.document).contains("Typed before the crash."));
    let fresh = docs::docs_discard_changes(&shell, &back.session_id).expect("discard");
    assert!(!fresh.state.dirty && !fresh.state.recovered);
    assert!(!json(&fresh.document).contains("Typed before"));
    assert!(!docs::docs_list(&shell, &view.id).expect("list")[0].has_recovery);

    docs::docs_set(&shell, &back.session_id, doc).expect("set");
    docs::docs_close(&shell, &back.session_id).expect("close");
    fs::write(folder.path().join("note.md"), "# Changed elsewhere\n").expect("changed");
    let later = open_note(&shell, &view);
    assert!(!later.state.recovered);
    assert!(json(&later.document).contains("Changed elsewhere"));
}

#[test]
fn find_and_replace_can_be_taken_back() {
    let (_d, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("note.md"), NOTE).expect("note");
    let id = open_note(&shell, &view).session_id;
    let found = docs::docs_find(&shell, &id, "pens", FindOptions::default()).expect("find");
    assert_eq!(found.len(), 2);
    let one = docs::docs_replace_one(&shell, &id, "pens", "pencils", FindOptions::default(), 1)
        .expect("one");
    assert_eq!(one.replaced, 1);
    let all =
        docs::docs_replace_all(&shell, &id, "pen", "ink", FindOptions::default()).expect("all");
    assert_eq!(all.replaced, 2);
    let none =
        docs::docs_replace_all(&shell, &id, "zebra", "x", FindOptions::default()).expect("none");
    assert_eq!(none.replaced, 0);
    docs::docs_undo(&shell, &id).expect("undo");
    let back = docs::docs_undo(&shell, &id).expect("undo");
    assert!(!back.state.can_undo);
    let long = "x".repeat(2000);
    let error = docs::docs_find(&shell, &id, &long, FindOptions::default()).expect_err("long");
    assert_eq!(error.code, "query-too-long");
}

#[test]
fn creating_never_replaces_and_odd_names_are_made_safe() {
    let (_d, folder, shell, view) = shell_with_project();
    let first = docs::docs_create(&shell, &view.id, "Report").expect("create");
    let second = docs::docs_create(&shell, &view.id, "Report.md").expect("create");
    let odd = docs::docs_create(&shell, &view.id, "../evil:name").expect("odd");
    let blank = docs::docs_create(&shell, &view.id, "  ").expect("blank");
    assert_eq!(first.name, "Report.md");
    assert_eq!(second.name, "Report 2.md");
    assert_eq!(odd.name, "-evil-name.md");
    assert_eq!(blank.name, "Untitled.md");
    assert!(folder.path().join("-evil-name.md").exists());
    let rows = docs::docs_list(&shell, &view.id).expect("list");
    assert_eq!(rows.len(), 4);
    let opened = docs::docs_open(&shell, &view.id, &first.id).expect("open empty");
    assert!(opened.document.blocks.is_empty());
}

#[test]
fn only_markdown_opens_and_open_documents_are_capped() {
    let (_d, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("a.csv"), "x\n").expect("csv");
    let csv = file_id(&shell, &view, "a.csv");
    assert_eq!(
        docs::docs_open(&shell, &view.id, &csv)
            .expect_err("csv")
            .code,
        "not-a-document"
    );
    let mut ids = Vec::new();
    for n in 0..=MAX_DOC_SESSIONS {
        let file = docs::docs_create(&shell, &view.id, &format!("d{n}")).expect("create");
        ids.push(file.id);
    }
    for id in &ids[..MAX_DOC_SESSIONS] {
        docs::docs_open(&shell, &view.id, id).expect("open");
    }
    let refused = docs::docs_open(&shell, &view.id, &ids[MAX_DOC_SESSIONS]).expect_err("cap");
    assert_eq!(refused.code, "too-many-open-docs");
    assert_eq!(
        docs::docs_undo(&shell, "nope").expect_err("unknown").code,
        "not-found"
    );
}

#[test]
fn pictures_come_from_project_files_by_id_and_hostile_names_find_nothing() {
    let (_d, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("logo.png"), PNG).expect("png");
    fs::write(folder.path().join("fake.png"), "not a picture").expect("fake");
    fs::write(folder.path().join("note.md"), "# Pics\n").expect("note");
    let id = open_note(&shell, &view).session_id;
    let rows = docs::docs_picture_files(&shell, &view.id).expect("rows");
    assert_eq!(rows.len(), 2);
    let logo = file_id(&shell, &view, "logo.png");
    let block = docs::docs_picture(&shell, &id, &logo, "Our logo").expect("block");
    assert_eq!(
        block,
        Block::Picture {
            name: "logo.png".into(),
            alt: "Our logo".into()
        }
    );
    let fake = file_id(&shell, &view, "fake.png");
    assert_eq!(
        docs::docs_picture(&shell, &id, &fake, "x")
            .expect_err("fake")
            .code,
        "not-a-picture"
    );
    let data = docs::docs_picture_data(&shell, &id, "logo.png").expect("data");
    assert_eq!(data.mime, "image/png");
    assert!(data.base64.starts_with("iVBORw0KGgo"));
    for bad in [
        "../logo.png",
        "/etc/passwd",
        "fake.png",
        "missing.png",
        ".kola-hub/x.png",
    ] {
        assert!(docs::docs_picture_data(&shell, &id, bad).is_err(), "{bad}");
    }
}

#[test]
fn word_export_is_a_new_file_and_import_saves_pictures_and_reports_what_is_left_out() {
    let (_d, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("logo.png"), PNG).expect("png");
    fs::write(
        folder.path().join("note.md"),
        "# Pics\n\n![Our logo](logo.png)\n\n![Gone](gone.png)\n",
    )
    .expect("note");
    let id = open_note(&shell, &view).session_id;
    let exported = docs::docs_export_word(&shell, &id).expect("export");
    assert_eq!(exported.file.name, "note.docx");
    assert_eq!(exported.skipped_pictures, vec!["gone.png".to_owned()]);
    let again = docs::docs_export_word(&shell, &id).expect("export again");
    assert_eq!(again.file.name, "note 2.docx");
    assert!(
        fs::read_to_string(folder.path().join("note.md"))
            .expect("md")
            .starts_with("# Pics")
    );

    let imported = docs::docs_import_word(&shell, &view.id, &exported.file.id).expect("import");
    assert_eq!(imported.file.name, "note 2.md");
    assert_eq!(imported.pictures, 1);
    let text = fs::read_to_string(folder.path().join("note 2.md")).expect("imported");
    assert!(text.contains("note-pictures/image-1.png"), "{text}");
    assert!(folder.path().join("note-pictures/image-1.png").exists());
    let opened = docs::docs_open(&shell, &view.id, &imported.file.id).expect("open");
    let shown = docs::docs_picture_data(&shell, &opened.session_id, "note-pictures/image-1.png");
    assert_eq!(shown.expect("data").mime, "image/png");
    assert!(!json(&imported).contains(&*folder.path().to_string_lossy()));

    fs::write(folder.path().join("bad.docx"), "not a zip").expect("bad");
    let bad = file_id(&shell, &view, "bad.docx");
    let error = docs::docs_import_word(&shell, &view.id, &bad).expect_err("bad");
    assert_eq!(error.code, "docs-notAWordFile");
}

#[test]
fn a_huge_document_is_refused() {
    let (_d, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("note.md"), NOTE).expect("note");
    let id = open_note(&shell, &view).session_id;
    let big = "x".repeat(1 << 20);
    let doc = kh_docs::Document {
        blocks: (0..17).map(|_| paragraph(&big)).collect(),
    };
    assert_eq!(
        docs::docs_set(&shell, &id, doc).expect_err("big").code,
        "docs-tooLarge"
    );
}

#[test]
fn docs_contract_tests_write_typescript() {
    let (_d, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("logo.png"), PNG).expect("png");
    fs::write(
        folder.path().join("note.md"),
        "# Plan\n\nBuy **two** [pens](https://example.org).\n\n1. a\n   - b\n\n| x | y |\n| - | - |\n| 1 | 2 |\n\n![Our logo](logo.png)\n\n<!-- pagebreak -->\n\nEnd.\n",
    )
    .expect("note");
    let mut text = String::from(
        "import type { Block, DocChange, DocRow, DocSaved, DocSessionView, ExportReport, FindMatch, ImportReport, PictureData, PictureRow, ReplaceResult, SavedFile, TableFileRow, TableInsertBlock, TableSourceInfo } from \"./src/screens/docs/types.js\";\n",
    );
    let mut add = |name: &str, ty: &str, value: &dyn erased::Json| {
        writeln!(text, "export const {name}: {ty} = {};", value.json()).expect("write");
    };
    let id = open_note(&shell, &view);
    add(
        "rows",
        "DocRow[]",
        &docs::docs_list(&shell, &view.id).expect("rows"),
    );
    add(
        "pictureRows",
        "PictureRow[]",
        &docs::docs_picture_files(&shell, &view.id).expect("p"),
    );
    add(
        "created",
        "SavedFile",
        &docs::docs_create(&shell, &view.id, "New").expect("c"),
    );
    let sid = id.session_id.clone();
    add("opened", "DocSessionView", &id);
    add(
        "found",
        "FindMatch[]",
        &docs::docs_find(&shell, &sid, "two", FindOptions::default()).expect("f"),
    );
    add(
        "replaced",
        "ReplaceResult",
        &docs::docs_replace_all(&shell, &sid, "two", "three", FindOptions::default()).expect("r"),
    );
    add(
        "undone",
        "DocChange",
        &docs::docs_undo(&shell, &sid).expect("u"),
    );
    let logo = file_id(&shell, &view, "logo.png");
    add(
        "pictureBlock",
        "Block",
        &docs::docs_picture(&shell, &sid, &logo, "Our logo").expect("b"),
    );
    add(
        "pictureData",
        "PictureData",
        &docs::docs_picture_data(&shell, &sid, "logo.png").expect("d"),
    );
    add(
        "saved",
        "DocSaved",
        &docs::docs_save(&shell, &sid).expect("s"),
    );
    let exported = docs::docs_export_word(&shell, &sid).expect("e");
    add("exported", "ExportReport", &exported);
    add(
        "imported",
        "ImportReport",
        &docs::docs_import_word(&shell, &view.id, &exported.file.id).expect("i"),
    );
    fs::write(
        folder.path().join("prices.csv"),
        "Market,Price\nNorth,1200\n",
    )
    .expect("csv");
    let table_files = docs::docs_table_files(&shell, &view.id).expect("tf");
    add("tableFiles", "TableFileRow[]", &table_files);
    let csv_id = &table_files[0].id;
    add(
        "tableInfo",
        "TableSourceInfo",
        &docs::docs_table_info(&shell, &view.id, csv_id, None).expect("ti"),
    );
    add(
        "tableInsert",
        "TableInsertBlock",
        &docs::docs_table_from_file(&shell, &sid, csv_id, None, &[0, 1]).expect("tb"),
    );
    if let Some(path) = std::env::var_os("KH_CONTRACT_OUT_DOCS") {
        fs::write(path, text).expect("write docs contract samples");
    }
}

mod erased {
    pub trait Json {
        fn json(&self) -> String;
    }
    impl<T: serde::Serialize> Json for T {
        fn json(&self) -> String {
            serde_json::to_string(self).expect("json")
        }
    }
}

#[test]
fn opening_an_open_document_again_gives_the_same_session() {
    let (_data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("note.md"), NOTE).expect("note");
    let first = open_note(&shell, &view);
    let mut doc = first.document.clone();
    doc.blocks.push(paragraph("Not saved yet."));
    docs::docs_set(&shell, &first.session_id, doc.clone()).expect("set");
    let second = open_note(&shell, &view);
    assert_eq!(second.session_id, first.session_id);
    assert!(second.state.dirty);
    assert_eq!(shell.docs.count(), 1);
}

#[test]
fn a_new_modified_time_keeps_the_recovery_and_a_different_file_puts_it_aside() {
    let (data, folder, shell, view) = shell_with_project();
    let path = folder.path().join("note.md");
    fs::write(&path, NOTE).expect("note");
    let opened = open_note(&shell, &view);
    let mut doc = opened.document.clone();
    doc.blocks.push(paragraph("Typed before the crash."));
    docs::docs_set(&shell, &opened.session_id, doc).expect("set");
    drop(shell);
    // As after a restore from a backup: same content, new time.
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&path)
        .and_then(|f| f.set_modified(later))
        .expect("touch");

    let shell = Shell::new(data.path().to_path_buf()).expect("shell");
    let view = project_open_folder(&shell, folder.path()).expect("project");
    let back = open_note(&shell, &view);
    assert!(back.state.recovered && !back.recovery_kept_aside);
    docs::docs_close(&shell, &back.session_id).expect("close");

    fs::write(&path, "# Another text\n").expect("changed");
    let other = open_note(&shell, &view);
    assert!(!other.state.recovered && other.recovery_kept_aside);
    let old = folder.path().join(".kola-hub").join("docs-journal");
    let kept: Vec<_> = fs::read_dir(old)
        .expect("dir")
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".json.old"))
        .collect();
    assert_eq!(kept.len(), 1);
    assert!(
        fs::read_to_string(kept[0].path())
            .expect("old")
            .contains("Typed before the crash.")
    );
}

#[test]
fn a_failed_last_journal_write_keeps_the_document_open() {
    let (_data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("note.md"), NOTE).expect("note");
    let opened = open_note(&shell, &view);
    let mut doc = opened.document.clone();
    doc.blocks.push(paragraph("first"));
    docs::docs_set(&shell, &opened.session_id, doc.clone()).expect("set");
    // A second edit inside the write gap leaves the journal behind.
    doc.blocks.push(paragraph("second"));
    docs::docs_set(&shell, &opened.session_id, doc).expect("set again");
    let dir = folder
        .path()
        .join(kh_store::names::WORK_DIR)
        .join("docs-journal");
    fs::remove_dir_all(&dir).expect("remove");
    fs::write(&dir, b"in the way").expect("block");
    let err = docs::docs_close(&shell, &opened.session_id).expect_err("must fail");
    assert_eq!(err.code, "journal-failed");
    assert!(docs::docs_flush_all(&shell).iter().any(|n| n == "note.md"));
    // Still open: its edits are still there.
    let change = docs::docs_set(&shell, &opened.session_id, opened.document.clone());
    assert!(change.is_ok());
    fs::remove_file(&dir).expect("clear");
    docs::docs_close(&shell, &opened.session_id).expect("closes once it can be kept");
}

#[test]
fn a_picture_that_declares_a_huge_size_is_not_sent_to_the_window() {
    let (_d, folder, shell, view) = shell_with_project();
    let mut huge = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    huge.extend_from_slice(&30_000u32.to_be_bytes());
    huge.extend_from_slice(&30_000u32.to_be_bytes());
    huge.extend_from_slice(b"\x08\x06\0\0\0");
    fs::write(folder.path().join("huge.png"), huge).expect("png");
    fs::write(folder.path().join("note.md"), "# Pics\n").expect("note");
    let id = open_note(&shell, &view).session_id;
    let err = docs::docs_picture_data(&shell, &id, "huge.png").expect_err("huge");
    assert_eq!(err.code, "picture-unavailable");
    let huge_id = file_id(&shell, &view, "huge.png");
    assert!(docs::docs_picture(&shell, &id, &huge_id, "x").is_err());
}

#[test]
fn a_skipped_recovery_write_is_reported_until_a_checkpoint_writes_it() {
    let (_data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("note.md"), NOTE).expect("note");
    let opened = open_note(&shell, &view);
    let id = &opened.session_id;
    let mut doc = opened.document.clone();
    doc.blocks.push(paragraph("First."));
    let first = docs::docs_set(&shell, id, doc.clone()).expect("first");
    assert!(
        !first.state.journal_behind,
        "the first write is not skipped"
    );
    doc.blocks.push(paragraph("Second, a moment later."));
    let second = docs::docs_set(&shell, id, doc).expect("second");
    assert!(
        second.state.journal_behind,
        "a write inside the gap is skipped"
    );
    docs::docs_checkpoint(&shell, id).expect("checkpoint");
    let state = docs::docs_undo(&shell, id).expect("undo").state;
    assert!(
        state.journal_behind,
        "the next quick change is skipped again"
    );
    docs::docs_checkpoint(&shell, id).expect("checkpoint");
    docs::docs_close(&shell, id).expect("close");
    assert!(docs::docs_list(&shell, &view.id).expect("list")[0].has_recovery);
}

#[test]
fn a_read_only_document_leaves_the_recovery_file_alone() {
    let (data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("note.md"), NOTE).expect("note");
    let opened = open_note(&shell, &view);
    let mut doc = opened.document.clone();
    doc.blocks.push(paragraph("Unsaved."));
    docs::docs_set(&shell, &opened.session_id, doc).expect("set");
    drop(shell);

    // Another process, such as the AI server, reads the file.
    let shell = Shell::new(data.path().to_path_buf()).expect("shell");
    let view = project_open_folder(&shell, folder.path()).expect("project");
    let id = file_id(&shell, &view, "note.md");
    let read = docs::docs_open_read_only(&shell, &view.id, &id).expect("read");
    assert!(!read.state.recovered && !read.state.journal_behind);
    assert!(!json(&read.document).contains("Unsaved."));
    docs::docs_close(&shell, &read.session_id).expect("close");
    assert!(docs::docs_list(&shell, &view.id).expect("list")[0].has_recovery);
    let back = open_note(&shell, &view);
    assert!(back.state.recovered && json(&back.document).contains("Unsaved."));
}

#[test]
fn insert_table_from_csv_and_xlsx_respects_limits_undo_and_journal() {
    use crate::clean::xlsx_tests::{csv_rows, workbook};

    let (data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("note.md"), NOTE).expect("note");

    // A CSV with 210 rows and 14 columns to test both limits.
    let mut csv = (1..=14)
        .map(|i| format!("Col{i}"))
        .collect::<Vec<_>>()
        .join(",");
    csv.push('\n');
    for r in 1..=210 {
        let line = (1..=14)
            .map(|c| format!("r{r}c{c}"))
            .collect::<Vec<_>>()
            .join(",");
        csv.push_str(&line);
        csv.push('\n');
    }
    fs::write(folder.path().join("big.csv"), &csv).expect("csv");

    let sheets = [
        ("Summary", csv_rows("Item,Count\nPens,4\n")),
        (
            "Details",
            csv_rows("Market,Maize,Beans\nNorth,1200,900\nEast,1350,950\n"),
        ),
    ];
    fs::write(folder.path().join("book.xlsx"), workbook(&sheets, &[])).expect("xlsx");
    fs::write(folder.path().join("bad.xlsx"), b"not a zip").expect("bad xlsx");

    let files = docs::docs_table_files(&shell, &view.id).expect("table files");
    assert_eq!(files.len(), 3);
    let csv_id = &files.iter().find(|f| f.name == "big.csv").expect("csv").id;
    let xlsx_id = &files
        .iter()
        .find(|f| f.name == "book.xlsx")
        .expect("xlsx")
        .id;
    let bad_id = &files.iter().find(|f| f.name == "bad.xlsx").expect("bad").id;

    let csv_info = docs::docs_table_info(&shell, &view.id, csv_id, None).expect("csv info");
    assert_eq!(csv_info.row_count, 210);
    assert_eq!(csv_info.columns.len(), 14);
    assert_eq!(csv_info.max_rows, docs::MAX_TABLE_INSERT_ROWS);
    assert_eq!(csv_info.max_columns, docs::MAX_TABLE_INSERT_COLUMNS);

    let xlsx_info =
        docs::docs_table_info(&shell, &view.id, xlsx_id, Some("Details")).expect("xlsx info");
    assert_eq!(xlsx_info.sheets, vec!["Summary", "Details"]);
    assert_eq!(xlsx_info.sheet.as_deref(), Some("Details"));
    assert_eq!(xlsx_info.columns, vec!["Market", "Maize", "Beans"]);
    assert_eq!(xlsx_info.row_count, 2);

    assert_eq!(
        docs::docs_table_info(&shell, &view.id, bad_id, None)
            .expect_err("bad xlsx")
            .code,
        "cannot-open"
    );

    let opened = open_note(&shell, &view);
    let sid = &opened.session_id;
    let too_many: Vec<usize> = (0..13).collect();
    assert_eq!(
        docs::docs_table_from_file(&shell, sid, csv_id, None, &too_many)
            .expect_err("13 cols")
            .code,
        "too-many-columns"
    );
    assert_eq!(
        docs::docs_table_from_file(&shell, sid, csv_id, None, &[])
            .expect_err("0 cols")
            .code,
        "no-columns-chosen"
    );
    assert_eq!(
        docs::docs_table_from_file(&shell, sid, xlsx_id, Some("Details"), &[9])
            .expect_err("bad col")
            .code,
        "bad-column"
    );

    let trimmed =
        docs::docs_table_from_file(&shell, sid, csv_id, None, &[0, 2]).expect("csv block");
    assert_eq!(trimmed.total_rows, 210);
    assert_eq!(trimmed.kept_rows, 200);
    assert_eq!(trimmed.total_columns, 14);
    assert_eq!(trimmed.kept_columns, 2);
    if let Block::Table { header, rows } = &trimmed.block {
        assert_eq!(header.len(), 2);
        assert_eq!(rows.len(), 200);
    } else {
        panic!("expected table block");
    }

    let picked =
        docs::docs_table_from_file(&shell, sid, xlsx_id, Some("Details"), &[0, 2]).expect("xlsx");
    let mut next = opened.document.clone();
    next.blocks.push(picked.block);
    let after = docs::docs_set(&shell, sid, next).expect("set");
    assert!(json(&after.document).contains("North"));
    assert!(json(&after.document).contains("900"));
    assert!(!json(&after.document).contains("1200"));

    // Undo removes the inserted table in one step.
    let undone = docs::docs_undo(&shell, sid).expect("undo");
    assert_eq!(undone.document, opened.document);
    let redone = docs::docs_redo(&shell, sid).expect("redo");
    assert!(json(&redone.document).contains("North"));
    docs::docs_checkpoint(&shell, sid).expect("checkpoint");

    // Changing the source workbook later does not affect the copied table.
    fs::write(folder.path().join("book.xlsx"), b"changed").expect("overwrite source");
    drop(shell);

    let shell = Shell::new(data.path().to_path_buf()).expect("shell");
    let view = project_open_folder(&shell, folder.path()).expect("project");
    let recovered = open_note(&shell, &view);
    assert!(recovered.state.recovered);
    assert!(json(&recovered.document).contains("North"));
}

#[test]
fn subfolder_pictures_are_listed_insertable_and_exported() {
    let (_data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("note.md"), "# Charts\n").expect("note");
    fs::create_dir_all(folder.path().join("charts")).expect("charts dir");
    fs::write(folder.path().join("charts/sales.png"), PNG).expect("chart png");
    fs::create_dir_all(folder.path().join(".hidden")).expect("hidden dir");
    fs::write(folder.path().join(".hidden/skip.png"), PNG).expect("hidden png");

    let pics = docs::docs_picture_files(&shell, &view.id).expect("pictures");
    assert_eq!(pics.len(), 1);
    assert_eq!(pics[0].name, "charts/sales.png");

    let opened = open_note(&shell, &view);
    let sid = &opened.session_id;
    let block = docs::docs_picture(&shell, sid, &pics[0].id, "Sales chart").expect("block");
    assert_eq!(
        block,
        Block::Picture {
            name: "charts/sales.png".to_owned(),
            alt: "Sales chart".to_owned(),
        }
    );
    let data = docs::docs_picture_data(&shell, sid, "charts/sales.png").expect("data");
    assert_eq!(data.mime, "image/png");

    let mut next = opened.document.clone();
    next.blocks.push(block);
    docs::docs_set(&shell, sid, next).expect("set");
    let exported = docs::docs_export_word(&shell, sid).expect("export");
    assert!(exported.skipped_pictures.is_empty());
}

#[test]
fn templates_create_filled_documents_without_overwriting() {
    let (_data, _folder, shell, view) = shell_with_project();
    for (kind, expected_word) in [
        (docs::TemplateKind::Report, "Summary"),
        (docs::TemplateKind::Minutes, "Decisions"),
        (docs::TemplateKind::Letter, "Sincerely"),
    ] {
        let made = docs::docs_create_with_template(&shell, &view.id, "Draft", kind).expect("make");
        let opened = docs::docs_open(&shell, &view.id, &made.id).expect("open");
        assert!(
            json(&opened.document)
                .to_ascii_lowercase()
                .contains(&expected_word.to_ascii_lowercase()),
            "template {kind:?} should contain {expected_word}"
        );
        docs::docs_close(&shell, &opened.session_id).expect("close");
    }
    let blank =
        docs::docs_create_with_template(&shell, &view.id, "Draft", docs::TemplateKind::Blank)
            .expect("blank");
    assert_eq!(blank.name, "Draft 4.md");
    let opened = docs::docs_open(&shell, &view.id, &blank.id).expect("open blank");
    assert!(opened.document.blocks.is_empty());
    assert!(opened.dropped_marks.is_empty());
}

#[test]
fn opening_markdown_reports_dropped_marks() {
    let (_data, folder, shell, view) = shell_with_project();
    fs::write(
        folder.path().join("note.md"),
        "> Quote\n\nSome `code` and ~~cut~~.\n\n---\n\n<div>html</div>\n",
    )
    .expect("write");
    let opened = open_note(&shell, &view);
    let kinds: Vec<docs::MarkdownDroppedKind> =
        opened.dropped_marks.iter().map(|d| d.kind).collect();
    assert_eq!(
        kinds,
        vec![
            docs::MarkdownDroppedKind::BlockQuotes,
            docs::MarkdownDroppedKind::Code,
            docs::MarkdownDroppedKind::HorizontalRules,
            docs::MarkdownDroppedKind::Strikethrough,
            docs::MarkdownDroppedKind::RawHtml,
        ]
    );
}
