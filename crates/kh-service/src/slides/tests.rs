use std::fs;

use kh_slides::{Command, Layout};
use kh_store::{FileId, ProjectId};

use super::*;
use crate::projects::tests::shell_with_project;

pub(crate) fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    b.extend_from_slice(b"IHDR");
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    b
}

pub(crate) fn setup() -> (tempfile::TempDir, tempfile::TempDir, Shell, ProjectId) {
    let (data, folder, shell, view) = shell_with_project();
    (data, folder, shell, view.id)
}

fn open_new(shell: &Shell, project: &ProjectId, title: &str) -> (SavedFile, DeckOpened) {
    let made = slides_create(shell, project, title).expect("create");
    let opened = slides_open(shell, project, &made.id).expect("open");
    (made, opened)
}

fn add_slide() -> Command {
    Command::AddSlide {
        index: None,
        layout: Layout::Bullets,
    }
}

#[test]
fn a_new_deck_is_listed_and_never_replaces_another_file() {
    let (_d, folder, shell, project) = setup();
    let first = slides_create(&shell, &project, "Harvest plan").expect("first");
    let second = slides_create(&shell, &project, "Harvest plan").expect("second");
    assert_eq!(first.name, "Harvest plan.khslides");
    assert_eq!(second.name, "Harvest plan 2.khslides");
    fs::write(folder.path().join("notes.txt"), "n").expect("txt");
    let rows = slides_list(&shell, &project).expect("list");
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.name.ends_with(".khslides")));
}

#[test]
fn titles_are_checked_and_turned_into_safe_names() {
    let (_d, _f, shell, project) = setup();
    assert_eq!(
        slides_create(&shell, &project, "  ")
            .expect_err("empty")
            .code,
        "bad-title"
    );
    let long = "x".repeat(200);
    assert_eq!(
        slides_create(&shell, &project, &long)
            .expect_err("long")
            .code,
        "bad-title"
    );
    let odd = slides_create(&shell, &project, "A/B: \"plan\"?").expect("odd");
    assert_eq!(odd.name, "A B plan.khslides");
    let blank = slides_create(&shell, &project, "///").expect("blank");
    assert_eq!(blank.name, "Presentation.khslides");
}

