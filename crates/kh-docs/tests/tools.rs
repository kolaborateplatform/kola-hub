//! Outline, word count, find and replace.
#![allow(clippy::unwrap_used)]

use kh_docs::{
    FindOptions, find_all, outline, parse_markdown, replace_all, replace_one, to_markdown,
    word_count,
};

const SAMPLE: &str = "# Plan\n\nThe cat sat. The Cat ran.\n\n## Notes\n\n- a cat\n- **cat**nip\n\n| Pet | Note |\n| --- | --- |\n| cat | fed |\n";

#[test]
fn outline_lists_headings() {
    let doc = parse_markdown(SAMPLE).unwrap();
    let o = outline(&doc);
    assert_eq!(o.len(), 2);
    assert_eq!((o[0].level, o[0].text.as_str(), o[0].block), (1, "Plan", 0));
    assert_eq!((o[1].level, o[1].text.as_str()), (2, "Notes"));
}

#[test]
fn word_count_counts_words_across_styles() {
    let doc =
        parse_markdown("One **two** thr**ee** - four.\n\n| a b | c |\n| --- | --- |\n| d | |\n")
            .unwrap();
    // "One", "two", "three", "four.", then table words a b c d; the lone dash is not a word.
    assert_eq!(word_count(&doc), 8);
    assert_eq!(word_count(&parse_markdown("").unwrap()), 0);
}

#[test]
fn find_ignores_case_by_default() {
    let doc = parse_markdown(SAMPLE).unwrap();
    assert_eq!(find_all(&doc, "cat", FindOptions::default()).len(), 5);
    assert_eq!(
        find_all(
            &doc,
            "cat",
            FindOptions {
                match_case: true,
                ..Default::default()
            }
        )
        .len(),
        4
    );
    assert_eq!(
        find_all(
            &doc,
            "cat",
            FindOptions {
                whole_word: true,
                ..Default::default()
            }
        )
        .len(),
        4
    );
    assert!(find_all(&doc, "", FindOptions::default()).is_empty());
}

#[test]
fn replace_all_and_one() {
    let mut doc = parse_markdown(SAMPLE).unwrap();
    let n = replace_all(
        &mut doc,
        "cat",
        "dog",
        FindOptions {
            whole_word: true,
            ..Default::default()
        },
    );
    assert_eq!(n, 4);
    assert!(to_markdown(&doc).contains("The dog sat. The dog ran."));
    assert!(to_markdown(&doc).contains("**cat**nip"));

    let mut doc = parse_markdown("x x x\n").unwrap();
    assert!(replace_one(&mut doc, "x", "y", FindOptions::default(), 1));
    assert_eq!(to_markdown(&doc), "x y x\n");
    assert!(!replace_one(&mut doc, "x", "y", FindOptions::default(), 9));
}

#[test]
fn replace_can_empty_a_block_and_keeps_the_document_valid() {
    let mut doc = parse_markdown("gone\n\nkept\n").unwrap();
    replace_all(&mut doc, "gone", "", FindOptions::default());
    assert_eq!(to_markdown(&doc), "kept\n");
}

#[test]
fn unicode_case_folding_does_not_shift_offsets() {
    let mut doc = parse_markdown("İstanbul istanbul\n").unwrap();
    replace_all(&mut doc, "istanbul", "X", FindOptions::default());
    assert!(to_markdown(&doc).ends_with("X\n"));
}
