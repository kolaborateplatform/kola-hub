//! Two labellers with known disagreements: agreement, kappa, decisions, exports, hostile files.
#![allow(clippy::unwrap_used)]
mod support;

use std::io::Read;

use kh_annotate::*;
use support::*;

/// Labeller A's keys by record. 0 means skip.
const A: [u8; 10] = [1, 1, 2, 2, 3, 3, 1, 2, 3, 0];
/// Labeller B's keys. B also labelled record 9, which A skipped.
const B: [u8; 10] = [1, 1, 2, 3, 3, 1, 1, 2, 2, 1];

struct Fixture {
    _dir: tempfile::TempDir,
    a: Annotator,
    set: SetId,
    review: ReviewId,
}

fn run_labeller(an: &mut Annotator, set: SetId, keys: &[u8]) {
    for k in keys {
        if *k == 0 {
            an.skip(set).unwrap();
        } else {
            an.label(set, *k).unwrap();
        }
    }
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let mut a = Annotator::open(&dir.path().join("a.sqlite")).unwrap();
    let set = a
        .create_set(&spec("Ana", false), &table(&TEXTS), 1)
        .unwrap()
        .id;
    // Labeller B works from a pack, on another database.
    let mut pack = Vec::new();
    a.make_pack(set, &mut pack).unwrap();
    let mut b = Annotator::open(&dir.path().join("b.sqlite")).unwrap();
    let b_set = b.import_pack(pack.as_slice(), "Ben").unwrap();
    assert_eq!(
        b.queue(b_set.id).unwrap().progress.labelled,
        0,
        "pack has no labels"
    );
    run_labeller(&mut b, b_set.id, &B);
    let mut file = Vec::new();
    b.export_labels(b_set.id, &mut file).unwrap();

    run_labeller(&mut a, set, &A);
    let report = a.load_labels(set, file.as_slice()).unwrap();
    assert_eq!((report.accepted, report.rejected_count), (10, 0));
    Fixture {
        _dir: dir,
        a,
        set,
        review: report.review_id,
    }
}

#[test]
fn agreement_and_kappa_match_the_hand_count() {
    let f = fixture();
    let g = f.a.agreement(f.review).unwrap();
    assert_eq!((g.compared, g.agreed, g.disagreements), (9, 6, 3));
    assert_eq!((g.only_a, g.only_b), (0, 1));
    assert!((g.percent.unwrap() - 200.0 / 3.0).abs() < 1e-9);
    // Observed 6/9, chance 1/3: kappa is exactly one half.
    assert!((g.kappa.unwrap() - 0.5).abs() < 1e-9);
    assert_eq!(f.a.reviews(f.set).unwrap()[0].labeller, "Ben");
}

#[test]
fn disagreements_are_listed_and_decisions_recorded() {
    let mut f = fixture();
    let page = f.a.disagreements(f.review, 0, 10).unwrap();
    assert_eq!(page.total, 3);
    let seen: Vec<(u32, Vec<u8>, Vec<u8>)> = page
        .items
        .iter()
        .map(|d| (d.index, d.labels_a.clone(), d.labels_b.clone()))
        .collect();
    assert_eq!(
        seen,
        vec![
            (3, vec![2], vec![3]),
            (5, vec![3], vec![1]),
            (8, vec![3], vec![2])
        ]
    );
    assert_eq!(page.items[0].text, "Okay I guess");
    assert!(f.a.disagreements(f.review, 1, 1).unwrap().items[0].index == 5);

    f.a.decide(f.review, 3, Choice::LabellerB, &[], "Chair")
        .unwrap();
    f.a.decide(f.review, 5, Choice::Other, &[2], "Chair")
        .unwrap();
    let d = &f.a.disagreements(f.review, 0, 10).unwrap().items;
    let first = d[0].decision.as_ref().unwrap();
    assert_eq!(
        (first.choice, first.labels.clone()),
        (Choice::LabellerB, vec![3])
    );
    assert_eq!(first.decided_by, "Chair");
    assert_eq!(d[1].decision.as_ref().unwrap().labels, vec![2]);
    assert!(d[2].decision.is_none());
    assert_eq!(f.a.agreement(f.review).unwrap().decided, 2);

    // Records that agree cannot be decided, and the person must be named.
    assert!(
        f.a.decide(f.review, 0, Choice::LabellerA, &[], "Chair")
            .is_err()
    );
    assert!(
        f.a.decide(f.review, 8, Choice::LabellerA, &[], "  ")
            .is_err()
    );
    assert!(
        f.a.decide(f.review, 8, Choice::Other, &[7], "Chair")
            .is_err()
    );
    assert!(
        f.a.decide(f.review, 8, Choice::Other, &[1, 2], "Chair")
            .is_err()
    );
}

