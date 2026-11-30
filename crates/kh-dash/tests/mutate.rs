//! Damaged dashboard files: flipped, cut and repeated bytes must give an error or a valid dashboard,
//! never a panic. The mutator is seeded, so a failure repeats.
#![allow(missing_docs)]

use kh_dash::*;

const ROUNDS: usize = 3000;

/// A small xorshift generator, so the test needs no extra crate.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n.max(1) as u64).unwrap_or(0)
    }
}

fn sample() -> Vec<u8> {
    let mut dashboard = Dashboard::new("Sales");
    dashboard.tiles.push(Tile {
        title: "Total".into(),
        aggregate: Aggregate::Sum,
        column: Some("amount".into()),
    });
    let mut bytes = Vec::new();
    save_definition(&dashboard, &mut bytes).expect("save");
    bytes
}

fn mutated(original: &[u8], rng: &mut Seeded) -> Vec<u8> {
    let mut bytes = original.to_vec();
    for _ in 0..=rng.below(4) {
        if bytes.is_empty() {
            break;
        }
        let at = rng.below(bytes.len());
        match rng.below(4) {
            0 => bytes[at] ^= 1 << rng.below(8),
            1 => bytes.truncate(at),
            2 => bytes.insert(at, rng.next().to_le_bytes()[0]),
            _ => {
                bytes.remove(at);
            }
        }
    }
    bytes
}

#[test]
fn a_damaged_definition_is_refused_or_valid_and_never_panics() {
    let original = sample();
    load_definition(original.as_slice()).expect("the sample loads");
    let mut rng = Seeded(0x9E37_79B9_7F4A_7C15);
    for _ in 0..ROUNDS {
        let bytes = mutated(&original, &mut rng);
        if let Ok(dashboard) = load_definition(bytes.as_slice()) {
            assert!(dashboard.validate().is_ok());
        }
    }
}
