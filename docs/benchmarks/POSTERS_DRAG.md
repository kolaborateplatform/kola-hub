# Posters drag benchmark: 5,000 points

Date: 3 December 2026. Stage 1 measured limit (`docs/plans/design.md`): dragging a point in a drawing of 5,000 points stays at **50 ms a frame or less** on the reference machine (`docs/BUILD_SPEC.md` section 3).

**These are NOT reference-machine numbers and NOT desktop app numbers.** They were taken on a developer Mac (Apple M4 Pro, 12 cores, 24 GB RAM, macOS) in headless Chromium (`HeadlessChrome/153.0.8010.12`, `chrome-headless-shell`) against the browser preview build (`pnpm run build:preview`, in-memory mock backend). The target is a Windows 10 64-bit laptop with 2 cores at about 1.6 GHz, 4 GB RAM and a spinning disk running release `kh-app` in WebView2.

No editor code was changed or optimised for this run.

## Reproduce

```bash
pnpm run build:preview
node scripts/bench-posters-drag.mjs
```

Pass `--browser /path/to/chrome` (or set `CHROME_BIN`) to choose a specific Chromium binary, `--no-sandbox` when running inside a sandboxed environment, and `--cpu-throttle 4` to simulate slower CPU execution.

The script serves `ui/dist` on a local loopback port, opens the Posters screen at 1366 by 768, creates three deterministic invented fixtures on an A4 page (2100 by 2970 tenths of a millimetre), and dispatches real pointer events via the Chrome DevTools Protocol (`Input.dispatchMouseEvent`) for two operations:

- `item-drag`: drag a whole path item in a closed loop at 60 Hz for up to 2 seconds, then release.
- `point-drag`: enter point-edit mode on the target path, grab an anchor handle (`[data-pt-kind="anchor"]`), drag in a closed loop at 60 Hz for up to 2 seconds, then release.

Each scenario runs 2 warmup drags followed by 8 measured drags.

### Fixtures

- **F1**: 1 closed path with 5,000 points (1 start point + 4,999 cubic curves), filled and stroked.
- **F2**: 100 closed paths of 50 points each (5,000 points total), arranged in a 10 by 10 grid.
- **F3**: `F2` plus 20 text boxes and 5 pictures (125 items total, 5,000 path points).

## Measured numbers (developer Mac, headless Chromium, 1x CPU)

Environment: `darwin arm64`, Apple M4 Pro (12 cores), 24 GB RAM, `HeadlessChrome/153.0.8010.12`, viewport `1366x768`, CPU throttle `1x`, Node `v26.4.0`.

| Fixture | Operation | Frames | rAF p50 (ms) | rAF p95 (ms) | rAF p99 (ms) | rAF max (ms) | Frames >50 ms | Input to paint p95 (ms) | Long tasks (max ms) | Drop commit p50 / max (ms) | Live DOM nodes | JS heap before / peak / after (MB) | Limit <=50 ms (p95) |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| F1 (1 path x 5,000 points) | item-drag | 210 | 83.4 | 133.4 | 150.0 | 150.0 | 132 | 246.4 | 0 | 234.04 / 378.16 | 331 | 3.40 / 25.58 / 9.55 | FAIL |
| F1 (1 path x 5,000 points) | point-drag | 188 | 83.3 | 150.1 | 233.4 | 250.0 | 147 | 174.0 | 180 (172.0) | 124.20 / 188.81 | 25,332 | 13.72 / 30.49 / 24.63 | FAIL |
| F2 (100 paths x 50 points) | item-drag | 377 | 33.4 | 66.7 | 66.8 | 83.4 | 149 | 129.3 | 0 | 130.09 / 161.63 | 528 | 23.34 / 48.13 / 26.42 | FAIL |
| F2 (100 paths x 50 points) | point-drag | 315 | 66.5 | 66.7 | 66.8 | 83.4 | 174 | 128.4 | 0 | 92.23 / 128.10 | 780 | 17.05 / 29.02 / 19.01 | FAIL |
| F3 (100 paths + 20 text + 5 pictures) | item-drag | 350 | 50.0 | 66.7 | 66.8 | 100.0 | 170 | 128.5 | 0 | 112.91 / 188.36 | 688 | 23.15 / 49.25 / 24.52 | FAIL |
| F3 (100 paths + 20 text + 5 pictures) | point-drag | 407 | 33.4 | 66.7 | 83.3 | 83.4 | 129 | 162.3 | 0 | 104.18 / 214.60 | 940 | 23.45 / 49.67 / 36.43 | FAIL |