fn text_of(f: &Fixture, opts: &ExportOptions, jsonl: bool) -> String {
    let mut out = Vec::new();
    if jsonl {
        f.a.export_jsonl(f.set, opts, &mut out).unwrap();
    } else {
        f.a.export_csv(f.set, opts, &mut out).unwrap();
    }
    String::from_utf8(out).unwrap()
}

#[test]
fn exports_with_decisions_and_labellers() {
    let mut f = fixture();
    f.a.decide(f.review, 3, Choice::LabellerB, &[], "Chair")
        .unwrap();
    let opts = ExportOptions {
        review: Some(f.review),
        keep_labeller: true,
        only_agreed: false,
    };
    let csv = text_of(&f, &opts, false);
    let expected = "record,text,label,labelled_by\n\
1,Great service,Positive,Ana; Ben\n\
2,Loved it,Positive,Ana; Ben\n\
3,\"Terrible, never again\",Negative,Ana; Ben\n\
4,Okay I guess,Neutral,decided by Chair\n\
5,'=1+1 is fine,Neutral,Ana; Ben\n\
6,Not sure,,\n\
7,Best day,Positive,Ana; Ben\n\
8,Awful,Negative,Ana; Ben\n\
9,Plain,,\n\
10,Unseen,Positive,Ben\n";
    assert_eq!(csv, expected);

    let jsonl = text_of(&f, &opts, true);
    let lines: Vec<&str> = jsonl.lines().collect();
    assert_eq!(lines.len(), 10);
    assert_eq!(
        lines[3],
        r#"{"record":4,"text":"Okay I guess","labels":["Neutral"],"labelledBy":["decided by Chair"]}"#
    );
    assert_eq!(
        lines[4],
        r#"{"record":5,"text":"=1+1 is fine","labels":["Neutral"],"labelledBy":["Ana","Ben"]}"#
    );
}

#[test]
fn only_agreed_and_plain_exports() {
    let f = fixture();
    let agreed = ExportOptions {
        review: Some(f.review),
        keep_labeller: false,
        only_agreed: true,
    };
    let csv = text_of(&f, &agreed, false);
    assert_eq!(csv.lines().count(), 7, "header and six agreed records");
    assert!(csv.starts_with("record,text,label\n1,Great service,Positive\n"));
    assert!(!csv.contains("Okay I guess") && !csv.contains("Unseen"));

    // Without a loaded file only the person's own labels are written, one row per record.
    let own = text_of(&f, &ExportOptions::default(), true);
    assert_eq!(own.lines().count(), 10);
    assert_eq!(
        own.lines().nth(9).unwrap(),
        r#"{"record":10,"text":"Unseen","labels":[]}"#
    );
    let mut sink = Vec::new();
    let needs_file = ExportOptions {
        only_agreed: true,
        ..ExportOptions::default()
    };
    assert!(f.a.export_csv(f.set, &needs_file, &mut sink).is_err());
}

