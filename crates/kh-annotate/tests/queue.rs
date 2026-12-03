//! Queue behaviour, set rules, reopening and time per label.
#![allow(clippy::unwrap_used)]
mod support;

use std::time::Instant;

use kh_annotate::*;
use support::*;

fn open(multi: bool) -> (tempfile::TempDir, Annotator, SetId) {
    let dir = tempfile::tempdir().unwrap();
    let mut a = Annotator::open(&dir.path().join("p.sqlite")).unwrap();
    let id = a
        .create_set(&spec("Ana", multi), &table(&TEXTS), 1)
        .unwrap()
        .id;
    (dir, a, id)
}

#[test]
fn label_advances_and_undo_goes_back() {
    let (_d, mut a, id) = open(false);
    let v = a.label(id, 2).unwrap();
    assert_eq!(v.progress.cursor, 1);
    assert_eq!(v.progress.labelled, 1);
    assert_eq!(v.current.unwrap().text, "Loved it");
    assert_eq!(v.recent[0].labels, vec![2]);
    let v = a.undo(id).unwrap();
    assert_eq!((v.progress.cursor, v.progress.labelled), (0, 0));
    assert!(!v.can_undo);
    assert_eq!(
        a.undo(id).unwrap().progress.cursor,
        0,
        "nothing to undo is not an error"
    );
}

#[test]
fn redo_replays_undone_actions_and_clears_on_new_action_or_edit() {
    let (dir, mut a, id) = open(false);
    assert!(!a.queue(id).unwrap().can_redo);
    assert_eq!(
        a.redo(id).unwrap().progress.cursor,
        0,
        "nothing to redo is not an error"
    );

    a.label(id, 1).unwrap();
    a.skip(id).unwrap();
    let v = a.toggle_flag(id).unwrap();
    assert_eq!(
        (
            v.progress.labelled,
            v.progress.skipped,
            v.progress.flagged,
            v.progress.cursor
        ),
        (1, 1, 1, 2)
    );
    assert!(!v.can_redo);

    // Undo all three actions.
    let v = a.undo(id).unwrap();
    assert_eq!((v.progress.flagged, v.progress.cursor), (0, 2));
    assert!(v.can_redo);
    let v = a.undo(id).unwrap();
    assert_eq!((v.progress.skipped, v.progress.cursor), (0, 1));
    let v = a.undo(id).unwrap();
    assert_eq!((v.progress.labelled, v.progress.cursor), (0, 0));
    assert!(!v.can_undo && v.can_redo);

    // Redo survives closing and reopening the database.
    drop(a);
    let mut a = Annotator::open(&dir.path().join("p.sqlite")).unwrap();
    let v = a.redo(id).unwrap();
    assert_eq!((v.progress.labelled, v.progress.cursor), (1, 1));
    assert!(v.can_undo && v.can_redo);
    let v = a.redo(id).unwrap();
    assert_eq!((v.progress.skipped, v.progress.cursor), (1, 2));
    let v = a.redo(id).unwrap();
    assert_eq!((v.progress.flagged, v.progress.cursor), (1, 2));
    assert!(v.current.unwrap().flagged);
    assert!(!v.can_redo);

    // A new action after undo clears the redo stack.
    a.undo(id).unwrap();
    assert!(a.queue(id).unwrap().can_redo);
    let v = a.label(id, 2).unwrap();
    assert!(!v.can_redo);

    // Editing the set after undo also clears redo so removed labels cannot come back.
    a.undo(id).unwrap();
    assert!(a.queue(id).unwrap().can_redo);
    a.update_set(id, &spec("Ana", false)).unwrap();
    assert!(!a.queue(id).unwrap().can_redo);
}

#[test]
fn delete_set_removes_all_its_rows_and_leaves_other_sets() {
    let (_d, mut a, first) = open(false);
    let second = a
        .create_set(&spec("Ben", false), &table(&TEXTS), 1)
        .unwrap()
        .id;
    a.label(first, 1).unwrap();
    a.undo(first).unwrap();
    a.label(second, 2).unwrap();

    a.delete_set(first).unwrap();
    assert!(matches!(a.queue(first), Err(AnnotateError::NotFound(_))));
    assert!(matches!(
        a.delete_set(first),
        Err(AnnotateError::NotFound(_))
    ));

    // Cascading delete leaves no orphan rows for the deleted set.
    for tbl in [
        "annotate_label_defs",
        "annotate_records",
        "annotate_state",
        "annotate_events",
        "annotate_redo",
        "annotate_reviews",
    ] {
        let left: i64 = a
            .raw()
            .query_row(
                &format!("SELECT COUNT(*) FROM {tbl} WHERE set_id=?1"),
                [first],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0, "{tbl} still has rows for deleted set");
    }

    // The other set and its labels are untouched.
    assert_eq!(a.sets().unwrap().len(), 1);
    assert_eq!(a.queue(second).unwrap().progress.labelled, 1);
}

