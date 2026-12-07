# Trace spike: `vector-core` (rustorizer) into `kh-design`

Date: 7 December 2026. Target crate evaluated: `vector-core` v0.1.0 from `https://github.com/dqev/rustorizer` (commit `9bbb21b`, `engine/` folder, MIT licence).

**None of these are reference-machine numbers.** They come from a developer Mac (Apple M4 Pro, 12 cores, 24 GB RAM, macOS, Rust 1.97.0, release builds). The target is a 2 core Windows 10 laptop with 4 GB RAM and a spinning disk.

## Recommendation

**Use with limits.** `vector-core` is fast, clean, permissive (MIT, zero `unsafe` in `engine/src`), and produces compact, editable SVGs that `kh-design::import_svg` imports cleanly for logos, icons, line art and simple gradient badges. It is **not** safe to expose as-is:

- **Input dimension cap before calling `vector-core`:** Cap decoded input images to at most **2,048 x 2,048** (or downscale larger inputs before tracing, e.g. longest side 1,024 px). `vector-core`'s own decode limit (`16,384 x 16,384`, 256 MiB raw RGBA) allows an 8,000 x 8,000 image through, which peaks at **4.73 GB RSS** and will crash a 4 GB laptop.
- **Presets to expose:** Offer **`clipart`** (default, for logos and flat icons) and **`line`** (for black-and-white drawings), plus **`gradient`** only with a warning when `skipped.effects > 0` (or with gradient-mesh blur disabled). **Skip `photo`:** on a small 400 x 300 photo crop it already emits 447 shapes, which `kh-design` rejects at `MAX_SVG_SHAPES = 400`.
- **Rayon thread cap:** Cap Rayon to **2 threads** (or a dedicated 2-thread `rayon::ThreadPool` so it does not spin up a thread per core across the whole process). That cuts peak memory by 13% to 28% with a 5 to 22 ms cost on logos.
- **Output cap:** Set `VectorizeConfig::target_max_bytes` (for example `Some(512 * 1024)`) and keep `kh-design`'s existing `MAX_SVG_SHAPES = 400` and `MAX_SVG_POINTS = 20_000` guards.
- **Image crate features:** `rustorizer` enables `png`, `jpeg`, `bmp`, `webp`, `gif` on `image`. If we only need PNG and JPEG, trimming `bmp`, `webp`, `gif` removes `gif`, `weezl`, `color_quant` and `image-webp` and reduces binary size.

---

## 1. Release build time and added dependencies

Built `cargo build -p vector-core --release` from a clean target directory:

| Measure | Value |
|---------|-------|
| Release build time (cold, 12 cores) | 13.49 s (real 13.52 s, user 70.16 s, sys 4.58 s) |
| Transitive normal dependencies of `vector-core` | 37 crates |
| Already in kola-hub `Cargo.lock` (exact version) | 21 crates |
| In kola-hub `Cargo.lock` (different version) | 0 crates |
| New crates added | 16 crates |

All 16 new crates use permissive licences compatible with `deny.toml` (no GPL, AGPL or MPL-2.0, and no network crates):

| New crate | Version | Licence | Pulled in by |
|-----------|---------|---------|--------------|
| `byteorder-lite` | 0.1.0 | Unlicense OR MIT | `image` |
| `color_quant` | 1.1.0 | MIT | `image` (`gif`) |
| `crossbeam-deque` | 0.8.8 | MIT OR Apache-2.0 | `rayon` |
| `crossbeam-epoch` | 0.9.21 | MIT OR Apache-2.0 | `rayon` |
| `either` | 1.19.0 | MIT OR Apache-2.0 | `rayon` |
| `gif` | 0.14.2 | MIT OR Apache-2.0 | `image` (`gif`) |
| `image` | 0.25.10 | MIT OR Apache-2.0 | `vector-core` |
| `image-webp` | 0.2.4 | MIT OR Apache-2.0 | `image` (`webp`) |
| `moxcms` | 0.8.1 | BSD-3-Clause OR Apache-2.0 | `image` |
| `pxfm` | 0.1.30 | BSD-3-Clause OR Apache-2.0 | `moxcms` |
| `quick-error` | 2.0.1 | MIT/Apache-2.0 | `image-webp` |
| `rayon` | 1.12.0 | MIT OR Apache-2.0 | `vector-core` |
| `rayon-core` | 1.13.0 | MIT OR Apache-2.0 | `rayon` |
| `weezl` | 0.1.12 | MIT OR Apache-2.0 | `gif` |
| `zune-core` | 0.5.4 | MIT OR Apache-2.0 OR Zlib | `zune-jpeg` |
| `zune-jpeg` | 0.5.15 | MIT OR Apache-2.0 OR Zlib | `image` (`jpeg`) |

