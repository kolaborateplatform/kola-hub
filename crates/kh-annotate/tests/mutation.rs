//! Seeded mutation tests: no pack or labels file may make the importers panic or hang.
//! `KH_MUTATIONS=20000 cargo test -p kh-annotate --release --test mutation` runs the long pass.
#![allow(clippy::unwrap_used)]
#[path = "../../kh-formats/tests/mutate/mod.rs"]
mod mutate;
mod support;

use kh_annotate::Annotator;
use mutate::{report, run};
use support::{TEXTS, spec, table};

fn fresh(dir: &std::path::Path) -> (Annotator, i64) {
    let mut a = Annotator::open(&dir.join("m.sqlite")).unwrap();
    let id = a
        .create_set(&spec("Ana", false), &table(&TEXTS), 1)
        .unwrap()
        .id;
    (a, id)
}

#[test]
fn pack_mutations_never_panic() {
    let dir = tempfile::tempdir().unwrap();
    let (a, id) = fresh(dir.path());
    let mut pack = Vec::new();
    a.make_pack(id, &mut pack).unwrap();
    report(run("pack", 0xAC1, &pack, |d| {
        let _ = a_import(dir.path(), d);
    }));
}

fn a_import(dir: &std::path::Path, data: &[u8]) -> Result<(), ()> {
    let mut a = Annotator::open(&dir.join("import.sqlite")).map_err(|_| ())?;
    a.import_pack(data, "Ben").map(|_| ()).map_err(|_| ())
}

#[test]
fn labels_file_mutations_never_panic() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, id) = fresh(dir.path());
    for key in [1u8, 2, 3] {
        a.label(id, key).unwrap();
    }
    let mut file = Vec::new();
    a.export_labels(id, &mut file).unwrap();
    let sub = dir.path().join("b");
    std::fs::create_dir(&sub).unwrap();
    let (mut b, bid) = fresh(&sub);
    report(run("labels", 0xAC2, &file, |d| {
        let _ = b.load_labels(bid, d);
    }));
}
