# Provenance

Every piece of code or data we did not write ourselves is listed here. See `docs/BUILD_SPEC.md` section 11.3.

Rules in short:

- Permissive licences only (MIT, Apache-2.0, BSD). No GPL or AGPL.
- Code from Agent HQ or hq-suite is copied only after its owner signs off, per file or crate. No entry here, no copy.
- Code from storytold/craft-libs is used only after the check below, and never as a git dependency on a moving branch.

## Copied or vendored code

| Date | What | Source repo | Path | Commit | Licence | Owner sign-off | Notes |
|------|------|-------------|------|--------|---------|-------------------|-------|
| 2026-11-25 | Atomic file writing | `storytold/craft-libs` | `crates/atomic/src/lib.rs` | `05b99ee5dcd64f2c954a693ef361301214ddc3c7` | MIT OR Apache-2.0 (used under Apache-2.0) | Not needed (third party code) | In `crates/kh-store/src/atomic.rs`. One test path changed. Needs `rustix` on macOS |
| 2026-11-29 | Spreadsheet formula engine | `CalvinMagezi/hq` | `crates/suite/hq-suite-calc` | `9bfef8ef0f1c2bc50defcbc59d596798d79aeb46` | MIT | Owner sign-off 2026-11-29 | In `crates/kh-calc/`, licence text in `crates/kh-calc/LICENSE-MIT`. Renamed from `hq-suite-calc`. Lint fixes only (docs, one `expect` removed), comment about private workbooks dropped. Adds `thiserror` 2. Later hardened against hostile workbooks (operator cap, per-formula read allowance, text limit, linear wildcard match); adds `proptest` as a dev dependency |
| 2026-11-29 | Slides package writer (part layout, slide XML, notes parts) | `CalvinMagezi/hq` | `crates/suite/hq-suite-slides` | `9bfef8ef0f1c2bc50defcbc59d596798d79aeb46` | MIT | Owner sign-off 2026-11-29 | Rewritten in `crates/kh-slides` around our own deck model. `hq-export` not copied. Notice in `crates/kh-slides/LICENSE-HQ-MIT` and `NOTICE` |
| 2026-11-29 | Excel writer | `CalvinMagezi/hq` | `crates/suite/hq-suite-xlsx` | `9bfef8ef0f1c2bc50defcbc59d596798d79aeb46` | MIT | Owner sign-off 2026-11-29 | In `crates/kh-formats/src/xlsx_write*.rs`, licence text in `crates/kh-formats/LICENSE-MIT`. Package layout, styles and chart parts kept; the API, cell typing, limits and checks are new. Does not use `hq-suite-md`: its column type is replaced by per-cell formats. Brand shades only in charts. Depends on `kh-calc` |
| 2026-12-07 | Picture tracing engine (`crates/kh-trace`) | `dqev/rustorizer` | `engine/src` | `9bbb21b` | MIT (`crates/kh-trace/LICENSE`, copyright Dev Chauhan) | Maintainer, 7 December 2026 | Not the crates.io `vector-core`, which is a different project. Removed the file decoding entry points and added `src/picture.rs` with size, format and thread limits. Tests, web, CLI and service code not copied. Measurements: `docs/benchmarks/TRACE_SPIKE.md` |


## Candidate crates from storytold/craft-libs

Checked on 25 November 2026 against `storytold/craft-libs` commit `05b99ee5dcd64f2c954a693ef361301214ddc3c7`
(204 crates; workspace licence `MIT OR Apache-2.0`, with `LICENSE-APACHE`, `LICENSE-MIT` and `NOTICE` at the
repo root, so we may take it under Apache-2.0). Nothing has been copied yet. "Deps" counts unique crates in the
normal dependency tree, including the crate itself. Size cost in bytes is not measured yet; it is measured when
a crate is first taken in.

