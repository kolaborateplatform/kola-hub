use super::*;

/// A hand made header: start, one frame header with `channels` channels, end. Not a picture, but all
/// the writer reads.
fn jpeg(width: u16, height: u16, channels: u8) -> Vec<u8> {
    let length = 8 + 3 * u16::from(channels);
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xC0];
    bytes.extend(length.to_be_bytes());
    bytes.push(8);
    bytes.extend(height.to_be_bytes());
    bytes.extend(width.to_be_bytes());
    bytes.push(channels);
    for id in 0..channels {
        bytes.extend([id + 1, 0x11, 0]);
    }
    bytes.extend([0xFF, 0xD9]);
    bytes
}

fn pdf(width: i32, height: i32, pages: usize) -> Vec<u8> {
    let mut writer = PdfWriter::new(Vec::new(), width, height).expect("start");
    for _ in 0..pages {
        writer.add_page(&jpeg(30, 20, 3)).expect("page");
    }
    writer.finish().expect("finish")
}

fn text(bytes: &[u8]) -> String {
    // One character per byte, so offsets into the text are offsets into the file.
    bytes
        .iter()
        .map(|b| if b.is_ascii() { char::from(*b) } else { '?' })
        .collect()
}

#[test]
fn header_gives_the_size() {
    assert_eq!(jpeg_size(&jpeg(30, 20, 3)).expect("size"), (30, 20));
}

#[test]
fn refuses_pictures_that_are_not_usable() {
    assert!(jpeg_size(&[]).is_err());
    assert!(jpeg_size(b"\x89PNG\r\n\x1a\n").is_err());
    assert!(jpeg_size(&jpeg(30, 20, 1)).is_err(), "grey");
    assert!(jpeg_size(&jpeg(30, 20, 4)).is_err(), "four channels");
    assert!(jpeg_size(&jpeg(0, 20, 3)).is_err(), "no width");
    let mut cut = jpeg(30, 20, 3);
    cut.truncate(cut.len() - 2);
    assert!(jpeg_size(&cut).is_err(), "no end");
    let mut long = jpeg(30, 20, 3);
    long[5] = 0xFF;
    long[4] = 0xFF;
    assert!(jpeg_size(&long).is_err(), "segment past the end");
    let mut lossless = jpeg(30, 20, 3);
    lossless[3] = 0xC3;
    assert!(jpeg_size(&lossless).is_err(), "lossless");
    let mut twelve = jpeg(30, 20, 3);
    twelve[6] = 12;
    assert!(jpeg_size(&twelve).is_err(), "12 bits");
}

#[test]
fn every_header_cut_short_is_refused_without_a_panic() {
    let whole = jpeg(30, 20, 3);
    for cut in 0..whole.len() {
        let mut part = whole[..cut].to_vec();
        part.extend([0xFF, 0xD9]);
        let _ = jpeg_size(&part);
    }
}

#[test]
fn limits_are_enforced() {
    assert!(jpeg_size(&jpeg(8_000, 5_000, 3)).is_ok());
    assert!(jpeg_size(&jpeg(8_001, 10, 3)).is_err(), "side");
    assert!(jpeg_size(&jpeg(8_000, 5_001, 3)).is_err(), "pixels");
    let mut big = jpeg(30, 20, 3);
    big.resize(MAX_JPEG_BYTES + 1, 0);
    assert!(jpeg_size(&big).is_err(), "bytes");
}

#[test]
fn page_counts_are_enforced() {
    let writer = PdfWriter::new(Vec::new(), 2100, 2970).expect("start");
    assert!(writer.finish().is_err(), "no pages");
    let mut writer = PdfWriter::new(Vec::new(), 2100, 2970).expect("start");
    for _ in 0..MAX_PDF_PAGES {
        writer.add_page(&jpeg(3, 2, 3)).expect("page");
    }
    assert_eq!(writer.pages(), MAX_PDF_PAGES);
    assert!(writer.add_page(&jpeg(3, 2, 3)).is_err(), "one too many");
    assert!(writer.finish().is_ok());
}

#[test]
fn page_size_must_be_sensible() {
    assert!(PdfWriter::new(Vec::new(), 0, 100).is_err());
    assert!(PdfWriter::new(Vec::new(), 100, 10_001).is_err());
}

#[test]
fn media_box_is_the_exact_paper_size() {
    let sideways = text(&pdf(2970, 2100, 1));
    assert!(sideways.contains("/MediaBox [0 0 841.89 595.28]"));
    let square = text(&pdf(2000, 2000, 1));
    assert!(square.contains("/MediaBox [0 0 566.93 566.93]"));
    let upright = text(&pdf(2100, 2970, 1));
    assert!(upright.contains("/MediaBox [0 0 595.28 841.89]"));
    assert!(upright.contains("q 595.28 0 0 841.89 0 0 cm /Im0 Do Q"));
}

#[test]
fn cross_reference_offsets_point_at_their_objects() {
    let bytes = pdf(2970, 2100, 3);
    let all = text(&bytes);
    let start: usize = all
        .rsplit("startxref\n")
        .next()
        .and_then(|rest| rest.lines().next())
        .and_then(|n| n.parse().ok())
        .expect("startxref");
    assert!(all[start..].starts_with("xref\n0 "));
    let head: Vec<&str> = all[start..].lines().take(2).collect();
    let count: usize = head[1].trim_start_matches("0 ").parse().expect("count");
    assert_eq!(count, 3 + 3 * 3);
    let table = &bytes[start + "xref\n".len() + head[1].len() + 1..];
    for number in 0..count {
        let entry = text(&table[number * 20..number * 20 + 20]);
        assert_eq!(entry.len(), 20);
        if number == 0 {
            assert!(entry.ends_with("65535 f \n"));
            continue;
        }
        let offset: usize = entry[..10].parse().expect("offset");
        assert!(
            bytes[offset..].starts_with(format!("{number} 0 obj\n").as_bytes()),
            "object {number}"
        );
    }
    assert!(all.contains("/Count 3 /Kids [3 0 R 6 0 R 9 0 R]"));
    assert!(all.ends_with("%%EOF\n"));
}

#[test]
fn a_full_pdf_is_refused() {
    let mut writer = PdfWriter::new(Vec::new(), 2100, 2970).expect("start");
    writer.position = MAX_PDF_BYTES - 10;
    assert!(writer.add_page(&jpeg(3, 2, 3)).is_err());
}