---

## 2. Invented test images across presets

Five invented test images generated programmatically (no real brands or people):

- `flat_logo.png`: 512 x 512, 3 flat colours (rounded navy square, gold triangle, inner circle, bottom bar) on white.
- `two_color_icon.png`: 256 x 256, navy ring + coral house with cutout on white.
- `line_art.png`: 512 x 512, black 3 to 4 px geometric strokes (box, axes, diagonals, 3 concentric rings) on white.
- `gradient_badge.png`: 512 x 512, diagonal linear-gradient rounded square + offset radial-gradient orb on white.
- `photo_crop.jpg`: 400 x 300 synthetic JPEG landscape (sky gradient, sun glow, two hills, textured meadow, mild grain).

Each run executed in a separate process measured with `/usr/bin/time -l` (macOS `maximum resident set size`, 12 default Rayon threads). Path count below is `<path>` + `<circle>` + `<rect>` elements in the emitted SVG.

| Image | Preset | Wall (ms) | Peak RSS (MB) | SVG (bytes) | SVG shapes (`path`/`circle`/`rect`) | SVG effects (`linG`/`radG`/`mask`/`filter`) |
|-------|--------|----------:|--------------:|------------:|------------------------------------:|---------------------------------------------|
| `flat_logo.png` | `clipart` | 35.1 | 42.0 | 1,456 | 5 (4 / 1 / 0) | 0 / 0 / 0 / 0 |
| `flat_logo.png` | `line` | 33.8 | 41.2 | 1,455 | 5 (4 / 1 / 0) | 0 / 0 / 0 / 0 |
| `flat_logo.png` | `gradient` | 46.0 | 65.9 | 1,415 | 5 (4 / 1 / 0) | 0 / 0 / 0 / 0 |
| `flat_logo.png` | `photo` | 20.9 | 42.6 | 1,400 | 5 (4 / 1 / 0) | 0 / 0 / 0 / 0 |
| `two_color_icon.png` | `clipart` | 15.5 | 13.4 | 1,112 | 4 (4 / 0 / 0) | 0 / 0 / 0 / 0 |
| `two_color_icon.png` | `line` | 16.4 | 13.2 | 1,103 | 4 (4 / 0 / 0) | 0 / 0 / 0 / 0 |
| `two_color_icon.png` | `gradient` | 16.0 | 20.2 | 1,112 | 4 (4 / 0 / 0) | 0 / 0 / 0 / 0 |
| `two_color_icon.png` | `photo` | 10.4 | 13.0 | 1,112 | 4 (4 / 0 / 0) | 0 / 0 / 0 / 0 |
| `line_art.png` | `clipart` | 30.9 | 42.6 | 6,644 | 30 (30 / 0 / 0) | 0 / 0 / 0 / 0 |
| `line_art.png` | `line` | 30.0 | 43.4 | 6,590 | 30 (30 / 0 / 0) | 0 / 0 / 0 / 0 |
| `line_art.png` | `gradient` | 50.8 | 68.4 | 6,644 | 30 (30 / 0 / 0) | 0 / 0 / 0 / 0 |
| `line_art.png` | `photo` | 21.5 | 43.2 | 6,644 | 30 (30 / 0 / 0) | 0 / 0 / 0 / 0 |
| `gradient_badge.png` | `clipart` | 45.9 | 52.2 | 10,023 | 43 (42 / 1 / 0) | 0 / 0 / 0 / 0 |
| `gradient_badge.png` | `line` | 43.8 | 55.9 | 9,809 | 36 (35 / 1 / 0) | 0 / 0 / 0 / 0 |
| `gradient_badge.png` | `gradient` | 41.4 | 79.8 | 1,900 | 3 (2 / 1 / 0) | 1 / 1 / 0 / 0 |
| `gradient_badge.png` | `photo` | 25.0 | 51.2 | 9,249 | 38 (37 / 1 / 0) | 0 / 0 / 0 / 0 |
| `photo_crop.jpg` | `clipart` | 53.1 | 36.6 | 55,850 | 248 (244 / 4 / 0) | 0 / 0 / 0 / 0 |
| `photo_crop.jpg` | `line` | 51.0 | 34.2 | 52,874 | 250 (247 / 3 / 0) | 0 / 0 / 0 / 0 |
| `photo_crop.jpg` | `gradient` | 66.4 | 48.4 | 23,392 | 115 (113 / 0 / 2) | 2 / 1 / 2 / 2 |
| `photo_crop.jpg` | `photo` | 107.5 | 36.1 | 82,971 | 447 (437 / 10 / 0) | 0 / 0 / 0 / 0 |