#[test]
fn skip_flag_move_and_done() {
    let (_d, mut a, id) = open(false);
    let v = a.skip(id).unwrap();
    assert_eq!((v.progress.skipped, v.progress.cursor), (1, 1));
    let v = a.toggle_flag(id).unwrap();
    assert_eq!((v.progress.flagged, v.progress.cursor), (1, 1));
    assert!(v.current.unwrap().flagged);
    assert_eq!(a.move_by(id, -5).unwrap().progress.cursor, 0);
    assert_eq!(a.move_to(id, 4_000).unwrap().progress.cursor, 9);
    // Relabelling a skipped record clears the skip.
    a.move_to(id, 0).unwrap();
    let v = a.label(id, 1).unwrap();
    assert_eq!((v.progress.skipped, v.progress.labelled), (0, 1));
    for _ in 1..10 {
        a.label(id, 3).unwrap();
    }
    let v = a.queue(id).unwrap();
    assert!(v.progress.done);
    assert_eq!(v.progress.cursor, 9, "stays on the last record");
    assert!(a.label(id, 7).is_err(), "key not in the set");
}

#[test]
fn multi_label_toggles_without_advancing() {
    let (_d, mut a, id) = open(true);
    a.label(id, 3).unwrap();
    let v = a.label(id, 1).unwrap();
    assert_eq!(v.progress.cursor, 0);
    assert_eq!(v.current.unwrap().labels, vec![1, 3]);
    let v = a.label(id, 3).unwrap();
    assert_eq!(v.current.unwrap().labels, vec![1]);
    // A used label cannot be removed, nor the set made single-label while a record holds two.
    let mut s = spec("Ana", true);
    s.labels.remove(0);
    assert!(a.update_set(id, &s).is_err());
    a.label(id, 3).unwrap();
    assert!(a.update_set(id, &spec("Ana", false)).is_err());
    // Keys 1 and 3 are in use: their meaning is fixed, whatever way it is changed.
    let mut renamed = spec("Ana", true);
    renamed.labels[0].name = "Good".into();
    assert!(
        a.update_set(id, &renamed).is_err(),
        "new name for a used key"
    );
    let mut swapped = spec("Ana", true);
    swapped.labels[0].key = 4;
    swapped.labels[2].key = 1;
    swapped.labels[2].name = "Neutral".into();
    assert!(a.update_set(id, &swapped).is_err(), "key moved or reused");
    // Case, description and colour of a used label, and anything about an unused one, may change.
    let mut ok = spec("Ana", true);
    ok.labels[0].name = " positive ".into();
    ok.labels[0].colour = "#00aa00".into();
    ok.labels[1].name = "Bad".into();
    let info = a.update_set(id, &ok).unwrap();
    assert_eq!(info.spec.labels[0].colour, "#00aa00");
    assert_eq!(info.spec.labels[1].name, "Bad");
}

#[test]
fn set_rules_and_limits() {
    let (_d, mut a, _) = open(false);
    let t = table(&TEXTS);
    let mut s = spec("Ana", false);
    s.labels.push(label(1, "Dup"));
    assert!(a.create_set(&s, &t, 1).is_err());
    let mut s = spec("Ana", false);
    s.labels[0].colour = "purple".into();
    assert!(a.create_set(&s, &t, 1).is_err());
    assert!(a.create_set(&spec(" ", false), &t, 1).is_err());
    assert!(a.create_set(&spec("Ana", false), &t, 5).is_err());
    let big = "x".repeat(MAX_RECORD_BYTES + 1);
    let huge = table(&[big.as_str()]);
    assert!(matches!(
        a.create_set(&spec("Ana", false), &huge, 1),
        Err(AnnotateError::TooLarge(_))
    ));
    assert!(matches!(a.queue(999), Err(AnnotateError::NotFound(_))));
}

#[test]
fn reopening_keeps_everything_and_refuses_newer_databases() {
    let (d, mut a, id) = open(false);
    a.label(id, 1).unwrap();
    a.label(id, 2).unwrap();
    drop(a);
    let path = d.path().join("p.sqlite");
    let a = Annotator::open(&path).unwrap();
    let v = a.queue(id).unwrap();
    assert_eq!((v.progress.labelled, v.progress.cursor), (2, 2));
    drop(a);
    let c = rusqlite::Connection::open(&path).unwrap();
    c.execute(
        "UPDATE annotate_meta SET value='99' WHERE key='schema_version'",
        [],
    )
    .unwrap();
    drop(c);
    assert!(matches!(
        Annotator::open(&path),
        Err(AnnotateError::NewerVersion)
    ));
}

#[test]
fn database_uses_wal_and_full_sync() {
    let (d, a, _) = open(false);
    drop(a);
    let a = Annotator::open(&d.path().join("p.sqlite")).unwrap();
    let mode: String = a
        .raw()
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    let sync: i64 = a
        .raw()
        .query_row("PRAGMA synchronous", [], |r| r.get(0))
        .unwrap();
    assert_eq!((mode.as_str(), sync), ("wal", 2));
}

#[test]
fn time_per_label_is_inside_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = Annotator::open(&dir.path().join("p.sqlite")).unwrap();
    let texts: Vec<String> = (0..2_000).map(|i| format!("Record number {i}")).collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let id = a
        .create_set(&spec("Ana", false), &table(&refs), 1)
        .unwrap()
        .id;
    let start = Instant::now();
    for i in 0..1_000u32 {
        a.label(id, (i % 3) as u8 + 1).unwrap();
    }
    let per_label_ms = start.elapsed().as_secs_f64() * 1000.0 / 1000.0;
    eprintln!(
        "time per label: {per_label_ms:.3} ms (mean of 1000, WAL + synchronous=FULL, two thousand records)"
    );
    assert!(per_label_ms < 30.0, "budget is 30 ms per label");
}
