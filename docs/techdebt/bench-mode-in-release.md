# Bench mode is in release builds

`KH_CSV` and `KH_BENCH_OUT` are read from the environment and the bench commands can be called by the window.
Using it needs control of the person's environment. Put it behind a `bench` build feature and build the smoke test
with that feature.

Update (2026-11-29): `bench_state()` now skips reading `KH_CSV` unless `KH_BENCH_OUT` is also set, so idle launches
do not hold a table in memory. Gating bench mode behind a non-default `bench` Cargo feature is still blocked until
`.github/workflows/installer.yml` is updated to build a bench-enabled binary (or pass `--features bench`) for
`scripts/smoke-windows.ps1`, because the CI smoke test runs `scripts/measure-shell.ps1` against the release installer.
