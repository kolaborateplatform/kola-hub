# Start-up and memory (spec section 4)

Date: 29 November 2026.

**These measurements are from a developer Mac (macOS, dev build with `CARGO_PROFILE_DEV_DEBUG=0`), not Windows and not the reference laptop.** macOS uses WKWebView, whose WebContent helper processes are separate XPC processes not included in `/usr/bin/time -l` for `kola-hub`. Windows WebView2 memory must be re-measured on Windows.

## What changed

1. **Lazy-loaded tool screens and stylesheets (`ui/src/screens/registry.ts`, `ui/src/screens/files.ts`, `ui/src/index.html`, `ui/copy-static.mjs`)**
   - All six tools (`clean`, `sheets`, `docs`, `slides`, `dashboards`, `annotate`) and their CSS files now load via dynamic `import()` and on-demand `<link rel="stylesheet">` only when first opened.
   - While a tool loads for the first time, the window shows a plain loading state (`common.loading`).
   - All rail labels, Home tiles, `Ctrl+1` to `Ctrl+8` navigation shortcuts, `Ctrl+K` palette navigation, `leave()` cleanup, and `Ctrl+Z` / `Ctrl+Y` undo and redo stay wired.
   - `ui/src/main.ts` also dynamically imports `bench.js` only when bench mode is active.
   - `ui/copy-static.mjs` now copies `styles/clean.css` (previously missing, causing a 404 on launch).
2. **Idle launches no longer load `KH_CSV` (`crates/kh-app/src/lib.rs`)**
   - `bench_state()` previously loaded `KH_CSV` whenever the variable was present, even when `KH_BENCH_OUT` was unset. Because `scripts/measure-shell.ps1` sets `KH_CSV` during its idle run too, idle runs were loading a 100,000-row table into Rust memory that the UI never displayed.
   - `bench_state()` now skips loading `KH_CSV` unless `KH_BENCH_OUT` is set.
3. **Start-up audit**
   - `Shell::new()` (`crates/kh-service/src/shell.rs`) opens the recent-projects SQLite library and creates empty session maps. Nothing heavy runs before the first screen.
   - `bootstrap()` (`ui/src/main.ts`) fetches strings, version, settings and recent projects in parallel, and only opens a project when a recent available project exists.

## Measured before and after (developer Mac, not Windows)

| Measure | Before | After | Change |
|---|---:|---:|---:|
| Static JS modules loaded before Home | 62 files (510.3 KB) | 11 files (72.6 KB) | -85.8% bytes |
| Static CSS files loaded before Home | 7 files (50.3 KB, 1 missing) | 2 files (22.7 KB) | -54.8% bytes |
| Idle main-process max RSS, no `KH_CSV` (5 s) | 128.1 MiB | 126.9 MiB | -1.2 MiB |
| Idle main-process max RSS, `KH_CSV` set and no `KH_BENCH_OUT` (5 s, matches `measure-shell.ps1`) | 136.3 MiB (0.44 s user CPU) | 127.0 MiB (0.18 s user CPU) | -9.3 MiB, -0.26 s CPU |
| Bench mode (100k CSV) main-process peak footprint | 54.3 MiB | 56.3 MiB | +2.0 MiB |
| Bench mode scroll (p50 / p95 / max) | 17 / 18 / 29 ms | 17 / 18 / 25 ms | Within 50 ms budget |
| Bench mode edit to paint | 33.0 ms | 34.0 ms | Unchanged |

Notes:
- The before bench run reported `ready: 29259.7 ms` (likely macOS background-window throttling, as seen in `SHELL_SPIKE.md`), and the after run reported `ready: 556.19 ms`. Treat single-run macOS `ready` times with caution.
- Idle RSS values are single 5-second runs on macOS and measure only the `kola-hub` host process, not WebKit XPC helpers.

## WebView2 and Tauri settings review

Checked against `tauri` 2.12.7, `tauri-utils` 2.10.4 and `wry` 0.57.4 crate sources in this workspace:

