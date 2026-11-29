//! Helpers shared by the Word tests.
#![allow(clippy::unwrap_used)]
#![allow(dead_code)]

use std::io::{Cursor, Write};

use kh_docs::{Document, parse_markdown};

/// Build a zip from named parts, deflated.
pub fn zip_of(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in parts {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The smallest thing the picture sniffer accepts as a PNG of this size.
pub fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    b.extend(w.to_be_bytes());
    b.extend(h.to_be_bytes());
    b.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    b
}

pub fn sample_document() -> Document {
    let md = "# Report\n\nSome **bold**, some *italic* and a [link](https://example.org/a).\n\n\
## Parts\n\n- one\n- two\n  1. first\n  2. second\n\n| Name | Count |\n| --- | --- |\n| apples | 3 |\n| pears | 5 |\n\n\
<!-- pagebreak -->\n\n![A cat](pictures/cat.png)\n\nThe end.\n";
    parse_markdown(md).unwrap()
}