#[test]
fn changes_undo_redo_and_come_with_fit_information() {
    let (_d, _f, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Plan");
    let id = opened.session_id;
    assert_eq!(opened.state.slides.len(), 1);
    assert!(!opened.state.unsaved);
    let state = slides_apply(&shell, &id, add_slide()).expect("add");
    assert_eq!(state.slides.len(), 2);
    assert!(state.unsaved && state.can_undo && !state.can_redo);
    let mut long = state.slides[1].slide.clone();
    long.body = vec!["word ".repeat(60); 20];
    let state = slides_apply(
        &shell,
        &id,
        Command::SetSlide {
            index: 1,
            slide: long,
        },
    )
    .expect("set");
    assert!(state.slides[1].fit.overflow);
    assert!(!state.slides[0].fit.overflow);
    let state = slides_undo(&shell, &id).expect("undo");
    assert!(!state.slides[1].fit.overflow && state.can_redo);
    let state = slides_redo(&shell, &id).expect("redo");
    assert!(state.slides[1].fit.overflow);
    let refused = slides_apply(&shell, &id, Command::RemoveSlide { index: 9 }).expect_err("no");
    assert_eq!(refused.code, "no-such-slide");
    assert_eq!(slides_state(&shell, &id).expect("state").slides.len(), 2);
}

#[test]
fn unsaved_changes_survive_a_crash_and_saving_clears_them() {
    let (_d, folder, shell, project) = setup();
    let (made, opened) = open_new(&shell, &project, "Plan");
    slides_apply(&shell, &opened.session_id, add_slide()).expect("add");
    let journal = folder
        .path()
        .join(WORK_DIR)
        .join(JOURNAL_DIR)
        .join(format!("{}.json", made.id.as_str()));
    assert!(journal.exists());
    // The window closes without saving: the next open brings the change back.
    slides_close(&shell, &opened.session_id).expect("close");
    let again = slides_open(&shell, &project, &made.id).expect("reopen");
    assert!(again.recovered && again.state.unsaved);
    assert_eq!(again.state.slides.len(), 2);
    let original = fs::read(folder.path().join(&made.name)).expect("original");
    let saved = slides_save(&shell, &again.session_id).expect("save");
    assert_eq!(saved.name, "Plan (saved).khslides");
    assert_eq!(
        fs::read(folder.path().join(&made.name)).expect("same"),
        original
    );
    assert!(!journal.exists());
    slides_close(&shell, &again.session_id).expect("close");
    let plain = slides_open(&shell, &project, &saved.id).expect("open saved");
    assert!(!plain.recovered);
    assert_eq!(plain.state.slides.len(), 2);
}

#[test]
fn a_damaged_safety_copy_is_ignored() {
    let (_d, folder, shell, project) = setup();
    let (made, opened) = open_new(&shell, &project, "Plan");
    slides_apply(&shell, &opened.session_id, add_slide()).expect("add");
    slides_close(&shell, &opened.session_id).expect("close");
    let journal = folder
        .path()
        .join(WORK_DIR)
        .join(JOURNAL_DIR)
        .join(format!("{}.json", made.id.as_str()));
    fs::write(journal, "{ not json").expect("break");
    let again = slides_open(&shell, &project, &made.id).expect("open");
    assert!(!again.recovered);
    assert_eq!(again.state.slides.len(), 1);
}

#[test]
fn open_decks_are_capped_and_one_file_opens_once() {
    let (_d, _f, shell, project) = setup();
    let (made, first) = open_new(&shell, &project, "One");
    let twice = slides_open(&shell, &project, &made.id).expect_err("twice");
    assert_eq!(twice.code, "already-open");
    for title in ["Two", "Three"] {
        open_new(&shell, &project, title);
    }
    let made = slides_create(&shell, &project, "Four").expect("create");
    let over = slides_open(&shell, &project, &made.id).expect_err("cap");
    assert_eq!(over.code, "too-many-open");
    slides_close(&shell, &first.session_id).expect("close");
    slides_open(&shell, &project, &made.id).expect("room again");
    assert_eq!(shell.decks.count(), MAX_DECKS);
}

#[test]
fn files_that_are_not_decks_are_refused_without_panics() {
    let (_d, folder, shell, project) = setup();
    for (name, bytes) in [
        ("a.txt", b"hello".to_vec()),
        ("b.khslides", b"{ nope".to_vec()),
        (
            "c.khslides",
            br#"{"version":9,"slides":[{"id":1}]}"#.to_vec(),
        ),
        ("d.khslides", br#"{"version":1,"slides":[]}"#.to_vec()),
        ("e.khslides", vec![b' '; MAX_DECK_JSON_BYTES + 10]),
    ] {
        fs::write(folder.path().join(name), bytes).expect("write");
    }
    let id_of = |name: &str| {
        let rows = crate::projects::files_list(&shell, &project).expect("files");
        rows.into_iter().find(|r| r.name == name).expect("row").id
    };
    let code = |name: &str| {
        slides_open(&shell, &project, &id_of(name))
            .expect_err(name)
            .code
    };
    assert_eq!(code("a.txt"), "not-a-deck");
    assert_eq!(code("b.khslides"), "deck-unreadable");
    assert_eq!(code("c.khslides"), "newer-version");
    assert_eq!(code("d.khslides"), "last-slide");
    assert_eq!(code("e.khslides"), "too-big");
    assert_eq!(shell.decks.count(), 0);
}

#[test]
fn pictures_come_from_project_files_by_id() {
    let (_d, folder, shell, project) = setup();
    fs::write(folder.path().join("field.png"), png(640, 480)).expect("png");
    fs::write(folder.path().join("fake.png"), b"not a picture").expect("fake");
    let (_, opened) = open_new(&shell, &project, "Plan");
    let id = opened.session_id;
    let pictures = slides_list_pictures(&shell, &project).expect("pictures");
    assert_eq!(pictures.len(), 2);
    let pick = |name: &str| {
        pictures
            .iter()
            .find(|p| p.name == name)
            .expect("row")
            .id
            .clone()
    };
    slides_apply(&shell, &id, add_slide()).expect("add");
    let state = slides_add_picture(&shell, &id, 1, &pick("field.png"), " A field ").expect("pic");
    let slide = &state.slides[1];
    assert_eq!(slide.slide.layout, Layout::Picture);
    assert_eq!(slide.slide.picture.as_ref().expect("ref").alt, "A field");
    assert!(!slide.picture_missing);
    assert_eq!(
        (state.pictures[0].width, state.pictures[0].height),
        (640, 480)
    );
    let bad = slides_add_picture(&shell, &id, 1, &pick("fake.png"), "").expect_err("fake");
    assert_eq!(bad.code, "bad-picture");
    let no_slide = slides_add_picture(&shell, &id, 9, &pick("field.png"), "").expect_err("slide");
    assert_eq!(no_slide.code, "no-such-slide");
    let undone = slides_undo(&shell, &id).expect("undo");
    assert!(undone.slides[1].slide.picture.is_none());
}

#[test]
fn picture_data_is_given_only_for_pictures_the_deck_uses() {
    let (_d, folder, shell, project) = setup();
    fs::write(folder.path().join("field.png"), png(8, 8)).expect("png");
    fs::write(folder.path().join("other.png"), png(9, 9)).expect("png");
    fs::write(folder.path().join("secret.txt"), b"plain text").expect("txt");
    let (_, opened) = open_new(&shell, &project, "Plan");
    let id = opened.session_id;
    let pictures = slides_list_pictures(&shell, &project).expect("pictures");
    let field = pictures
        .iter()
        .find(|p| p.name == "field.png")
        .expect("row");
    let other = pictures
        .iter()
        .find(|p| p.name == "other.png")
        .expect("row");
    slides_apply(&shell, &id, add_slide()).expect("add");
    slides_add_picture(&shell, &id, 1, &field.id, "").expect("pic");
    let data = slides_picture_data(&shell, &id, &field.id).expect("data");
    assert_eq!(data.mime, "image/png");
    assert!(data.base64.starts_with("iVBOR"));
    let err = slides_picture_data(&shell, &id, &other.id).expect_err("refused");
    assert_eq!(err.code, "not-found");
    assert!(slides_picture_data(&shell, "no-session", &field.id).is_err());
}

#[test]
fn a_picture_that_goes_missing_is_flagged_and_the_export_still_works() {
    let (_d, folder, shell, project) = setup();
    fs::write(folder.path().join("field.png"), png(10, 10)).expect("png");
    let (made, opened) = open_new(&shell, &project, "Plan");
    let id = opened.session_id;
    let pictures = slides_list_pictures(&shell, &project).expect("pictures");
    slides_apply(&shell, &id, add_slide()).expect("add");
    slides_add_picture(&shell, &id, 1, &pictures[0].id, "").expect("pic");
    let saved = slides_save(&shell, &id).expect("save");
    slides_close(&shell, &id).expect("close");
    fs::remove_file(folder.path().join("field.png")).expect("remove");
    let again = slides_open(&shell, &project, &saved.id).expect("open");
    assert!(again.state.slides[1].picture_missing);
    let export = slides_export(&shell, &again.session_id).expect("export");
    assert_eq!((export.pictures_placed, export.pictures_missing), (0, 1));
    assert!(made.name.ends_with(".khslides"));
}

#[test]
fn export_writes_a_new_powerpoint_file_beside_the_deck() {
    let (_d, folder, shell, project) = setup();
    fs::write(folder.path().join("field.png"), png(30, 20)).expect("png");
    let (made, opened) = open_new(&shell, &project, "Plan");
    let id = opened.session_id;
    let pictures = slides_list_pictures(&shell, &project).expect("pictures");
    slides_apply(&shell, &id, add_slide()).expect("add");
    slides_add_picture(&shell, &id, 1, &pictures[0].id, "A field").expect("pic");
    let first = slides_export(&shell, &id).expect("export");
    assert_eq!(first.file.name, "Plan.pptx");
    assert_eq!(
        (first.slides, first.pictures_placed, first.pictures_missing),
        (2, 1, 0)
    );
    let bytes = fs::read(folder.path().join("Plan.pptx")).expect("file");
    assert!(bytes.starts_with(b"PK"));
    let second = slides_export(&shell, &id).expect("again");
    assert_eq!(second.file.name, "Plan 2.pptx");
    assert!(folder.path().join(&made.name).exists());
    let json = serde_json::to_string(&first).expect("json");
    assert!(!json.contains(folder.path().to_string_lossy().as_ref()));
}

#[test]
fn nothing_that_crosses_to_the_interface_holds_a_path() {
    let (_d, folder, shell, project) = setup();
    let (made, opened) = open_new(&shell, &project, "Plan");
    let text = serde_json::to_string(&(&made, &opened)).expect("json");
    assert!(!text.contains(folder.path().to_string_lossy().as_ref()));
    assert!(!text.contains(WORK_DIR));
}

#[test]
fn an_unknown_session_or_file_is_not_found() {
    let (_d, _f, shell, project) = setup();
    assert_eq!(
        slides_state(&shell, "d99").expect_err("no").code,
        "not-found"
    );
    slides_close(&shell, "d99").expect("closing nothing is fine");
    let stranger: FileId = serde_json::from_str("\"abc\"").expect("id");
    assert!(slides_open(&shell, &project, &stranger).is_err());
}

#[cfg(unix)]
#[test]
fn a_link_planted_at_the_safety_copy_name_never_reaches_another_file() {
    let (_d, folder, shell, project) = setup();
    let made = slides_create(&shell, &project, "Linked").expect("create");
    let outside = folder.path().join("thesis.txt");
    fs::write(&outside, "precious").expect("outside");
    let dir = folder.path().join(WORK_DIR).join(JOURNAL_DIR);
    fs::create_dir_all(&dir).expect("dir");
    std::os::unix::fs::symlink(&outside, dir.join(format!("{}.json", made.id.as_str())))
        .expect("link");
    let opened = slides_open(&shell, &project, &made.id).expect("open");
    let state = slides_apply(&shell, &opened.session_id, add_slide()).expect("apply");
    assert!(!state.journal_failed);
    assert_eq!(fs::read_to_string(&outside).expect("read"), "precious");
}

#[test]
fn a_safety_copy_for_another_version_of_the_deck_is_kept_aside_not_offered() {
    let (_d, folder, shell, project) = setup();
    let (made, opened) = open_new(&shell, &project, "Stamped");
    slides_apply(&shell, &opened.session_id, add_slide()).expect("apply");
    slides_close(&shell, &opened.session_id).expect("close");
    let again = slides_open(&shell, &project, &made.id).expect("again");
    assert!(again.recovered && !again.recovery_kept_aside);
    slides_close(&shell, &again.session_id).expect("close");
    // The file is replaced by another version while the safety copy waits.
    let path = folder.path().join("Stamped.khslides");
    let mut text = fs::read_to_string(&path).expect("read");
    text.push('\n');
    fs::write(&path, text).expect("changed");
    let newer = slides_open(&shell, &project, &made.id).expect("newer");
    assert!(!newer.recovered && newer.recovery_kept_aside);
    let old = folder
        .path()
        .join(WORK_DIR)
        .join(JOURNAL_DIR)
        .join(format!("{}.json.old", made.id.as_str()));
    assert!(old.is_file());
}

/// What the slide screen lets a person type, read from its own source so the two cannot drift apart.
fn screen_limit(name: &str) -> usize {
    let source = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../ui/src/screens/slides/editor.ts"
    ))
    .expect("editor source");
    let line = source
        .lines()
        .find(|l| l.starts_with(&format!("const {name} = ")))
        .unwrap_or_else(|| panic!("{name} is missing"));
    line.trim_end_matches(';')
        .rsplit(' ')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{name} is not a number"))
}