| Setting | Source in crates | Applied? | Reason |
|---|---|---|---|
| Default `wry` browser args (`--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`) | `wry-0.57.4/src/webview2/mod.rs:346` | Already on | Active whenever `additionalBrowserArgs` is unset. Setting `additionalBrowserArgs` replaces these defaults unless repeated. |
| `browserExtensionsEnabled` | `tauri-utils-2.10.4/src/config.rs:2211` | Already off | Defaults to `false`. |
| `devtools` | `tauri-utils-2.10.4/src/config.rs:2226` | Already off in release | Disabled in release builds unless `tauri`'s `devtools` feature is enabled (it is not). |
| `dragDropEnabled` | `crates/kh-app/tauri.conf.json:19` | Already off | Already set to `false`. |
| `incognito` | `tauri-utils-2.10.4/src/config.rs:2171` | Not applied | Keeps profile data in RAM instead of disk, which does not reduce RAM. |
| `backgroundThrottling` | `tauri-utils-2.10.4/src/config.rs:2254` | Not changed | macOS 14+ and iOS 17+ only (unsupported on Windows). Default `Suspend` already throttles hidden views. |
| `ICoreWebView2_19::SetMemoryUsageTargetLevel(Low)` | `wry-0.57.4/src/webview2/mod.rs:1961` | Not applied | Implemented in `wry`, but not exposed by `tauri` 2.12.7. Calling COM via `PlatformWebview::controller()` would require `unsafe` (forbidden by `#![forbid(unsafe_code)]`) and a new `webview2-com` dependency. Revisit when Tauri exposes `set_memory_usage_level` (best used when minimized or idle). |
| Undocumented Chromium flags (`--disable-gpu`, `--renderer-process-limit`, `--js-flags`, etc.) | Not documented in repo or Tauri/Wry sources | Not applied | No justification in repo or crate documentation; disabling GPU or capping renderer processes can hurt scroll frame time on 1,000,000-row grids. |

## Bench mode feature gate

Gating bench mode behind a non-default `bench` Cargo feature (`docs/techdebt/bench-mode-in-release.md`) was not applied because `.github/workflows/installer.yml` builds the release installers without `--features bench` and then runs `scripts/smoke-windows.ps1` -> `scripts/measure-shell.ps1` against those installers. Enabling the feature gate requires updating `.github/workflows/installer.yml` to build a bench-enabled binary for the smoke test.

## Proposal: measuring private memory in `scripts/measure-shell.ps1`

Windows idle memory previously measured 317 to 338 MB against the 150 MB budget because `Get-TreeWorkingSet` in `scripts/measure-shell.ps1` sums `WorkingSet64` across every process in the process tree. WebView2 spawns multiple `msedgewebview2.exe` processes (browser, GPU, renderer, network, utility) that map the same shared binaries (such as `msedge.dll` and Windows system DLLs). Summing `WorkingSet64` counts every shared page once per process.

Proposed change to `scripts/measure-shell.ps1` (not edited here):

1. Add a helper `Get-TreePrivateWorkingSet([int[]]$Ids)` using `Win32_PerfRawData_PerfProc_Process` (available in Windows PowerShell 5.1 with no admin rights, matching the existing `Get-CimInstance` call):
   ```powershell
   function Get-TreePrivateWorkingSet([int[]]$Ids) {
       $idSet = New-Object 'System.Collections.Generic.HashSet[int]'
       foreach ($id in $Ids) { [void]$idSet.Add($id) }
       $sum = [int64]0
       foreach ($row in @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Property IDProcess, WorkingSetPrivate)) {
           if ($idSet.Contains([int]$row.IDProcess)) {
               $sum += [int64]$row.WorkingSetPrivate
           }
       }
       return $sum
   }
   ```
   `WorkingSetPrivate` is the per-process private resident RAM in bytes (the same figure Task Manager shows as active private working set). Summing it across the process tree avoids double-counting shared DLL pages.
2. Also record summed `PrivateMemorySize64` (committed private bytes from `Get-Process`) as a secondary metric, and keep summed `WorkingSet64` alongside it during transition so older Windows runs remain comparable.
3. On the idle run (`Start-App $null`), remove `KH_CSV` from the child process environment as well as `KH_BENCH_OUT`, so the script matches a real user launch.

## Update: private memory in the script, and batched file registration

`scripts/measure-shell.ps1` now also prints, for the idle run, the summed private working set (`Win32_PerfRawData_PerfProc_Process`, shown as "not available" if the counter fails) and summed private bytes, beside the unchanged working set row that the budget check uses. The idle run now starts without `KH_CSV`. Not yet run on Windows.

Registering 5,000 files (`kh-store` test `many_files_register_in_one_call_and_bad_names_are_skipped`, debug build, developer Mac, 3 runs):

| Way | Time |
|---|---:|
| One database write per file (before) | 427 to 499 ms |
| One transaction (after) | 132 to 136 ms |

Windows disks flush writes more slowly, so the gap there should be larger. Re-measure on Windows.

## Windows results with private memory (30 November 2026)

GitHub's Windows runner, not the reference laptop. Installed size 12.6 MB against a limit of 60 MB. Idle process tree,
median and worst of the runs, for the two installers built in one run:

| Measure | First installer | Second installer |
|---|---:|---:|
| Summed working set (what the budget check uses) | 313.9 / 325.1 MB | 322.9 / 325.2 MB |
| Summed private working set | 69.2 / 71.5 MB | 71.1 / 73.2 MB |
| Summed private bytes | 104.4 / 108.0 MB | 107.9 / 109.8 MB |

The 150 MB idle budget fails on the summed working set, which counts shared pages once for every process, and would pass
on either private figure. Which figure the budget means is a maintainer's decision. The check is unchanged.
