# Kola Hub

Small desktop tools that work fully offline, start fast and run on old, low-end Windows laptops.

The tools are **Clean** (fix a messy table), **Sheets**, **Dashboards**, **Docs**, **Slides** and **Annotate**
(label text, then images). Everything runs on the computer. There are no accounts and no tracking. The
[plan](docs/plans/six-tools.md) has the details.

## What works now

- Clean, Docs, Slides, Dashboards and Annotate each have a screen in the app and a tested engine behind it.
  They open CSV, Excel (.xlsx), Markdown, Word (.docx, imported as a new copy), `.khdash` and `.khslides` files as
  listed on the Files screen. Every save is a new file beside the original.
- Sheets has a tested engine. Its screen was still being added when this was written, so the app may still show
  it as not built.
- Slides can be exported as a PowerPoint (.pptx) file and Docs as a Word (.docx) file.

## Test build

The builds on the [releases page](https://github.com/kolaborateplatform/kola-hub/releases) are test builds.
Expect rough edges, and keep your own copies of files that matter.

## Not proven yet

- Nothing has been tried on a real Windows laptop, which is the main target. Windows has had automated checks only,
  and hand testing has been done on macOS.
- No file made by Kola Hub has been opened in Microsoft Office. The Excel, Word and PowerPoint files follow the
  published formats and pass our own checks, but that is not the same as opening them in Office.
- Start-up time, memory and installer size on an old, low-end laptop have not been measured.

To run it from source you need Rust (see `rust-toolchain.toml`), Node and pnpm:

```bash
pnpm install
pnpm tauri dev
```

- Build spec: [`docs/BUILD_SPEC.md`](docs/BUILD_SPEC.md)
- Using an AI assistant (off by default): [`docs/mcp.md`](docs/mcp.md)
- Security: [`SECURITY.md`](SECURITY.md)
- Contributing: [`CONTRIBUTING.md`](CONTRIBUTING.md)
- Licence: Apache-2.0 ([`LICENSE`](LICENSE))