| Crate | Licence | Lines (src) | Deps | What we would use it for | Verdict |
|-------|---------|-------------|------|--------------------------|---------|
| `craft-atomic` | MIT OR Apache-2.0 | 1,349 (1 file) | 1 (none on Windows and Linux) | Atomic saves: temp file beside target, `sync_all`, rename with Windows retry for antivirus locks, failure injection for kill tests | **Keep.** Vendor the one file into `kh-store` with attribution. Matches spec section 6 exactly. 23 tests pass |
| `craft-settings` | MIT OR Apache-2.0 | 1,117 | 24 (`serde`, `toml_edit`, `dirs`, `craft-atomic`) | Per-user settings file, platform folders, recovery from a bad file, migration | **Keep, probably.** Check `toml_edit` size when first built. 10 tests pass. Fallback: a small own version |
| `craft-csv` | MIT OR Apache-2.0 | 1,350 | 9 | Delimiter sniffing, encoding detection (UTF-8 BOM, Windows-1252), quoting | **Replace for the reader.** Its parser takes the whole file as one `&str` and returns `Vec<Vec<String>>`, so it cannot stream a 200 MB file in 400 MB of memory (spec 5.2). Use the `csv` crate for reading. May borrow `sniff_delimiter` and `decode_text` ideas, or vendor those two functions with attribution |
| `craft-xlsx` | MIT OR Apache-2.0 | 11,413 | 45 (pulls `craft-opc`, `craft-xml`, `craft-drawingml`, `craft-sheet`) | Reading `.xlsx` | **Replace.** Read-only (writer exists only as test support) and drags in drawing and package crates we do not need. Compare `calamine` (read) and `rust_xlsxwriter` (write) on size and zip-bomb limits before deciding |
| `craft-zip` | MIT OR Apache-2.0 | 4,511 | 25 | Zip preflight, entry reads that do not trust declared sizes, duplicate-name detection | **Keep as a design reference, decide later.** Directly useful for spec 5.3 zip-bomb limits. Revisit when XLSX work starts |
| `craft-sheet` | MIT OR Apache-2.0 | 600 | 0 | Cell positions and A1 text | Not needed in Phase 0 to 2 |
| `craft-i18n` | MIT OR Apache-2.0 | 4,176 | 66 (ICU4X data, `postcard` blobs) | Translation lookup with fallback and plurals | **Replace for now.** ICU4X data is a heavy dependency for an app with a 25 MB installer budget. Spec 8 needs only a string catalog with fallback and simple plurals for English, then Luganda and Swahili. Build a small one in `kh-settings`. Revisit if plural rules become hard |
| `craft-update` | MIT OR Apache-2.0 | 23,099 | 68 (`ureq`, `rustls`, `ring`, `egui`, `chrono`) | Update check and self-update | **Replace.** It is built for the Craft launcher and carries a GUI and a TLS stack. Spec 9 needs a signed small feed, an optional check and "install from a file". Write a small `kh-update`. Read it for the Windows install and rollback design |

Other things to know:

- The repo vendors patched third-party code under `vendor/` and keeps notices in `licenses/` and
  `ATTRIBUTION.md`. We copy none of that.
- Depending on a single crate by git means resolving a 204-crate workspace and allowing a git source in
  `deny.toml`. Vendoring a single file (with its licence header and a line above) is simpler and keeps the
  dependency tree ours.
- Several crates carry `MPL-2.0` or `GPL` data only behind optional features (`craft-dwg` and `hypher` Slovak).
  None of the crates above use them.

## Third-party crates we depend on

Each new dependency needs a reason, a licence check and a size check in its PR. `cargo deny check` enforces licences.

