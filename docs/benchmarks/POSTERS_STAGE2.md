# Posters stage 2: library measurements

Date: 4 December 2026. `docs/plans/design.md` says stage 2 (combining and cutting shapes, outlining lines, opening SVG
files, PDF with vector shapes and selectable text) is not started until a written result exists. This is that result. It
measures candidate libraries. It does not add any of them to Kola Hub, and no code in the workspace changed.

**These are NOT reference-machine numbers and NOT Windows numbers.** Everything below was measured on one developer Mac
(Apple M4 Pro, 12 cores, 24 GB RAM, macOS, Rust 1.97.0 for `aarch64-apple-darwin`). The target is a Windows 10 64-bit
laptop with 2 cores at about 1.6 GHz, 4 GB RAM and a spinning disk (`docs/BUILD_SPEC.md` section 3). Times on that laptop
will be several times longer. Sizes on Windows will differ. Treat every time and memory figure here as a way to compare
libraries and to see how a number grows, not as a promise for the target.

## How it was measured

- Throwaway test programs lived in a temporary folder outside the repository. The workspace and `Cargo.lock` were not
  touched and the programs are not committed. Their build output (about 850 MB) was deleted afterwards.
- Every program was built with the same release settings as the workspace (`opt-level = "s"`, thin LTO, one code
  generation unit, `panic = "abort"`, symbols stripped).
- All test data is invented and made by a small fixed formula, so a run can be repeated. Shapes: a wobbly closed curve
  of 5,000 points ("blob"), 100 curves of 50 points ("100 by 50"), and star shapes that cross themselves many times.
  Limits come from `docs/plans/design.md`: 5,000 points in a path, 500 items on a page, 500 pages.
- Each case ran in its own process. Time is the median of 3 to 5 runs inside the process. Memory is the peak resident
  size reported by `/usr/bin/time -l` for the whole process, so it includes the test data.
- Versions and licences were read from the crate source packages downloaded on 4 December 2026 (the `license` line of each
  `Cargo.toml` and the licence files in the package), not from memory or from a web page.
- `cargo deny` 0.22.3 was run with this repository's `deny.toml` against all the test programs together.
- Text in the PDF files was checked by opening them with Ghostscript and Poppler (`pdftotext`, `pdffonts`) on the Mac.
  No PDF was opened on Windows or printed.

## Versions and licences

All of these are allowed by `deny.toml` (each has at least one allowed licence choice). None needs an exception.

| Crate | Version | Licence in its `Cargo.toml` | Licence file in the package |
|---|---|---|---|
| `kurbo` | 0.13.1 | Apache-2.0 OR MIT | yes |
| `linesweeper` | 0.5.0 | MIT OR Apache-2.0 | yes |
| `i_overlay` | 9.2.1 | MIT OR Apache-2.0 | **no** |
| `i_float`, `i_shape`, `i_tree` | 5.0.0, 5.0.0, 0.20.0 | MIT | yes |
| `i_key_sort` | 0.12.0 | MIT | **no** |
| `usvg` (without default features) | 0.50.0 | Apache-2.0 OR MIT | yes |
| `krilla` (without default features, with `simple-text`) | 0.8.2 | MIT OR Apache-2.0 | **no** |
| `pdf-writer` | 0.15.0 | MIT OR Apache-2.0 | yes |
| `subsetter` | 0.2.6 | MIT OR Apache-2.0 | yes |
| `skrifa` | 0.50.0 (krilla uses 0.42.1) | MIT OR Apache-2.0 | yes |
| `roxmltree` | 0.21.2 | MIT OR Apache-2.0 | yes |

Notes:

- Three packages (`i_overlay`, `i_key_sort`, `krilla`) state their licence but ship no licence text. If one is chosen, the
  text has to be taken from the upstream repository when the `docs/PROVENANCE.md` entry is written.