#[test]
fn labels_file_hostile_input_is_refused_or_reported() {
    let mut f = fixture();
    let mut file = Vec::new();
    f.a.export_labels(f.set, &mut file).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&file).unwrap();
    let hash0 = json["entries"][0]["hash"].as_str().unwrap().to_owned();
    let hash1 = json["entries"][1]["hash"].as_str().unwrap().to_owned();
    let pack_id = json["packId"].as_str().unwrap();
    let doc = |entries: serde_json::Value| {
        serde_json::to_vec(&serde_json::json!({
            "format": "kola-hub-annotate-labels", "version": 1,
            "packId": pack_id, "labeller": "Eve", "entries": entries
        }))
        .unwrap()
    };
    let bad = doc(serde_json::json!([
        {"index": 0, "hash": hash0, "labels": [1]},
        {"index": 1, "hash": hash0, "labels": [1]},
        {"index": 99, "hash": hash0, "labels": [1]},
        {"index": 2, "hash": hash1, "labels": [9]},
        {"index": 0, "hash": hash0, "labels": [2]},
        {"index": 1, "hash": hash1, "labels": [1, 2]},
        {"index": 1, "hash": hash1, "labels": [2]}
    ]));
    let r = f.a.load_labels(f.set, bad.as_slice()).unwrap();
    assert_eq!(r.accepted, 2);
    let reasons: Vec<RejectReason> = r.rejected.iter().map(|x| x.reason).collect();
    assert_eq!(
        reasons,
        vec![
            RejectReason::HashMismatch,
            RejectReason::OutOfRange,
            RejectReason::HashMismatch,
            RejectReason::Duplicate,
            RejectReason::BadLabels,
        ]
    );

    // Different records, garbage, wrong format and oversize are refused whole.
    let other_pack = serde_json::to_vec(&serde_json::json!({
        "format": "kola-hub-annotate-labels", "version": 1,
        "packId": "00", "labeller": "Eve", "entries": []
    }))
    .unwrap();
    for body in [other_pack.as_slice(), b"not json", b"{}"] {
        assert!(matches!(
            f.a.load_labels(f.set, body),
            Err(AnnotateError::WrongFile(_))
        ));
    }
    let labels = vec![0u8; 300];
    let too_many = serde_json::to_vec(&serde_json::json!({
        "format": "kola-hub-annotate-labels", "version": 1, "packId": "00", "labeller": "Eve",
        "entries": [{ "index": 0, "hash": "00", "labels": labels }]
    }))
    .unwrap();
    let refused = f.a.load_labels(f.set, too_many.as_slice()).unwrap_err();
    assert!(matches!(refused, AnnotateError::TooLarge(_)), "{refused}");
    let huge = std::io::repeat(b' ').take(MAX_LABELS_FILE_BYTES + 1);
    assert!(matches!(
        f.a.load_labels(f.set, huge),
        Err(AnnotateError::TooLarge(_))
    ));
    // A refused file leaves no half loaded review behind.
    assert_eq!(f.a.reviews(f.set).unwrap().len(), 2);
}

#[test]
fn damaged_or_foreign_packs_are_refused() {
    let f = fixture();
    let mut pack = Vec::new();
    f.a.make_pack(f.set, &mut pack).unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&pack).unwrap();
    json["records"][0]["text"] = "changed".into();
    let tampered = serde_json::to_vec(&json).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut b = Annotator::open(&dir.path().join("b.sqlite")).unwrap();
    assert!(matches!(
        b.import_pack(tampered.as_slice(), "Ben"),
        Err(AnnotateError::WrongFile(_))
    ));
    assert!(b.import_pack(&b"[]"[..], "Ben").is_err());
    assert!(b.sets().unwrap().is_empty());
}

#[test]
fn a_pack_with_too_many_records_is_refused_early() {
    let records = vec![r#"{"text":""}"#; MAX_RECORDS + 1].join(",");
    let pack = format!(
        r#"{{"format":"kola-hub-annotate-pack","version":1,"packId":"x","name":"n","labels":[],"records":[{records}]}}"#
    );
    let dir = tempfile::tempdir().unwrap();
    let mut b = Annotator::open(&dir.path().join("b.sqlite")).unwrap();
    assert!(matches!(
        b.import_pack(pack.as_bytes(), "Ben"),
        Err(AnnotateError::TooLarge(_))
    ));
}

#[test]
fn a_pack_with_a_flood_of_labels_is_refused_early() {
    let one = r#"{"key":1,"name":"a","description":"","colour":""}"#;
    let labels = vec![one; 5_000].join(",");
    let pack = format!(
        r#"{{"format":"kola-hub-annotate-pack","version":1,"packId":"x","name":"n","labels":[{labels}],"records":[]}}"#
    );
    let dir = tempfile::tempdir().unwrap();
    let mut b = Annotator::open(&dir.path().join("b.sqlite")).unwrap();
    assert!(matches!(
        b.import_pack(pack.as_bytes(), "Ben"),
        Err(AnnotateError::TooLarge(_))
    ));
}