#[test]
fn what_the_slide_screen_allows_is_what_the_engine_accepts() {
    let (_d, _f, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Plan");
    let id = opened.session_id;
    let mut slide = opened.state.slides[0].slide.clone();
    slide.layout = Layout::Table;
    // The screen's add-row and add-column buttons stop at these sizes.
    slide.table =
        vec![
            vec!["x".repeat(screen_limit("MAX_CELL_CHARS")); screen_limit("MAX_TABLE_COLS")];
            screen_limit("MAX_TABLE_ROWS")
        ];
    slide.title = "t".repeat(screen_limit("MAX_TITLE_CHARS"));
    slide.notes = "n".repeat(screen_limit("MAX_NOTES_CHARS"));
    slides_apply(
        &shell,
        &id,
        Command::SetSlide {
            index: 0,
            slide: slide.clone(),
        },
    )
    .expect("everything the screen allows is accepted");
    // One more of anything is refused, which is why the screen must stop earlier.
    slide.table.push(vec![String::new(); 2]);
    let refused =
        slides_apply(&shell, &id, Command::SetSlide { index: 0, slide }).expect_err("17th");
    assert_eq!(refused.code, "too-big");
}

/// A valid PNG header padded with zeros to `len` bytes, so the file is big but still a picture.
fn big_png(len: usize) -> Vec<u8> {
    let mut b = png(8, 8);
    b.resize(len, 0);
    b
}

#[test]
fn pictures_past_the_export_total_are_refused_when_chosen() {
    let (_d, folder, shell, project) = setup();
    let each = 7 * 1024 * 1024;
    let names: Vec<String> = (0..6).map(|i| format!("p{i}.png")).collect();
    for n in &names {
        fs::write(folder.path().join(n), big_png(each)).expect("png");
    }
    let (_, opened) = open_new(&shell, &project, "Plan");
    let id = opened.session_id;
    let rows = slides_list_pictures(&shell, &project).expect("pictures");
    let mut refused = None;
    for (i, n) in names.iter().enumerate() {
        slides_apply(&shell, &id, add_slide()).expect("add");
        let pic = rows.iter().find(|p| &p.name == n).expect("row");
        if let Err(e) = slides_add_picture(&shell, &id, i + 1, &pic.id, "") {
            refused = Some((i, e));
            break;
        }
    }
    let (at, err) = refused.expect("the sixth 7 MiB picture passes 40 MiB");
    assert_eq!(at, 5);
    assert_eq!(err.code, "too-much-picture-data");
    assert!(slides_export(&shell, &id).is_ok());
}

#[test]
fn a_deck_whose_safety_copy_failed_cannot_be_closed_quietly() {
    let (_d, _f, shell, project) = setup();
    let (_, opened) = open_new(&shell, &project, "Plan");
    let id = opened.session_id;
    slides_apply(&shell, &id, add_slide()).expect("add");
    assert!(slides_flush_all(&shell).is_empty());
    // A folder where the safety copy belongs makes every write fail, as a full disk would.
    let blocked = with_deck(&shell, &id, |s| {
        let path = journal_path(&s.root, &s.file);
        fs::remove_file(&path).expect("remove");
        fs::create_dir(&path).expect("block");
        s.journal_failed = true;
        Ok(path)
    })
    .expect("mark");
    assert_eq!(slides_flush_all(&shell), vec!["Plan.khslides".to_owned()]);
    let err = slides_close(&shell, &id).expect_err("refused");
    assert_eq!(err.code, "journal-failed");
    assert!(slides_state(&shell, &id).is_ok());
    fs::remove_dir(&blocked).expect("unblock");
    slides_save(&shell, &id).expect("save");
    slides_close(&shell, &id).expect("closes once saved");
}
