//! Shared test helpers.
#![allow(dead_code, clippy::unwrap_used)]

use kh_annotate::{LabelDef, SetSpec};
use kh_core::{Table, TableBuilder};

pub fn label(key: u8, name: &str) -> LabelDef {
    LabelDef {
        key,
        name: name.into(),
        description: String::new(),
        colour: String::new(),
    }
}

pub fn spec(labeller: &str, multi: bool) -> SetSpec {
    SetSpec {
        name: "Reviews".into(),
        multi,
        notes: "Label the mood.".into(),
        labeller: labeller.into(),
        labels: vec![
            label(1, "Positive"),
            label(2, "Negative"),
            label(3, "Neutral"),
        ],
    }
}

pub fn table(texts: &[&str]) -> Table {
    let mut b = TableBuilder::new(&["id", "comment"]).unwrap();
    for (i, t) in texts.iter().enumerate() {
        b.push_row(&[i.to_string(), (*t).to_owned()]).unwrap();
    }
    b.finish()
}

pub const TEXTS: [&str; 10] = [
    "Great service",
    "Loved it",
    "Terrible, never again",
    "Okay I guess",
    "=1+1 is fine",
    "Not sure",
    "Best day",
    "Awful",
    "Plain",
    "Unseen",
];
