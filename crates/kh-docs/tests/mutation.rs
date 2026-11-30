//! Seeded mutation tests: no Word or Markdown file may make a reader panic or hang.
//! `KH_MUTATIONS=100000 cargo test -p kh-docs --release --test mutation` runs the long pass.
#![allow(clippy::unwrap_used)]
mod common;
#[path = "../../kh-formats/tests/mutate/mod.rs"]
mod mutate;

use std::io::{Cursor, Read};

use kh_docs::{NoPictures, parse_markdown, read_docx_bytes, read_markdown, write_docx};
use mutate::{Rng, mutate, report, run};

const SEED_BASE: u64 = 0xD0C5;

fn docx_seed() -> Vec<u8> {
    let mut out = Vec::new();
    write_docx(&common::sample_document(), &NoPictures, &mut out).unwrap();
    out
}

fn md_seed() -> &'static str {
    "# Title\n\nText with **bold**, *it*, `code` and [a link](https://example.org).\n\n- one\n  - two\n1. a\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\n> quote\n\n```\nfence\n```\n\n![x](p.png)\n<!-- pagebreak -->\n"
}

#[test]
fn docx_zip_byte_mutations_never_panic() {
    let seed = docx_seed();
    report(run("docx-zip", SEED_BASE, &seed, |d| {
        let _ = read_docx_bytes(d.to_vec());
    }));
}

#[test]
fn docx_part_mutations_never_panic() {
    let mut zip = zip::ZipArchive::new(Cursor::new(docx_seed())).unwrap();
    let seed: Vec<(String, Vec<u8>)> = (0..zip.len())
        .map(|i| {
            let mut f = zip.by_index(i).unwrap();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            (f.name().map(|n| n.into_owned()).unwrap_or_default(), data)
        })
        .collect();
    let mut bad = Vec::new();
    for i in 0..mutate::mutations() {
        let mut rng = Rng((SEED_BASE + 1 + i).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut parts = seed.clone();
        let which = rng.below(parts.len());
        let (data, what) = mutate(&parts[which].1, &mut rng);
        let name = parts[which].0.clone();
        parts[which].1 = data;
        let refs: Vec<(&str, &[u8])> = parts
            .iter()
            .map(|(n, d)| (n.as_str(), d.as_slice()))
            .collect();
        let zipped = common::zip_of(&refs);
        let start = std::time::Instant::now();
        if std::panic::catch_unwind(|| {
            let _ = read_docx_bytes(zipped);
        })
        .is_err()
        {
            bad.push(format!("docx-part: PANIC case={i} part={name}: {what}"));
        } else if start.elapsed().as_secs() >= 5 {
            bad.push(format!(
                "docx-part: SLOW {:?} case={i} part={name}: {what}",
                start.elapsed()
            ));
        }
    }
    report(bad);
}

#[test]
fn markdown_mutations_never_panic() {
    report(run("markdown", SEED_BASE + 2, md_seed().as_bytes(), |d| {
        let _ = read_markdown(d);
        let _ = parse_markdown(&String::from_utf8_lossy(d));
    }));
}
