//! Seeded mutation tests: no deck file may make the reader panic or hang.
//! `KH_MUTATIONS=100000 cargo test -p kh-slides --release --test mutation` runs the long pass.
#![allow(clippy::unwrap_used)]
#[path = "../../kh-formats/tests/mutate/mod.rs"]
mod mutate;

use kh_slides::{Deck, Layout, Slide};
use mutate::{report, run};

#[test]
fn deck_json_mutations_never_panic() {
    let mut deck = Deck::new("Mutation deck");
    for id in 1..=3 {
        let mut s = Slide::new(id, Layout::Title);
        s.title = format!("Slide {id}");
        deck.slides.push(s);
    }
    let mut seed = Vec::new();
    deck.to_json(&mut seed).unwrap();
    report(run("deck-json", 0x51D3, &seed, |d| {
        if let Ok(deck) = Deck::from_json(d) {
            let _ = deck.check();
        }
    }));
}
