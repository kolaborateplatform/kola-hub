//! Writes a sample deck a maintainer can open in PowerPoint, Keynote or LibreOffice.
//! Run: `KH_SAMPLE_DIR=/some/folder cargo test -p kh-slides --test sample -- --ignored`

use std::fs;
use std::path::PathBuf;

use kh_slides::{Deck, Editor, Layout, Picture, PictureRef, Pictures, Slide, write_pptx};

const PICTURE_ID: &str = "sample-picture";
const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (!(crc & 1)).wrapping_add(1);
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in bytes {
        a = (a + u32::from(x)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// A real, viewable PNG: a green gradient, stored without compression.
fn gradient_png() -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..HEIGHT {
        raw.push(0);
        for x in 0..WIDTH {
            raw.extend_from_slice(&[
                (30 + y * 60 / HEIGHT) as u8,
                (110 + x * 100 / WIDTH) as u8,
                (60 + y * 40 / HEIGHT) as u8,
            ]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65_535).peekable();
    while let Some(block) = blocks.next() {
        z.push(u8::from(blocks.peek().is_none()));
        z.extend_from_slice(&(block.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        z.extend_from_slice(block);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut header = Vec::new();
    header.extend_from_slice(&WIDTH.to_be_bytes());
    header.extend_from_slice(&HEIGHT.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &z);
    chunk(&mut png, b"IEND", &[]);
    png
}

fn lines(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn sample_deck() -> Deck {
    let mut deck = Deck::new("Market day plan");
    deck.slides[0].body = lines(&["A sample made by Kola Hub"]);
    deck.slides[0].notes = "Say hello.\nThen start.".to_owned();
    let mut bullets = Slide::new(2, Layout::Bullets);
    bullets.title = "What we will do".to_owned();
    bullets.body = lines(&["Count the stock", "Set the prices", "Open at eight"]);
    let mut columns = Slide::new(3, Layout::TwoColumns);
    columns.title = "Before and after".to_owned();
    columns.body = lines(&["Paper lists", "Lost sheets"]);
    columns.right = lines(&["One shared table", "Nothing lost"]);
    let mut table = Slide::new(4, Layout::Table);
    table.title = "Prices this week".to_owned();
    table.table = vec![
        lines(&["Item", "Price", "Stock"]),
        lines(&["Maize flour", "3,500", "40"]),
        lines(&["Beans", "5,000", "25"]),
    ];
    let mut picture = Slide::new(5, Layout::Picture);
    picture.title = "The stall".to_owned();
    picture.picture = Some(PictureRef {
        id: PICTURE_ID.to_owned(),
        alt: "A green gradient standing in for a photo".to_owned(),
    });
    deck.slides.extend([bullets, columns, table, picture]);
    deck
}

#[test]
#[ignore = "writes a file for a person to open; set KH_SAMPLE_DIR"]
fn writes_a_sample_deck_with_every_layout_and_a_picture() {
    let folder = PathBuf::from(std::env::var_os("KH_SAMPLE_DIR").expect("set KH_SAMPLE_DIR"));
    fs::create_dir_all(&folder).expect("folder");
    let editor = Editor::new(sample_deck()).expect("deck");
    let mut pictures = Pictures::new();
    pictures.insert(
        PICTURE_ID.to_owned(),
        Picture::new(gradient_png()).expect("picture"),
    );
    let mut file = Vec::new();
    let report = write_pptx(editor.deck(), &pictures, &mut file).expect("write");
    assert_eq!((report.slides, report.pictures_placed), (5, 1));
    fs::write(folder.join("kola-hub-sample.pptx"), file).expect("save");
}
