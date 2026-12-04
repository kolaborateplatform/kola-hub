//! Opens real `.pptx` files made by PowerPoint or other programs, when a maintainer points at a folder.
//! Run: `KH_PPTX_DIR=/some/folder cargo test -p kh-slides --test real_files -- --ignored --nocapture`
//! It prints only counts, never names or text, and writes nothing.

use std::fs;

use kh_slides::read_pptx;

#[test]
#[ignore = "needs KH_PPTX_DIR, a folder of real .pptx files"]
fn real_decks_open_or_are_refused_in_plain_words() {
    let Ok(dir) = std::env::var("KH_PPTX_DIR") else {
        return;
    };
    let mut seen = 0;
    for entry in fs::read_dir(dir).expect("folder").flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("pptx"))
        {
            continue;
        }
        seen += 1;
        let file = fs::File::open(&path).expect("open");
        match read_pptx(file) {
            Ok(got) => {
                got.deck.check().expect("a deck that opens is valid");
                let kinds: Vec<String> = got
                    .left_out
                    .iter()
                    .map(|l| format!("{:?}={}", l.kind, l.count))
                    .collect();
                let lines: usize = got
                    .deck
                    .slides
                    .iter()
                    .map(|s| s.body.len() + s.right.len())
                    .sum();
                println!(
                    "file {seen}: {} slides, {lines} lines, left out: {}",
                    got.deck.slides.len(),
                    kinds.join(" ")
                );
            }
            Err(e) => println!("file {seen}: refused: {e}"),
        }
    }
    println!("{seen} files tried");
}