- `usvg` was MPL-2.0 in versions 0.35.0 and 0.40.0 and is Apache-2.0 OR MIT from 0.45.0 to 0.50.0 (checked each of
  0.35.0, 0.40.0, 0.45.0, 0.46.0, 0.47.0, 0.48.1 and 0.50.0; 0.41 to 0.44 were not checked). A version pin must stay at
  0.45.0 or later. The newest is 0.50.0, not 0.48.1.
- Whole test tree, all variants together: 91 packages. Licence check against `deny.toml`: every package allowed.
  `cargo deny check licenses bans sources advisories` all passed. It also printed warnings that only come from mixing
  two versions of `skrifa`, `read-fonts`, `font-types`, `miniz_oxide` and `imagesize` in one test tree.
- `krilla` has optional features not used here (`pdf`, `comemo`, `rayon`); they were not checked.

### How many crates each choice adds

"New" means not already in this repository's `Cargo.lock` (541 entries today). The count leaves out the test program.

| Choice | Crates in its tree | New to `Cargo.lock` |
|---|---:|---:|
| `kurbo` + `linesweeper` | 13 | 4 (`arrayvec`, `kurbo`, `linesweeper`, `polycool`) |
| `i_overlay` | 6 | 6 |
| `usvg`, no default features | 19 | 13 |
| `roxmltree` + `flate2` (own SVG reader) | 8 | 0 |
| `pdf-writer` + `subsetter` + `skrifa` | 36 | 13 |
| `krilla`, `simple-text` only | 55 | 24 |
| `krilla`, `simple-text` and `raster-images` | 67 | 33 |

### Size of the program it adds (Mac, not Windows)

Size of a test program that uses the library, minus an empty program (323,600 bytes). It is a guide, not the size of
the Windows installer.

| Choice | Added size |
|---|---:|
| `kurbo` + `linesweeper` (boolean and stroke) | about 0.30 MB |
| `i_overlay` (boolean and stroke) | about 0.22 MB |
| `usvg`, no default features | about 0.46 MB |
| `roxmltree` + `flate2` | about 0.16 MB |
| `pdf-writer` + `subsetter` + `skrifa`, hand built | about 1.01 MB |
| `krilla`, `simple-text` | about 2.16 MB |
| `krilla`, `simple-text` and `raster-images`, drawing a JPEG | about 2.39 MB |
| `kurbo` + `linesweeper` + `usvg` + `krilla` in one program | about 2.76 MB |

Next to the 60 MB installed-size budget this is small. `docs/benchmarks/STARTUP_MEMORY.md` records 12.6 MB installed on
a Windows runner. The Windows figure still has to be measured.

## 1. Combining shapes and outlining lines

Cases: boolean union, intersection and difference of the shapes, and the outline of a stroke on an open path of 5,000
curved segments.

`linesweeper` (with `kurbo`) keeps curves in its result. `i_overlay` only works on straight lines, so for it each curve
was first cut into 4 short lines (20,000 points) and the result is a straight-line polygon. That loses the editable
curve points, which stage 1 depends on.

| Case (union, intersection and difference differ by less than 5 percent) | `linesweeper` | peak memory | `i_overlay` | peak memory |
|---|---:|---:|---:|---:|
| 5,000-point blob with a circle | 52 to 55 ms, 3,474 curve elements out | 60 MB | 6 to 11 ms, 13,656 points out | 8 MB |
| two 5,000-point blobs | 108 to 111 ms, 5,711 curve elements out | 102 MB | 9.5 to 9.8 ms, 21,174 points out | 19 MB |
| 100 by 50 curves with a rectangle | 18 ms | 93 MB | 3.5 ms | 7 MB |

Stroke outline of a 5,000-segment open path, width 8:

| Library and style | Time | Peak memory | Result |
|---|---:|---:|---|
| `kurbo` stroke, round joins and caps | 13 ms | 11 MB | 26,770 curve elements, overlaps itself |
| `kurbo` stroke, mitred | 13 ms | 11 MB | 26,768 elements |
| `kurbo` stroke, dashed 12 on 6 off | 14 ms | 11 MB | 47,801 elements |
| `kurbo` round stroke, then `linesweeper` to make one clean shape | 721 ms | 309 MB | 3 contours, 5,337 elements |
| `i_overlay` stroke, round | 151 ms | 149 MB | 1 clean polygon, 19,686 points |
| `i_overlay` stroke, mitred | 150 ms | 149 MB | 1 polygon, 10,637 points |

