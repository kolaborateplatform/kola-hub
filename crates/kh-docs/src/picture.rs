//! Picture format detection from the first bytes. Nothing is decoded.

/// The picture formats Word files may hold here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureKind {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// GIF.
    Gif,
}

impl PictureKind {
    /// File extension without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Gif => "gif",
        }
    }
}

/// Largest side we accept, in pixels. A bigger picture costs the web view gigabytes to decode.
pub const MAX_SIDE: u32 = 8_000;
/// Most pixels in one picture.
pub const MAX_PIXELS: u64 = 40_000_000;

/// Kind and size in pixels, or None when the bytes are not a picture we know or the size is silly.
pub fn sniff(bytes: &[u8]) -> Option<(PictureKind, u32, u32)> {
    let (kind, w, h) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        (PictureKind::Png, be32(bytes, 16)?, be32(bytes, 20)?)
    } else if bytes.starts_with(b"GIF8") {
        (PictureKind::Gif, le16(bytes, 6)?, le16(bytes, 8)?)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        let (w, h) = jpeg_size(bytes)?;
        (PictureKind::Jpeg, w, h)
    } else {
        return None;
    };
    (w > 0 && h > 0 && w <= MAX_SIDE && h <= MAX_SIDE && u64::from(w) * u64::from(h) <= MAX_PIXELS)
        .then_some((kind, w, h))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn le16(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        b.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn be16(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(
        b.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = b[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        let is_frame = matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF);
        if is_frame {
            return Some((be16(b, i + 7)?, be16(b, i + 5)?));
        }
        let len = be16(b, i + 2)? as usize;
        i += 2 + len.max(2);
    }
    None
}
