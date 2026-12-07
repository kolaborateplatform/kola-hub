//! The only way in for Kola Hub: a PNG or JPEG file in, SVG text out, with limits for small laptops.

use std::io::Cursor;

use image::{
    imageops::FilterType, metadata::Orientation, DynamicImage, ImageDecoder, ImageFormat,
    ImageReader, Limits, RgbaImage,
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
// A busier picture than this takes tens of seconds and then has far too many shapes to import.
const EDGE_STEP: u32 = 48;
const MAX_EDGE_PERCENT: u64 = 30;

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
    if too_detailed(&image) {
        return Err(VectorizeError::TooDetailed);
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(THREADS)
        .build()
        .map_err(|_| VectorizeError::NoThreads)?;
    let traced = pool.install(|| vectorize_rgba(&image, &mode.config()))?;
    Ok(traced.document.svg)
}

/// True when many pixels differ sharply from the one to their right or below.
fn too_detailed(image: &RgbaImage) -> bool {
    let (width, height) = image.dimensions();
    let differs = |a: &image::Rgba<u8>, x: u32, y: u32| {
        let b = image.get_pixel(x.min(width - 1), y.min(height - 1));
        let step: u32 =
            a.0.iter()
                .zip(b.0)
                .map(|(a, b)| u32::from(a.abs_diff(b)))
                .sum();
        step > EDGE_STEP
    };
    let edges = image
        .enumerate_pixels()
        .filter(|&(x, y, p)| differs(p, x + 1, y) || differs(p, x, y + 1))
        .count() as u64;
    edges * 100 > u64::from(width) * u64::from(height) * MAX_EDGE_PERCENT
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

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn noise_is_too_detailed_and_a_flat_shape_is_not() {
        let noise = RgbaImage::from_fn(64, 64, |x, y| {
            let v = (x * 97 + y * 57) as u8;
            Rgba([v, v.wrapping_mul(7), v.wrapping_mul(13), 255])
        });
        let flat = RgbaImage::from_fn(64, 64, |x, _| Rgba([if x < 32 { 0 } else { 255 }; 4]));
        assert!(too_detailed(&noise));
        assert!(!too_detailed(&flat));
    }

    // The detail check turns noise away before the engine, so the engine is also tried without it.
    #[test]
    fn the_engine_itself_survives_noisy_pictures() {
        let mut seed = 1u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as u32
        };
        for round in 0..600 {
            let (width, height) = (1 + next() % 24, 1 + next() % 24);
            let colours = 1 + next() % 6;
            let palette: Vec<[u8; 4]> = (0..colours).map(|_| next().to_le_bytes()).collect();
            let image = RgbaImage::from_fn(width, height, |_, _| {
                Rgba(palette[(next() % colours) as usize])
            });
            for mode in [TraceMode::Logo, TraceMode::LineArt] {
                let traced = vectorize_rgba(&image, &mode.config());
                assert!(traced.is_ok(), "round {round} {width}x{height}");
            }
        }
    }
}
