//! Seeded mutation helpers: a tiny PRNG, byte mutators and a runner that catches panics and slow calls.
#![allow(dead_code, clippy::unwrap_used)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

const DEFAULT_MUTATIONS: u64 = 400;
const SLOW_CALL: Duration = Duration::from_secs(5);
const MAX_GROWTH: usize = 4096;
const TOKENS: &[&[u8]] = &[
    b"0",
    b"-1",
    b"4294967295",
    b"99999999999999999999",
    b"<",
    b"]]>",
    b"&#0;",
    b"&amp;",
    b"\"",
    b"\r\n",
    b"\0",
    b"/>",
    b"><",
    b"1e999",
    b"A1:XFD1048576",
];

pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
}

pub fn mutations() -> u64 {
    std::env::var("KH_MUTATIONS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_MUTATIONS)
}

/// Applies one to four random edits and says what it did.
pub fn mutate(src: &[u8], rng: &mut Rng) -> (Vec<u8>, String) {
    let mut out = src.to_vec();
    let mut log = Vec::new();
    for _ in 0..=rng.below(4) {
        let len = out.len();
        let at = rng.below(len + 1);
        match rng.below(7) {
            0 if len > 0 => {
                let at = at.min(len - 1);
                let bit = 1u8 << rng.below(8);
                out[at] ^= bit;
                log.push(format!("flip bit {bit:#x} at {at}"));
            }
            1 if len > 0 => {
                let at = at.min(len - 1);
                let n = (1 + rng.below(64)).min(len - at);
                out.drain(at..at + n);
                log.push(format!("delete {n} at {at}"));
            }
            2 => {
                let tok = TOKENS[rng.below(TOKENS.len())];
                out.splice(at..at, tok.iter().copied());
                log.push(format!("insert {:?} at {at}", String::from_utf8_lossy(tok)));
            }
            3 if len > 0 => {
                let at = at.min(len - 1);
                let n = (1 + rng.below(256)).min(len - at);
                let copy = out[at..at + n].to_vec();
                let to = rng.below(out.len() + 1);
                out.splice(to..to, copy);
                log.push(format!("copy {n} from {at} to {to}"));
            }
            4 if len > 0 => {
                let keep = rng.below(len);
                out.truncate(keep);
                log.push(format!("truncate to {keep}"));
            }
            5 if len > 0 => {
                let at = at.min(len - 1);
                let b = rng.next() as u8;
                out[at] = b;
                log.push(format!("set byte {at} to {b:#x}"));
            }
            _ => {
                let n = 1 + rng.below(16);
                let junk: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
                out.splice(at..at, junk);
                log.push(format!("insert {n} random bytes at {at}"));
            }
        }
        out.truncate(src.len() + MAX_GROWTH);
    }
    (out, log.join("; "))
}

/// Runs `count` mutations of `seed_input` through `call`. Returns every panic or slow call.
pub fn run(
    name: &str,
    base_seed: u64,
    seed_input: &[u8],
    mut call: impl FnMut(&[u8]),
) -> Vec<String> {
    let mut bad = Vec::new();
    for i in 0..mutations() {
        let seed = base_seed
            .wrapping_add(i)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            | 1;
        let (data, what) = mutate(seed_input, &mut Rng(seed));
        let start = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| call(&data)));
        let took = start.elapsed();
        if result.is_err() {
            bad.push(format!("{name}: PANIC seed={seed} case={i}: {what}"));
        } else if took > SLOW_CALL {
            bad.push(format!(
                "{name}: SLOW {took:?} seed={seed} case={i}: {what}"
            ));
        }
    }
    bad
}

pub fn report(bad: Vec<String>) {
    assert!(
        bad.is_empty(),
        "{} failures:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
