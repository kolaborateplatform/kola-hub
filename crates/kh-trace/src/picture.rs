//! The only way in for Kola Hub: a PNG or JPEG file in, SVG text out, with limits for small laptops.

use std::io::Cursor;

use image::{
    imageops::FilterType, metadata::Orientation, DynamicImage, ImageDecoder, ImageFormat,
    ImageReader, Limits,
};

use crate::config::{DeAntialiasing, GradientFit, Model, VectorizeConfig};
use crate::{vectorize_rgba, VectorizeError};

/// Longest side of a picture that is accepted at all.
pub const MAX_SOURCE_SIDE: u32 = 8_000;
/// Most pixels a picture may have.
pub const MAX_SOURCE_PIXELS: u64 = 40_000_000;
/// Larger pictures are shrunk to this longest side first: tracing needs about 18 times the pixel memory.
pub const TRACE_SIDE: u32 = 1_024;
const MAX_DECODE_BYTES: u64 = 192 * 1024 * 1024;
const MAX_SVG_BYTES: usize = 512 * 1024;
const THREADS: usize = 2;

/// What kind of picture is being traced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceMode {
    /// Flat colours: logos and icons.
    Logo,
    /// Dark lines on a light page.
    LineArt,
}

impl TraceMode {
    fn config(self) -> VectorizeConfig {
        let (model, overlap_px, tolerance) = match self {
            Self::Logo => (Model::Clipart, 2, 18),
            Self::LineArt => (Model::Drawing, 3, 20),
        };
        VectorizeConfig {
            model,
            overlap_px,
            tolerance,
            deantialiasing: DeAntialiasing::Smart,
            fit_gradients: false,
            gradient_fit: GradientFit::Off,
            target_max_bytes: Some(MAX_SVG_BYTES),
            ..VectorizeConfig::default()
        }
    }
}

/// Traces a PNG or JPEG file and returns SVG text.
pub fn trace_picture(bytes: &[u8], mode: TraceMode) -> Result<String, VectorizeError> {
    let image = decode(bytes)?.to_rgba8();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(THREADS)
        .build()
        .map_err(|_| VectorizeError::NoThreads)?;
    let traced = pool.install(|| vectorize_rgba(&image, &mode.config()))?;
    Ok(traced.document.svg)
}

fn decode(bytes: &[u8]) -> Result<DynamicImage, VectorizeError> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(image::ImageError::IoError)?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err(VectorizeError::NotPngOrJpeg);
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 {
        return Err(VectorizeError::EmptyImage);
    }
    if width.max(height) > MAX_SOURCE_SIDE
        || u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS
    {
        return Err(VectorizeError::ImageTooLarge { width, height });
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)?;
    if width.max(height) > TRACE_SIDE {
        image = image.resize(TRACE_SIDE, TRACE_SIDE, FilterType::Triangle);
    }
    image.apply_orientation(orientation);
    Ok(image)
}
