//! Pictures the caller hands over as bytes. Only PNG and JPEG are accepted, and the size is read
//! from the header without decoding anything.

use crate::error::SlidesError;

/// Largest single picture, in bytes.
pub const MAX_PICTURE_BYTES: usize = 8 * 1024 * 1024;
/// Largest picture side, in pixels.
pub const MAX_PICTURE_SIDE: u32 = 8_000;
/// Most pixels in one picture.
pub const MAX_PICTURE_PIXELS: u64 = 40_000_000;
/// Most picture bytes in one written file.
pub const MAX_TOTAL_PICTURE_BYTES: usize = 40 * 1024 * 1024;

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// The kind of picture file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureKind {
    /// A PNG file.
    Png,
    /// A JPEG file.
    Jpeg,
}

impl PictureKind {
    pub(crate) fn extension(self) -> &'static str {
        match self {
            PictureKind::Png => "png",
            PictureKind::Jpeg => "jpg",
        }
    }

    pub(crate) fn content_type(self) -> &'static str {
        match self {
            PictureKind::Png => "image/png",
            PictureKind::Jpeg => "image/jpeg",
        }
    }
}

/// A checked picture: bytes, kind and size in pixels.
#[derive(Debug, Clone)]
pub struct Picture {
    bytes: Vec<u8>,
    kind: PictureKind,
    width: u32,
    height: u32,
}

fn be32(b: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(..4)?.try_into().ok()?))
}

fn be16(b: &[u8]) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(b.get(..2)?.try_into().ok()?)))
}

fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    Some((be32(bytes.get(16..)?)?, be32(bytes.get(20..)?)?))
}

/// Walks the JPEG segments to the first start-of-frame marker.
fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        if marker == 0xFF {
            at += 1;
            continue;
        }
        if matches!(marker, 0x01 | 0xD0..=0xD9) {
            at += 2;
            continue;
        }
        let length = be16(bytes.get(at + 2..)?)? as usize;
        let frame = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if frame {
            let body = bytes.get(at + 4..)?;
            return Some((be16(body.get(3..)?)?, be16(body.get(1..)?)?));
        }
        if length < 2 {
            return None;
        }
        at = at.checked_add(2 + length)?;
    }
}

impl Picture {
    /// Checks the bytes and reads the size. Refuses anything else than a sane PNG or JPEG.
    pub fn new(bytes: Vec<u8>) -> Result<Picture, SlidesError> {
        if bytes.len() > MAX_PICTURE_BYTES {
            return Err(SlidesError::BadPicture("it is too large"));
        }
        let (kind, size) = if bytes.starts_with(&PNG_SIGNATURE) {
            (PictureKind::Png, png_size(&bytes))
        } else if bytes.starts_with(&[0xFF, 0xD8]) {
            (PictureKind::Jpeg, jpeg_size(&bytes))
        } else {
            return Err(SlidesError::BadPicture("it is not PNG or JPEG"));
        };
        let (width, height) = size.ok_or(SlidesError::BadPicture("its header is damaged"))?;
        if width == 0
            || height == 0
            || width > MAX_PICTURE_SIDE
            || height > MAX_PICTURE_SIDE
            || u64::from(width) * u64::from(height) > MAX_PICTURE_PIXELS
        {
            return Err(SlidesError::BadPicture("its size is out of range"));
        }
        Ok(Picture {
            bytes,
            kind,
            width,
            height,
        })
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The kind of file.
    pub fn kind(&self) -> PictureKind {
        self.kind
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