| Crate | Version | Licence | Why | Size cost |
|-------|---------|---------|-----|-----------|
| `image` | 0.25 (no default features, `png`, `jpeg`) | MIT OR Apache-2.0 | Reads pictures for tracing | About 1.2 MB with `rayon` and the tracer, measured with five formats |
| `rayon` | 1.x | MIT OR Apache-2.0 | Tracing, on a two thread pool of its own | Counted above |
| `csv` | 1.x | Unlicense OR MIT | Streaming CSV reader | Not measured yet |
| `tempfile` | 3.x | MIT OR Apache-2.0 | Tests only | Not shipped |
| `proptest` | 1.x | MIT OR Apache-2.0 | Fuzz style tests only | Not shipped |
| `zip` | 9.x (no default features, `deflate`) | MIT | Writes the `.pptx` package in `kh-slides` | Not measured yet |
| `thiserror` | 2.x | MIT OR Apache-2.0 | Error type in `kh-slides` | Not measured yet |
| `roxmltree` | 0.21 | MIT OR Apache-2.0 | Tests only: parses written packages back | Not shipped |
| `tauri`, `tauri-build` | 2.x | Apache-2.0 OR MIT | The window shell (spec decision 2). Brings seven MPL-2.0 crates, listed in `deny.toml` | App 4.73 MB on macOS. Windows not measured |
| `tauri-plugin-dialog` (brings `tauri-plugin-fs`) | 2.x | Apache-2.0 OR MIT | Choose folders and files from Rust, so paths stay out of the interface | Not measured yet |
| `serde`, `serde_json` | 1.x | MIT OR Apache-2.0 | Command types between shell and interface | Included above |
| `rusqlite` (feature `bundled`, brings `libsqlite3-sys` and SQLite) | 0.41 | MIT (SQLite is public domain) | The project database in `kh-store`: WAL, `synchronous=FULL`, `user_version` migrations. `bundled` so nothing needs installing on the laptop | Not measured yet |
| `sha2` | 0.11 | MIT OR Apache-2.0 | SHA-256 for the content store, so stored content is checked on read | Not measured yet |
| `serde` and `serde_json` | 1.x | MIT OR Apache-2.0 | Trash journal entries, the recent projects list, and the serialisable types that reach the interface | Not measured yet |
| `argon2`, `chacha20poly1305`, `aead-stream` | 0.6, 0.11, 0.6 | MIT OR Apache-2.0 | Backup key and STREAM encryption (RustCrypto) | Not measured yet |
| `sha2`, `getrandom`, `zeroize` | 0.11, 0.4, 1.x | MIT OR Apache-2.0 | Backup hashes, random salt, wiping keys | Not measured yet |
| `calamine` (no default features) | 0.38 | MIT | Reading `.xlsx` cells and formulas. Every part is unpacked, counted and checked first (`xlsx_guard.rs`) | Not measured yet |
| `quick-xml` | 0.42 | MIT | The same XML reader `calamine` uses, for those checks | Not measured yet |
| `zip` (feature `deflate`) | 9 | MIT | Unpacking and counting parts | Not measured yet |
| `usvg` (no default features, `text` enabled for vector PDF) | 0.47 | Apache-2.0 OR MIT | Opening an SVG file as paths in `kh-design` (`svg.rs`, keeping words skipped and counted) and parsing page SVGs for vector PDF export (`pdf.rs`). Downgraded from 0.50 to 0.47 so `krilla-svg` and `kh-design` share one `usvg` in `cargo tree`. Picture readers are replaced so it never reads a file (`docs/benchmarks/POSTERS_STAGE2.md` section 2) | macOS release program file, `kola-hub`: 14,794,960 bytes with `usvg` 0.50, 14,389,952 bytes without (+405,008 bytes, about 0.4 MB, 3%), 4 December 2026. Release size with `krilla-svg` measured by lead |
| `krilla`, `krilla-svg` | 0.8.2, 0.8.1 | Apache-2.0 OR MIT | Vector PDF export in `kh-design` (`pdf.rs`): converts page SVGs to PDF pages with vector shapes, embedded subset fonts and selectable text. Pulls `resvg` 0.47, `tiny-skia` 0.12, `fontdb` 0.23, `skrifa` 0.42, `subsetter`, `pdf-writer`, `zune-jpeg`, `png` | Release size measured by lead |

## Bundled assets

| Asset | Source | Licence | Notes |
|-------|--------|---------|-------|
| Poppins (Latin subset, weights 400 and 600, WOFF2) | `@fontsource/poppins` 5.3.0 (from Google Fonts) | OFL-1.1 | Copied into `ui/dist/fonts/` at build time alongside `LICENSE` (~16 KB total) |
| Poppins (weights 400 and 600, TTF) | `google/fonts` commit `fed5da597e27464f90d03bc888ebfd428998aa36`, `ofl/poppins/{Poppins-Regular.ttf,Poppins-SemiBold.ttf,OFL.txt}` (from `googlefonts/Poppins` `738d9d691b66f1ad917123c58df104d16c74e1a7`) | OFL-1.1 | Embedded in `crates/kh-design/fonts/` alongside `OFL.txt` (~311 KB total) for vector PDF text shaping and subsetting (`fontdb` cannot read WOFF2). SHA-256: Regular `7e65201e9b79159e2300267cc885e16c8dcef2424cdfa09a29bfb0980a94a7ba`, SemiBold `d3bf1bdaf0550e83da9ac0b1d1d9fe6db086835a83aa28578e609a394b9a0286` |

## Installer template

| Item | Source | Licence | Notes |
|------|--------|---------|-------|
| `crates/kh-app/installer/installer.nsi` | Tauri NSIS template, `crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi` at tag `tauri-cli-v2.12.6` (the CLI version in `pnpm-lock.yaml`) | Apache-2.0 OR MIT | Changed to one screen, plus plain refusals. Changes are marked "Kola Hub change". Owner sign-off not needed: same licence family as Tauri |