What this shows: on this Mac both libraries are fast enough for a button press at the allowed sizes. The `kurbo` stroke
is cheap but its outline overlaps itself, and cleaning it with `linesweeper` is the expensive step (about 55 times slower,
309 MB). `i_overlay` is 5 to 11 times faster and uses a fifth or less of the memory for booleans, but only gives
straight lines.

### Files made to be slow (this is the main finding)

A star shape with 5,000 points is inside the allowed limits. Its sides cross each other millions of times. Time and memory
grow with the number of crossings, not the number of points. A star was combined with a circle (union).

| Star (points / step) | Pairs of sides whose boxes overlap | `linesweeper` | peak memory | `i_overlay` | peak memory |
|---|---:|---:|---:|---:|---:|
| 200 / 99 | 19,898 | 39 ms | 42 MB | 15 ms | 5 MB |
| 1,000 / 499 | 499,498 | 1.9 s | 978 MB | 1.0 s | 81 MB |
| 2,000 / 999 | 1,998,998 | 12.8 s | 3,406 MB | 7.7 s | 314 MB |
| 5,000 / 2,499 | 12,497,498 | not finished in 90 s, stopped at 5.4 GB | | not finished in 90 s, stopped at 1.9 GB | |

A cheap check separates normal drawings from these. Counting pairs of sides whose bounding boxes overlap (sort by left
edge, then sweep) took 4 ms for a 5,000-point blob (19,295 pairs), 4 ms for the two-blob case (41,287 pairs) and 12.5 ms
for the worst star (12.5 million pairs). Normal shapes sit near 20,000 to 40,000 pairs. The stars that hurt start at
about 500,000.

A cap on that pair count is needed for either library, or a 4 GB laptop will run out of memory on one file. The cap value
should be picked from timings on the reference machine. A starting guess, not measured there: 100,000 pairs.

### Bad numbers

| Input (a corner with this value) | `linesweeper` | `i_overlay` |
|---|---|---|
| not a number (NaN) | **panic** (assertion in `segments.rs`) | **panic** ("CoordinatesOutOfRange") |
| infinity | clean error (`Infinity`) | **panic** |
| 1e300 | no error, returns 2 contours of 15 elements | **panic** |
| path left open | clean error (`NonClosedPath`) | not tested |

The workspace builds with `panic = "abort"`, so a panic closes the whole app. Every number has to be checked as finite
and inside a safe range before it reaches either library. `linesweeper` also needs a check for the 1e300 case because it
answers without an error.

## 2. Opening SVG files

`usvg` 0.50.0 without default features (no text, no compressed files, no system fonts), with its default options, then
compared with reading the XML ourselves with `roxmltree`.