---

## 3. Feeding traced SVGs into `kh-design::import_svg`

Every SVG above was passed to `kh_design::import_svg(svg.as_bytes(), (2100, 2970))`.

| Image | Preset | Import status | Kept shapes | Kept points | Fills (solid / linear / radial) | Skipped (`words`/`pics`/`effects`/`other`) | Notes |
|-------|--------|---------------|------------:|------------:|---------------------------------|--------------------------------------------|-------|
| `flat_logo.png` | all 4 | OK | 5 | 71 | 5 / 0 / 0 | 0 / 0 / 0 / 0 | Clean; exact shield, triangle, circle, bar + white frame |
| `two_color_icon.png` | all 4 | OK | 4 | 51 | 4 / 0 / 0 | 0 / 0 / 0 / 0 | Clean; exact ring, house, cutout + white frame |
| `line_art.png` | `clipart`, `gradient`, `photo` | OK | 30 | 519 | 30 / 0 / 0 | 0 / 0 / 0 / 0 | Filled outlines, not stroked paths (`line` preset uses `Overlap`, not `Centerline`) |
| `line_art.png` | `line` | OK | 30 | 499 | 30 / 0 / 0 | 0 / 0 / 0 / 0 | Same as above, slightly fewer points |
| `gradient_badge.png` | `clipart` | OK | 43 | 441 | 43 / 0 / 0 | 0 / 0 / 0 / 0 | Banded solid colours instead of smooth blends |
| `gradient_badge.png` | `line` | OK | 36 | 449 | 36 / 0 / 0 | 0 / 0 / 0 / 0 | Banded solid colours |
| `gradient_badge.png` | `gradient` | OK | 3 | 51 | 1 / 1 / 1 | 0 / 0 / 0 / 0 | Both linear and radial gradients kept intact (5 stops each) |
| `gradient_badge.png` | `photo` | OK | 38 | 403 | 38 / 0 / 0 | 0 / 0 / 0 / 0 | Banded solid colours |
| `photo_crop.jpg` | `clipart` | OK | 248 | 3,713 | 248 / 0 / 0 | 0 / 0 / 0 / 0 | Posterized solid shapes, under 400-shape cap |
| `photo_crop.jpg` | `line` | OK | 250 | 3,497 | 250 / 0 / 0 | 0 / 0 / 0 / 0 | Posterized solid shapes, under 400-shape cap |
| `photo_crop.jpg` | `gradient` | OK | 113 | 1,414 | 110 / 2 / 1 | 0 / 0 / 4 / 0 | **Visual breakage:** 2 `<mask>` and 2 `<filter>` (Gaussian blur) dropped; full-width `<rect>` gradients become unmasked rectangles |
| `photo_crop.jpg` | `photo` | **ERR** | 0 | 0 | - | - | Rejected: `the number of shapes in an SVG file is over the limit of 400` (447 emitted) |

Key takeaway on importer compatibility:
- `kh-design::import_svg` **keeps** `<path>`, `<circle>`, `<rect>`, `<linearGradient>` and `<radialGradient>` (up to 8 stops). For `gradient_badge.png` (`gradient` preset), `vector-core` emitted 1 linear and 1 radial gradient with 5 stops and no masks/filters, and `kh-design` imported all 3 shapes with zero skipped items.
- When `vector-core` uses multi-color gradient meshes (as on `photo_crop.jpg` with `gradient`), it relies on `<mask>` + `<filter>` (`feGaussianBlur`) over full-bounding-box `<rect>` elements. `kh-design` strips masks and filters (`skipped.effects = 4`), leaving unmasked rectangles that cover the drawing.

---

## 4. Hostile inputs

Tested in separate processes (12 default Rayon threads):

