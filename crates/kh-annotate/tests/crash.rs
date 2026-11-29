//! Kills a labelling process again and again and checks that no confirmed label is lost.
//!
//! The "child" is this same test binary run with `KH_ANNOTATE_CHILD_DB` set. It prints `ok <index>
//! <key>` after each call to `label` returns, which is the moment the app would show "saved".
#![allow(clippy::unwrap_used)]
mod support;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use kh_annotate::*;
use support::*;

const CHILD_DB: &str = "KH_ANNOTATE_CHILD_DB";
const RECORDS: usize = 3_000;
const ROUNDS: usize = 12;
const LABELS_BEFORE_KILL: usize = 25;

fn key_for(index: u32) -> u8 {
    (index % 3) as u8 + 1
}

/// Runs only when the parent started it as a child.
#[test]
fn child_worker() {
    let Ok(path) = std::env::var(CHILD_DB) else {
        return;
    };
    let mut a = Annotator::open(Path::new(&path)).unwrap();
    let id = a.sets().unwrap()[0].id;
    loop {
        let v = a.queue(id).unwrap();
        let index = v.progress.cursor;
        if v.progress.done || v.current.is_none() {
            break;
        }
        let key = key_for(index);
        a.label(id, key).unwrap();
        println!("ok {index} {key}");
    }
}

#[test]
fn killing_the_process_loses_no_confirmed_label() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("p.sqlite");
    let texts: Vec<String> = (0..RECORDS).map(|i| format!("Record {i}")).collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let id = {
        let mut a = Annotator::open(&db).unwrap();
        a.create_set(&spec("Ana", false), &table(&refs), 1)
            .unwrap()
            .id
    };
    let exe = std::env::current_exe().unwrap();
    let mut confirmed: Vec<(u32, u8)> = Vec::new();
    for round in 0..ROUNDS {
        let mut child = Command::new(&exe)
            .args(["--exact", "child_worker", "--nocapture", "--test-threads=1"])
            .env(CHILD_DB, &db)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        let mut seen = 0;
        for line in BufReader::new(out).lines() {
            let line = line.unwrap();
            let mut p = line.split(' ');
            if p.next() == Some("ok") {
                let index: u32 = p.next().unwrap().parse().unwrap();
                let key: u8 = p.next().unwrap().parse().unwrap();
                confirmed.push((index, key));
                seen += 1;
                // Vary the kill point a little so it lands at different moments of a write.
                if seen >= LABELS_BEFORE_KILL + round {
                    break;
                }
            }
        }
        child.kill().unwrap();
        child.wait().unwrap();

        let a = Annotator::open(&db).unwrap();
        for (index, key) in &confirmed {
            let w = a.records_window(id, *index, 1).unwrap();
            assert_eq!(
                w[0].labels,
                vec![*key],
                "round {round}: record {index} lost its label"
            );
        }
        // The queue is consistent: labelled count covers everything confirmed.
        let v = a.queue(id).unwrap();
        assert!(v.progress.labelled as usize >= confirmed.len());
    }
    assert!(confirmed.len() >= ROUNDS * LABELS_BEFORE_KILL);
}