| Case | Input | Result | Time | Peak memory |
|---|---|---|---:|---:|
| one path of 5,000 curves | 0.19 MiB | opened, 5,002 segments | 0.7 ms | 3 MB |
| logo style: 100 shapes of 50 points, style sheet classes, `<use>`, transforms, gradient, clip | 0.10 MiB | opened, 100 paths, 5,200 segments | 0.9 ms | 3 MB |
| one path of 1,000,000 straight segments | 8.6 MiB | **opened**, 1,000,001 segments | 41 ms | 30 MB |
| 900,000 small rectangles | 37.9 MiB | **opened**, 900,000 paths | 534 ms | 849 MB |
| 1,100,000 small rectangles | 46.4 MiB | refused ("nodes limit reached") | 240 ms | 675 MB |
| groups nested 1,000 deep / 1,500 deep / 100,000 deep | up to 0.7 MiB | opened / refused / refused | under 4 ms | up to 12 MB |
| entity expansion ("billion laughs") | tiny | refused (entity loop) | under 1 ms | 2 MB |
| `<use>` fan-out of 10 per level, 3 levels | tiny | opened, 1,000 paths | 1.2 ms | 3 MB |
| `<use>` fan-out, 5 levels | tiny | **opened**, 100,000 paths | 121 ms | 135 MB |
| `<use>` fan-out, 6 and 7 levels | tiny | refused ("nodes limit reached") | 76 to 79 ms | 156 MB |
| `<use>` and pattern pointing at themselves | tiny | refused, no hang | under 1 ms | 2 MB |
| page size 1e12 by 1e12 with a 1e30 rectangle | tiny | **opened** | under 1 ms | 2 MB |
| `<script>`, `<foreignObject>`, `onload` | tiny | ignored, shapes kept | under 1 ms | 2 MB |
| 50 MiB picture inside the file (`data:` link) | 50 MiB | **accepted** | 93 ms | 142 MB |
| `<image>` that links to a file on disk (default options) | tiny | **read the file** (picture node created) | under 1 ms | 2 MB |
| same, with the file link function replaced by "return nothing" | tiny | no picture | under 1 ms | 2 MB |

What this shows:

- `usvg` is quick, has its own limit of 1,000,000 elements, and refuses entity loops, runaway nesting and self-pointing
  references. It does not stop a small file from growing into a big one: 1 KB of `<use>` became 100,000 paths and
  135 MB. It has no limit on points in one path, on page size, or on picture size.
- **With default options `usvg` reads any file path named in an `<image>` link.** That is a way for a hostile SVG to make
  the app open files on disk. Replacing `resolve_string` with a function that returns nothing closed it in this test.
  This must be done in any use of `usvg`.
- `<text>` is dropped silently without the `text` feature. The logo case contained a text line and the result had 0 text
  items. Turning the feature on brings in a font database and shaping, which was not measured.
- The XML reader on its own (`roxmltree`, which `usvg` uses): with DTDs off it refuses the entity file at once ("XML with DTD detected")
  and its own node limit refused 1,100,000 rectangles in 152 ms using 393 MB. It parsed 100,000 nested groups without a
  stack problem in 3.6 ms, so our own code that walks the tree would need its own depth limit.
- Compressed SVG: with the `svgz` feature off, `usvg` refuses compressed input. A gzip file of 1 GiB of zeros is 4.7 MiB
  compressed. Reading it with a hard cap of 8 MiB (`flate2`, already in the workspace) stopped in 6.9 ms using 18 MB.

What it needs around it, from these results: a raw-size limit before reading, a check for `<image>` and `data:` sizes,
the file link function replaced, a limit on items and points after reading (the stage 1 limits of 500 items and 5,000
points per path would have refused the 100,000-path and 1,000,001-segment files), and a limit on page size and
coordinates. The depth limit is an option (`max_depth`, default 1,024, which matches the 1,000 opened and 1,500 refused
above). The limit of 1,000,000 elements is fixed inside `usvg` (checked in its source). Because the memory is already
spent by the time a `<use>` file is checked after reading, a lower element limit would have to come from our own
`roxmltree` pass (its `nodes_limit` option) before handing the document to `Tree::from_xmltree`. That route was read in
the source but not run.

## 3. PDF with vector shapes and selectable text

Test page: sideways A4 certificate. A full-page rectangle, a 50-point decorative curve (see-through where supported), three
lines of text in two weights of Poppins (Regular and SemiBold), and a different invented name on each page. Fonts were
the OpenType files with PostScript outlines from a local font install (Poppins, SIL Open Font Licence 1.1), 134,520 and
144,600 bytes. They are not in this repository.

