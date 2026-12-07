use std::io::Cursor;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use kh_trace::{trace_picture, TraceMode};
use proptest::prelude::*;

const MODES: [TraceMode; 2] = [TraceMode::Logo, TraceMode::LineArt];

fn encode_png(img: &RgbaImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut out, ImageFormat::Png)
        .expect("encode png");
    out.into_inner()
}

fn encode_jpeg(img: &RgbaImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img.clone())
        .to_rgb8()
        .write_to(&mut out, ImageFormat::Jpeg)
        .expect("encode jpeg");
    out.into_inner()
}

fn sample_png_and_jpeg() -> (Vec<u8>, Vec<u8>) {
    let mut img = RgbaImage::from_pixel(16, 16, Rgba([255, 255, 255, 255]));
    for y in 4..12 {
        for x in 4..12 {
            img.put_pixel(x, y, Rgba([20, 120, 60, 255]));
        }
    }
    (encode_png(&img), encode_jpeg(&img))
}

#[derive(Clone, Debug)]
enum Pattern {
    Noise(u64),
    Checker { a: [u8; 4], b: [u8; 4], cell: u32 },
    Transparent,
    Solid([u8; 4]),
}

fn build_image(width: u32, height: u32, pattern: &Pattern) -> RgbaImage {
    let mut img = RgbaImage::new(width, height);
    let mut state = match pattern {
        Pattern::Noise(seed) => *seed | 1,
        _ => 1,
    };
    for y in 0..height {
        for x in 0..width {
            let px = match pattern {
                Pattern::Noise(_) => {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    [
                        (state & 0xFF) as u8,
                        ((state >> 8) & 0xFF) as u8,
                        ((state >> 16) & 0xFF) as u8,
                        ((state >> 24) & 0xFF) as u8,
                    ]
                }
                Pattern::Checker { a, b, cell } => {
                    let step = (*cell).max(1);
                    if ((x / step) + (y / step)) % 2 == 0 {
                        *a
                    } else {
                        *b
                    }
                }
                Pattern::Transparent => [0, 0, 0, 0],
                Pattern::Solid(c) => *c,
            };
            img.put_pixel(x, y, Rgba(px));
        }
    }
    img
}

fn arbitrary_dimensions() -> impl Strategy<Value = (u32, u32)> {
    prop_oneof![
        (1u32..=24, 1u32..=24),
        (1u32..=1, 1u32..=32),
        (1u32..=32, 1u32..=1),
    ]
}

fn arbitrary_pattern() -> impl Strategy<Value = Pattern> {
    prop_oneof![
        any::<u64>().prop_map(Pattern::Noise),
        (any::<[u8; 4]>(), any::<[u8; 4]>(), 1u32..=4).prop_map(|(a, b, cell)| Pattern::Checker {
            a,
            b,
            cell
        }),
        Just(Pattern::Transparent),
        any::<[u8; 4]>().prop_map(Pattern::Solid),
    ]
}

#[test]
fn edge_case_pictures_never_panic_in_either_mode() {
    let cases = [
        build_image(1, 1, &Pattern::Solid([0, 0, 0, 255])),
        build_image(1, 32, &Pattern::Noise(42)),
        build_image(32, 1, &Pattern::Noise(99)),
        build_image(
            16,
            16,
            &Pattern::Checker {
                a: [0, 0, 0, 255],
                b: [255, 255, 255, 255],
                cell: 1,
            },
        ),
        build_image(16, 16, &Pattern::Transparent),
        build_image(16, 16, &Pattern::Noise(12345)),
    ];
    for img in &cases {
        let png = encode_png(img);
        let jpg = encode_jpeg(img);
        for mode in MODES {
            let _ = trace_picture(&png, mode);
            let _ = trace_picture(&jpg, mode);
        }
    }
}

proptest! {
    #[test]
    fn random_small_pictures_never_panic(
        (w, h) in arbitrary_dimensions(),
        pattern in arbitrary_pattern(),
        as_jpeg in any::<bool>(),
    ) {
        let img = build_image(w, h, &pattern);
        let bytes = if as_jpeg { encode_jpeg(&img) } else { encode_png(&img) };
        for mode in MODES {
            let _ = trace_picture(&bytes, mode);
        }
    }

    #[test]
    fn corrupt_and_truncated_png_and_jpeg_never_panic(
        use_jpeg in any::<bool>(),
        cut in 0usize..=512,
        flip_pos in 0usize..=512,
        flip_val in any::<u8>(),
        extra in proptest::collection::vec(any::<u8>(), 0..=64),
    ) {
        let (png, jpg) = sample_png_and_jpeg();
        let mut bytes = if use_jpeg { jpg } else { png };
        if !bytes.is_empty() {
            let len = bytes.len();
            bytes[flip_pos % len] ^= flip_val;
            bytes.truncate(cut % (len + 1));
        }
        bytes.extend_from_slice(&extra);
        for mode in MODES {
            let _ = trace_picture(&bytes, mode);
        }
    }

    #[test]
    fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..=256)) {
        for mode in MODES {
            let _ = trace_picture(&bytes, mode);
        }
    }
}
