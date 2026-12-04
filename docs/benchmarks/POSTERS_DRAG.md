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

## Measured numbers (developer Mac, Apple M4 Pro, 3 December 2026)

95th percentile frame time in milliseconds. The limit is 50.

| Fixture | Operation | Chrome | Chrome, CPU slowed 4 times | chrome-headless-shell |
|---|---|---:|---:|---:|
| F1 (1 path, 5,000 points) | item-drag | 16.8 | 16.8 | 133.4 |
| F1 (1 path, 5,000 points) | point-drag | **116.6** | **433.4** | **150.1** |
| F2 (100 paths, 50 points each) | item-drag | 16.7 | 16.7 | 66.7 |
| F2 (100 paths, 50 points each) | point-drag | 16.7 | 16.7 | 66.7 |
| F3 (F2 with text and pictures) | item-drag | 16.7 | 16.8 | 66.7 |
| F3 (F2 with text and pictures) | point-drag | 16.7 | 16.7 | 66.7 |

Chrome is 158 in headless mode. The third column is the stripped down headless browser, which could not use the
display in its run and probably drew everything on the processor.

A GitHub Windows runner in Edge 158 (3 December 2026, run 47117631052) agrees: single path point-drag 533.3, single
path item-drag 33.4, every other case 16.8 or less. A hosted runner is not the reference laptop.

## What the numbers show

- Editing a point on one path of 5,000 points fails in every setup. `drawPointOverlay` in
  `ui/src/screens/posters/pen.ts` rebuilds every square and handle on each frame, about 25,000 page elements. This is
  the thing to fix first.
- The other cases pass in Chrome and fail in the stripped down browser, so they depend on how the machine draws. Only a
  run on real hardware can settle them.

## After the point editing fix (4 December 2026)

Dragging now moves only the dragged point and its handles, and paths with more than 200 points show handles for the
selected point only. Same Mac and Chrome as above, F1 point-drag, 95th percentile: 116.6 became 16.7, and with the
processor slowed 4 times 433.4 became 33.3. The other cases did not change. The numbers above are from before the fix.

## What these numbers do NOT prove

- **Not the reference machine.** An Apple M4 Pro is much faster than a 2-core 1.6 GHz Windows 10 laptop with 4 GB RAM. Main-thread work (`F1 point-drag`) will be substantially slower on the reference laptop.
- **Not the desktop app or Windows WebView2.** This ran in `chrome-headless-shell` against the browser preview mock, not in release `kh-app` on Windows WebView2 (or macOS WKWebView).
- **Slowing the processor 4 times does not slow the graphics chip,** so it is a poor stand-in for a weak laptop.
- **Drop commit does not include Rust IPC or disk I/O.** The browser preview mock runs `JSON.parse(JSON.stringify(...))` in memory and writes nothing to disk. The real app serialises across Tauri IPC, validates in `kh-design`, and writes a safety copy to the journal on disk (much slower on a spinning hard drive).
- **Process private working set was not measured.** CDP `Performance.getMetrics` reports V8 JS heap only, not total browser/WebView2 private working set across renderer and GPU processes.
- **Other editor actions were not measured.** Multi-select drag, resize, rotate, pen drawing, and dragging while zoomed in were not tested in this run.

The same script runs on a Windows CI runner from the "Drawing speed" workflow, started by hand.