| Library | Pages | Time | Peak memory | File |
|---|---:|---:|---:|---:|
| `krilla` | 1 | 4 ms | 4 MB | 8.6 KiB |
| `krilla` | 50 | 4 ms | 5 MB | 112 KiB |
| `krilla` | 500 | 34 ms | 8 MB | 1,055 KiB |
| `krilla`, one page with a path of 5,000 points | 1 | 10 ms | 5 MB | 134 KiB |
| `krilla`, 100 pages with 10 text boxes of 2,000 characters | 100 | 204 ms | 6 MB | 309 KiB |
| `krilla` with `raster-images`, 500 pages each showing the same 2480 by 1754 JPEG (0.6 MB) | 500 | 113 ms | 9 MB | 1,694 KiB |
| `pdf-writer` + `subsetter` + `skrifa`, hand built | 1 | 2 ms | 3 MB | 15.1 KiB |
| same | 50 | 2 ms | 3 MB | 209 KiB |
| same | 500 | 10 ms | 5 MB | 1,985 KiB |

Results that apply to both:

- Both files opened in Ghostscript and drew the same page. `pdftotext` found all 500 names in the 500-page file made by
  each. Text is real text, not a picture.
- Both embed only the glyphs used. The hand-built version cut each font from about 135 KB to about 2.8 KB for 19 glyphs.
- For comparison, the current writer puts one 300 dots per inch picture on each page (`docs/techdebt/posters-pdf-text.md`).
  The 500-page file here is 1.0 MB with text and shapes.
- The same picture used on all pages is stored once. 500 different large pictures were not tried, so the memory for
  that case is not known (the notes written before this run said `krilla` keeps the whole document in memory).

How they differ:

- `krilla` handled see-through fills, glyph shaping, compression and font naming for us. The hand-built version is
  about 100 lines for this one page layout and left out see-through fills (its pale curve is a flat colour, a little
  different from the `krilla` page), compression of page content (so its 500-page file is larger than it needs to be),
  kerning, and any line layout. Only single lines of text were drawn by either.
- `krilla` adds about 2.2 MB to the program and 24 new crates. The hand-built route adds about 1.0 MB and 13 new crates but
  would have to be written, tested and kept by us.
- Poppins is bundled only as WOFF2 for the screen (`ui/src/screens/posters/font-data.d.ts`). Both routes need the plain
  OpenType or TrueType bytes, so the two weights would add about 280 KB to the app, or a WOFF2 reader would be needed
  (not measured).
- A letter the font does not have is drawn as the "missing glyph" box. Neither route falls back to another font. No
  non-Latin text was tried.

## What this means for stage 2 (for a maintainer to decide)

These are readings of the numbers above. The choice of libraries, and any cap values, belong to a maintainer.

- Combining shapes: `linesweeper` with `kurbo` keeps curves and costs about 110 ms on the Mac for two 5,000-point
  shapes. `i_overlay` is much faster but flattens curves, so it is a poor fit unless stage 2 accepts polygons.
  Either way, stage 2 should not start without the crossing-pair cap and a finite-number check, because both libraries
  can use gigabytes or close the app on a file inside the stage 1 limits.
- Outlining lines: `kurbo` strokes are cheap. Cleaning the overlaps is the costly step, so do it only when the user asks
  to combine, not on every outline.
- Opening SVG: `usvg` 0.50.0 without default features is usable, once the file link function is replaced and the limits
  listed above are in place. Decide first what to tell a person whose SVG has text, since it is dropped.
- PDF: `krilla` works end to end with small memory and selectable text, and fits the budgets by a wide margin on this Mac.
  The hand-built route saves about 1.1 MB and costs code we would own. Both need the Windows measurements first.

## Not measured

- Anything on Windows, WebView2, the reference machine or the desktop app. No Windows binary size.
- Speed and memory with 4 GB RAM, 2 cores at 1.6 GHz or a spinning disk.
- CMYK, print marks, and the PDF output intent.
- Text in SVG (`usvg` `text` feature), non-Latin text, and font fallback in PDF.
- 500 different large pictures in one PDF; `krilla` with its other features.
- Booleans and strokes of dashed or very thin shapes, `i_overlay` dashes, shape offsets.
- Fuzzing. The hostile cases above are hand made, not exhaustive.
- A PDF opened on a Windows viewer or printed on paper.
- The 5,000-point drag speed (see `docs/benchmarks/POSTERS_DRAG.md`).
