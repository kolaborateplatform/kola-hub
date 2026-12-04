use std::fs;

use kh_slides::{Deck, LeftOutKind, Pictures, write_pptx};

use super::tests::*;
use super::*;

fn pptx_in(folder: &std::path::Path, name: &str) -> Vec<u8> {
    let mut deck = Deck::new("Market day");
    deck.slides[0].body = vec!["Welcome".into()];
    let mut bytes = Vec::new();
    write_pptx(&deck, &Pictures::new(), &mut bytes).expect("write");
    fs::write(folder.join(name), &bytes).expect("pptx");
    bytes
}

fn file_id(shell: &Shell, project: &ProjectId, name: &str) -> FileId {
    slides_list_powerpoint(shell, project)
        .expect("list")
        .into_iter()
        .find(|r| r.name == name)
        .expect("listed")
        .id
}

#[test]
fn a_powerpoint_file_becomes_a_new_deck_and_the_original_is_untouched() {
    let (_d, folder, shell, project) = setup();
    let original = pptx_in(folder.path(), "Market.pptx");
    let id = file_id(&shell, &project, "Market.pptx");
    let made = slides_import_pptx(&shell, &project, &id).expect("import");
    assert_eq!(made.file.name, "Market.khslides");
    assert_eq!(made.slides, 1);
    assert_eq!(
        fs::read(folder.path().join("Market.pptx")).expect("read"),
        original
    );
    let opened = slides_open(&shell, &project, &made.file.id).expect("open");
    assert_eq!(opened.state.title, "Market day");
    assert_eq!(opened.state.slides[0].slide.body, ["Welcome"]);
    // A second import never replaces the first.
    let again = slides_import_pptx(&shell, &project, &id).expect("again");
    assert_eq!(again.file.name, "Market 2.khslides");
    assert!(made.left_out.iter().all(|l| l.count > 0));
    assert!(made.left_out.iter().any(|l| l.kind == LeftOutKind::Shapes));
}

#[test]
fn powerpoint_files_are_listed_apart_from_decks() {
    let (_d, folder, shell, project) = setup();
    pptx_in(folder.path(), "b.pptx");
    pptx_in(folder.path(), "A.PPTX");
    fs::write(folder.path().join("old.ppt"), b"x").expect("ppt");
    slides_create(&shell, &project, "Mine").expect("deck");
    let names: Vec<String> = slides_list_powerpoint(&shell, &project)
        .expect("list")
        .into_iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(names, ["A.PPTX", "b.pptx"]);
    assert_eq!(slides_list(&shell, &project).expect("decks").len(), 1);
}

#[test]
fn a_bad_file_gives_a_plain_message_and_leaves_nothing_behind() {
    let (_d, folder, shell, project) = setup();
    fs::write(folder.path().join("fake.pptx"), b"not a zip at all").expect("fake");
    let id = file_id(&shell, &project, "fake.pptx");
    let error = slides_import_pptx(&shell, &project, &id).expect_err("refused");
    assert_eq!(error.code, "pptx-unreadable");
    assert!(error.message.contains("PowerPoint"), "{}", error.message);
    assert!(slides_list(&shell, &project).expect("decks").is_empty());
}

#[test]
fn only_pptx_files_can_be_imported() {
    let (_d, folder, shell, project) = setup();
    let made = slides_create(&shell, &project, "Deck").expect("deck");
    let error = slides_import_pptx(&shell, &project, &made.id).expect_err("refused");
    assert_eq!(error.code, "not-a-powerpoint");
    fs::write(folder.path().join("x.txt"), b"x").expect("txt");
}
