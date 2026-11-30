//! The steps that change columns and rows, through the service: undo, redo, saved lists, limits.

use std::fs;

use kh_clean::{CaseStyle, RowTest};
use kh_store::{FileId, ProjectId};

use super::*;
use crate::projects::{files_list, tests::shell_with_project};

const SOURCE: &str = "place,amount\nGulu; North,5\nMbale,500\nGulu; North,\n";

fn setup() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    Shell,
    ProjectId,
    FileId,
) {
    let (data, folder, shell, view) = shell_with_project();
    fs::write(folder.path().join("trade.csv"), SOURCE).expect("csv");
    let file = files_list(&shell, &view.id).expect("files")[0].id.clone();
    (data, folder, shell, view.id, file)
}

#[test]
fn new_steps_run_undo_redo_save_and_come_back() {
    let (_data, folder, shell, project, file) = setup();
    let id = clean_open(&shell, &project, &file)
        .expect("open")
        .session_id;
    let split = Step::SplitColumn {
        column: "place".into(),
        separator: ";".into(),
        parts: 2,
    };
    let state = clean_add_step(&shell, &id, split).expect("split");
    assert_eq!(state.columns, ["place", "place 1", "place 2", "amount"]);
    clean_add_step(
        &shell,
        &id,
        Step::KeepRows {
            column: "amount".into(),
            test: RowTest::NumberRange {
                min: "".into(),
                max: "100".into(),
            },
        },
    )
    .expect("keep");
    clean_add_step(
        &shell,
        &id,
        Step::ChangeCase {
            column: "place 2".into(),
            style: CaseStyle::Upper,
        },
    )
    .expect("case");
    let state = clean_state(&shell, &id).expect("state");
    assert_eq!(state.row_count, 1);
    // A typed fix lands on the right source row after rows were kept out.
    let fixed = clean_fix_cell(&shell, &id, 0, 3, "7").expect("fix");
    assert_eq!(fixed.row_count, 1);
    assert_eq!(
        fixed
            .steps
            .last()
            .map(|e| matches!(&e.step, Step::SetCell { source_row: 0, .. })),
        Some(true)
    );
    assert!(clean_undo(&shell, &id).expect("undo").can_redo);
    assert!(clean_undo(&shell, &id).expect("undo").steps.len() == 2);
    assert_eq!(clean_redo(&shell, &id).expect("redo").steps.len(), 3);
    let saved = clean_save(&shell, &id).expect("save");
    let text = fs::read_to_string(folder.path().join(&saved.file.name)).expect("saved");
    assert!(text.contains("Gulu; North,Gulu,NORTH,5"), "{text}");
    let again = clean_open(&shell, &project, &file).expect("reopen");
    assert_eq!(again.state.steps.len(), 3);
}

#[test]
fn a_step_asking_for_too_much_is_refused_in_plain_words() {
    let (_data, _folder, shell, project, file) = setup();
    let id = clean_open(&shell, &project, &file)
        .expect("open")
        .session_id;
    for step in [
        Step::SplitColumn {
            column: "place".into(),
            separator: ";".into(),
            parts: 500,
        },
        Step::FindReplace {
            column: "place".into(),
            find: String::new(),
            replace: "x".into(),
            match_case: true,
        },
        Step::FlagOutsideRange {
            column: "amount".into(),
            min: "high".into(),
            max: String::new(),
        },
    ] {
        let error = clean_add_step(&shell, &id, step.clone()).expect_err("refused");
        assert_eq!(error.code, "bad-step");
        assert!(clean_preview(&shell, &id, &step, 0, 10).is_err());
    }
    assert!(clean_state(&shell, &id).expect("state").steps.is_empty());
}

#[test]
fn a_flagged_number_shows_in_the_list_for_a_person() {
    let (_data, _folder, shell, project, file) = setup();
    let id = clean_open(&shell, &project, &file)
        .expect("open")
        .session_id;
    let state = clean_add_step(
        &shell,
        &id,
        Step::FlagOutsideRange {
            column: "amount".into(),
            min: "0".into(),
            max: "100".into(),
        },
    )
    .expect("flag");
    assert_eq!(state.needs_person.len(), 1);
    assert_eq!(state.needs_person[0].value, "500");
}