## What the numbers show

- **Every scenario fails the 50 ms p95 frame limit here**, even on an Apple M4 Pro before any CPU throttling.
- **Two different bottlenecks show up:**
  1. **Single-path point drag (`F1 point-drag`) is main-thread DOM and JS bound.** `ui/src/screens/posters/pen.ts` calls `drawPointOverlay` and `subpathToD` on every `pointermove` animation frame. `drawPointOverlay` removes `[data-point-overlay]` and recreates all 5,000 anchor squares, 9,998 handle circles and 9,998 handle lines (25,332 live DOM nodes) on every frame. That produced 180 main-thread long tasks (up to 172 ms) and a 150.1 ms p95 frame gap (250 ms worst).
  2. **Whole-item drag (`item-drag`) and 50-point `F2`/`F3` point drag have zero JS long tasks, yet still miss 50 ms at p95 (66.7 to 133.4 ms).** `ui/src/screens/posters/drag.ts` already coalesces `pointermove` to `requestAnimationFrame` and mutates only `transform="translate(dx dy)"` on the active `<g>` without rebuilding the SVG DOM. The delay here is SVG repaint and rasterisation cost for 5,000 cubic segments, not JavaScript time.
- **Drop commit latency is 92 to 234 ms (p50), up to 378 ms (max).** Releasing the pointer commits the change through `designApi.apply` and triggers a full `redraw()` (`renderDesignSvg` rebuilding the whole SVG stage).
- **Live DOM node counts stayed flat across repeated drags** (no unbounded DOM leak). JS heap grew slightly on `F3` across 10 drags (23.45 MB to 36.43 MB) because the in-memory mock backend keeps full undo snapshots of all 125 items.

## What these numbers do NOT prove

- **Not the reference machine.** An Apple M4 Pro is much faster than a 2-core 1.6 GHz Windows 10 laptop with 4 GB RAM. Main-thread work (`F1 point-drag`) will be substantially slower on the reference laptop.
- **Not the desktop app or Windows WebView2.** This ran in `chrome-headless-shell` against the browser preview mock, not in release `kh-app` on Windows WebView2 (or macOS WKWebView).
- **Headless rasterisation may differ from GPU-composited WebView2.** In this sandboxed macOS run, `chrome-headless-shell` logged `CVDisplayLinkCreateWithCGDisplay failed`, so SVG rasterisation likely ran on CPU without display-linked GPU compositing. Hardware-composited WebView2 on Windows could make `item-drag` faster or slower depending on the laptop's integrated GPU, so `item-drag` must be re-measured inside release `kh-app` on Windows before deciding between SVG tuning and a Canvas stage.
- **Drop commit does not include Rust IPC or disk I/O.** The browser preview mock runs `JSON.parse(JSON.stringify(...))` in memory and writes nothing to disk. The real app serialises across Tauri IPC, validates in `kh-design`, and writes a safety copy to the journal on disk (much slower on a spinning hard drive).
- **Process private working set was not measured.** CDP `Performance.getMetrics` reports V8 JS heap only, not total browser/WebView2 private working set across renderer and GPU processes.
- **Other editor actions were not measured.** Multi-select drag, resize, rotate, pen drawing, and dragging while zoomed in were not tested in this run.

The same script runs on a Windows CI runner from the "Drawing speed" workflow, started by hand.