| Input | Preset | Status | Wall (ms) | Peak RSS (MB) | SVG (bytes) | SVG shapes | `kh-design` import | Panic? |
|-------|--------|--------|----------:|--------------:|------------:|-----------:|--------------------|--------|
| `hostile_1x1.png` (1 x 1) | `clipart` | OK | 1.5 | 3.9 | 210 | 1 | OK (1 shape, 3 pts) | No |
| `hostile_1x1.png` (1 x 1) | `gradient` | OK | 0.2 | 3.9 | 210 | 1 | OK (1 shape, 3 pts) | No |
| `hostile_solid.png` (512 x 512, 1 colour) | `clipart` | OK | 42.0 | 38.9 | 216 | 1 | OK (1 shape, 5 pts) | No |
| `hostile_solid.png` (512 x 512, 1 colour) | `gradient` | OK | 29.1 | 64.6 | 216 | 1 | OK (1 shape, 5 pts) | No |
| `hostile_noise.png` (512 x 512, random RGB) | `clipart` | OK | 577.6 | 159.6 | 1,364,986 | 15,487 | ERR (over 400 shapes) | No |
| `hostile_noise.png` (512 x 512, random RGB) | `photo` | OK | 593.1 | 159.0 | 1,654,632 | 18,875 | ERR (over 400 shapes) | No |
| `hostile_8000x8000.png` (8000 x 8000, 3 shapes) | `clipart` | OK | 5,094.4 | **4,729.3** | 676 | 3 | OK (3 shapes, 29 pts) | No |

Findings:
- **No panics** on any tested hostile input. (`vector-core` has 20 `.unwrap()` calls in `engine/src`; none triggered here, though fuzzing was not run.)
- **Memory bomb risk on large dimensions:** `decode_image_bytes` allows up to 16,384 x 16,384 and 256 MiB decoded RGBA. An 8,000 x 8,000 image (256 MB raw) expands to **4.73 GB peak RSS** (~18x raw RGBA) during preprocessing, quantization and region mapping. Kola Hub must reject or downscale large images before calling `vector-core`.
- **Noise fragmentation:** 512 x 512 random noise finishes in ~0.6 s and ~160 MB RSS, emitting ~15k to 19k shapes (1.36 to 1.65 MB SVG), which `kh-design::import_svg` rejects cleanly at `MAX_SVG_SHAPES = 400`.

---

## 5. Rayon thread behaviour

`vector-core` calls `rayon::prelude::*` on Rayon's global thread pool (no internal `ThreadPoolBuilder`). On this 12-core Mac, default execution spawns **12 worker threads** (`rayon::current_num_threads() == 12`).

Comparison of default (12 threads) vs `RAYON_NUM_THREADS=2`:

| Image | Preset | Wall 12t (ms) | Wall 2t (ms) | RSS 12t (MB) | RSS 2t (MB) | RSS change |
|-------|--------|--------------:|-------------:|-------------:|------------:|-----------:|
| `flat_logo.png` | `clipart` | 34.6 | 51.1 | 42.1 | 31.9 | -24% |
| `gradient_badge.png` | `gradient` | 44.7 | 50.2 | 77.6 | 67.8 | -13% |
| `photo_crop.jpg` | `photo` | 48.6 | 70.8 | 33.6 | 27.8 | -17% |
| `hostile_noise.png` | `clipart` | 565.3 | 1,005.1 | 156.9 | 136.1 | -13% |

Limiting Rayon to 2 threads works cleanly, lowers peak memory across every test, and matches our 2-core target laptop. In production, running `vector-core` inside a dedicated 2-thread `rayon::ThreadPool::install(...)` avoids mutating global process state.

---

## 6. Release binary size delta

Measured by compiling two minimal binaries with kola-hub's exact `[profile.release]` (`opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`):

| Binary | Linked crates | Stripped release size |
|--------|---------------|----------------------:|
| `size-check-base` | `kh-design` (`import_svg`) | 786,208 bytes (0.79 MB) |
| `size-check-with-vc` | `kh-design` + `vector-core` (`vectorize_bytes` + `import_svg`) | 2,029,040 bytes (2.03 MB) |
| **Delta** | `vector-core` + `image` (5 formats) + `rayon` | **+1,242,832 bytes (+1.24 MB)** |

---

## What was not verified

- **Visual rendering on screen:** We inspected the generated SVG markup, coordinates, colours, gradients and imported `kh-design` shape trees, but did **not** render the imported shapes in the Canvas UI or rasterize them side-by-side to inspect pixels by eye.
- **Windows x86_64 numbers:** All timings, RSS and binary sizes are from macOS arm64 (Apple M4 Pro). Windows 10 2-core / 4 GB behaviour and MSVC binary size delta were not measured.
- **Fuzzing / corrupt image files:** Malformed PNG/JPEG headers, truncated streams and EXIF edge cases were not fuzzed against `vector-core::decode_image_bytes`.
- **Centerline algorithm:** The `line` preset in `rustorizer` uses `Model::Drawing` with `Algorithm::Overlap` (filled shapes). `Algorithm::Centerline` (stroked skeletons) was not benchmarked.
- **Trimmed `image` features:** Binary size delta was measured with `vector-core`'s default 5 image formats (`png`, `jpeg`, `bmp`, `webp`, `gif`), not with a PNG/JPEG-only feature set.
