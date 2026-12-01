# CLAUDE.md

Instructions for AI coding agents working in this repository. Humans: see `README.md` and `docs/BUILD_SPEC.md`.

## Start here

Read `docs/BUILD_SPEC.md` first. It is the single source of truth: what we build, what we do not, budgets,
architecture, phases and the first tasks (section 14). If this file and the spec disagree, the spec wins.

## What this is

Kola Hub: a suite of small, offline-first desktop tools for data, documents and design (Clean, Sheets, Dashboards,
Annotate, Docs, Slides, Posters) in Rust, open source under Apache-2.0. Target users have old, low-end Windows
laptops, little disk and little or no internet. Size, start-up time, memory and offline behaviour matter more than feature count.

## Hard rules

- **No network, ever, except the optional update check in `kh-update`.** No telemetry, analytics or crash upload.
  No accounts, sign-in, Firebase, Convex, Praxis or link to the Kolaborate platform. Only `kh-update` may depend
  on an HTTP client; `cargo deny` enforces it.
- **Never overwrite a user's original file.** Write a new file or version beside it. All saves are atomic
  (temp file, flush, rename).
- **The interface never sees file paths.** It gets opaque ids. Paths stay in Rust.
- **Budgets are tests.** Installer size, installed size, start-up, memory and large-file timings are in spec
  section 4. A PR that breaks them fails CI. Report measured numbers in any PR that could change them.
- **Treat every opened file as hostile.** Size limits, zip-bomb limits, no macros, fuzz the parsers.
- **Licence hygiene.** Permissive licences only (MIT, Apache-2.0, BSD). No GPL or AGPL. The only exceptions are the
  MPL-2.0 crates named in `deny.toml`, which Tauri requires. Code from
  Agent HQ or hq-suite may be copied only with an entry in `docs/PROVENANCE.md` showing the owner's sign-off. Code from
  storytold/craft-libs only after the check described in spec section 11.3.
- **Do not add scope.** The six tools in `docs/plans/six-tools.md` and Posters in `docs/plans/design.md`, grouped as
  Data, Documents and Design (spec decision 16). If a task seems to need an account, a server, sync, sharing or
  AI, stop and ask a maintainer. The one approved exception is the local MCP server over standard input and output (spec decision 11, `docs/contracts/mcp.md`).
- No secrets, real names, personal paths or real hostnames in code, tests or fixtures. Invent test data.

## Privacy and security (this repository is public)

- Never commit personal information: real names, email addresses, phone numbers, home folder paths, private host
  names or addresses, links to private conversations or documents, client or internal project names.
- Never add `Claude-Session` or other session links to commit messages, pull requests or files.
- Never use `--no-verify`, `gitleaks:allow`, or change `.gitleaks.toml`, `.githooks/` or `scripts/privacy-check.sh`
  to get a commit through. A change to those files needs a maintainer's explicit yes.
- Commit with a GitHub no-reply address. Check that `git config core.hooksPath` says `.githooks`.
- Do not commit screenshots, design exports, databases or real data files. Test data is invented and lives in
  `tests/fixtures/`.
- Pin GitHub Actions to full commit ids and keep workflow permissions read only.

## Disk space (important)

Builds often run on small laptops. Rust debug builds grow to tens of gigabytes. Check free disk before big builds and
after them (`df -h`), run `scripts/cargo-gc.sh` regularly, and say so in your report if free space drops under
10 GB.

## Commands

```bash
cargo check
cargo nextest run --workspace        # fast local loop; use -p <crate> for one crate
cargo test --workspace --doc         # doctests, which nextest does not run
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo deny check
./scripts/cargo-gc.sh                # clean build artifacts
bash scripts/test-privacy-check.sh   # proves the commit checks work
```

## Working agreements

- Branch, small focused pull requests, tests for new behaviour. One PR per task.
- Follow the waves in `docs/plans/six-tools.md` and `docs/plans/design.md`. Do not start anything they mark Later.
  The lead agent may merge its own pull requests once they are reviewed and every check passes (maintainer,
  1 December 2026). Workers never merge. Releases and version tags still need a maintainer's yes.
- Shortcuts you knowingly leave: one file in `docs/techdebt/<slug>.md`.
- User-visible changes: one file in `changelog.d/<slug>.<kind>.md`.
- No Rust file over 1,500 production lines.
- Docs and UI strings: plain language, no stock AI phrases, avoid em dashes.
- Write for people who are not technical. If a screen or string needs jargon, rewrite it.

## Where to look

| Need | Look at |
|------|---------|
| Decisions, budgets, phases | `docs/BUILD_SPEC.md` |
| Measured numbers | `docs/benchmarks/` |
| What we copied and from where | `docs/PROVENANCE.md` |
| Reference projects | spec section 12 |
