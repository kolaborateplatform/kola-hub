# Plan: build out all six tools

A seventh tool, Posters, was added on 1 December 2026. Its plan is `design.md`.

Written 29 November 2026. Scope was widened by a maintainer on that date (spec decisions 12 and 13). This file says
what "built" means for each tool, in what order, and how we prove it. If it disagrees with `docs/BUILD_SPEC.md`,
the spec wins.

## How to read the lists

- **Must**: the tool is not shipped in a test build without it.
- **Should**: built in this sprint if the Musts are proven.
- **Later**: not in this sprint. Do not start it.

A tool whose Musts are not all proven stays on a "not built yet" screen. A half tool that loses work is worse than
no tool.

## Starting point

| Area | State |
|------|-------|
| Foundations | Store, backup, settings, window shell, MCP server, Windows and macOS test installers |
| Clean | Works for CSV. Tried by hand on macOS only |
| Annotate | One-line crate and a placeholder screen |
| Update check | One-line crate when this plan was written. Built on 30 November 2026 at a maintainer's request (spec section 9) |
| Sheets, Docs, Slides, Dashboards | Not started |
| Windows | Automated checks only. Idle memory measured at about 313 to 325 MB against a 150 MB budget |

## Shared work first

Nothing else fans out until these are on `main`. Each is one pull request.

| Id | Work | Proof |
|----|------|-------|
| F1 | Tool registration: rail, routes, shortcuts, one command module per tool in `kh-app` and `kh-service`, one folder per tool in `ui/src/screens`, string catalogue, mock and styles split per tool so parallel work does not collide | Existing tests and `check-contract.sh` pass, every tool has a placeholder route |
| F2 | `kh-formats` XLSX reader with zip limits (entry count, unpacked size, ratio, row and column caps). No macros, no external links | Hostile file tests, property tests, round trip with F3 |
| F3 | Vendor the XLSX writer from `hq-suite-xlsx`, with charts, brand shade series colours, formula injection guard | Written files read back; opened in Excel or LibreOffice by hand |
| F4 | Vendor `hq-suite-calc` as `kh-calc`, with provenance rows and licence notices | Its own tests pass here; privacy and file size checks pass |
| F5 | Chart drawing in `ui/` (SVG, no chart library): bar, stacked bar, line, area, pie, donut, scatter. Brand shades with labels and patterns | Same data drawn on screen and in the exported file |
| F6 | Budget checks: benchmark and installed size jobs in CI, bench mode behind a build feature | A deliberate regression fails the job |

## File rules for editing tools

- A file the person opened and Kola Hub did not create is never written to. Saving writes `name (edited).ext`
  beside it, then keeps saving to that new file.
- **Proposed, needs a maintainer's yes:** a file Kola Hub created is saved in place (atomic), and the previous
  version goes to the content store so it can be restored. Until confirmed, build the safer form: every explicit
  save writes a new version beside the last one.
- Unsaved edits go to a journal in `.kola-hub/` after each change and are replayed after a crash.
- Before saving an imported file in a way that drops something (styles, comments, macros, pictures), say what will
  be lost in plain words.

## Clean (finish it)

Must:
- Open and save `.xlsx`, with a sheet picker.
- Fix header names (empty and repeated), count skipped blank lines, read Windows-1252 text.
- Typed cell fixes become a step tied to the source row, so changing other steps keeps them.
- Duplicate preview that checks the whole table, long values readable from the keyboard.
- Large files: first screen before the whole read finishes, progress, cancel, one copy of the data where possible,
  table limit that fits the memory budget.
- The acceptance test in spec 7.1, run against both CSV and XLSX.

Should: split a column, join columns, find and replace plain text, fill empty cells, change letter case, remove or
move a column, flag numbers outside a range, keep only rows that match. Buttons to open the result in Sheets,
Dashboards or Annotate.

Later: joins across files, pivot tables, regular expressions, formulas.

## Sheets (`kh-sheets` over `kh-calc`)

Job: open a spreadsheet, change it, add formulas, save it.

Must:
- Open CSV and XLSX (several sheets). Save beside as XLSX or CSV.
- Grid with cell and range selection, typing, copy, paste, fill down with moving references, undo and redo.
- Formulas from `kh-calc`. A formula it cannot calculate shows as such and is written back unchanged. It never
  shows a guessed number.
- Insert and delete rows and columns with references updated. Number formats including UGX. Column widths and a
  frozen header row.
- Limit: 1,000,000 filled cells per workbook. Larger files are sent to Clean with a plain message.

Should: sort and filter view, whole column references, `SUMPRODUCT` and `CHOOSE`, find and replace, a chart from a
selection.

Later: pivot tables, array results, conditional formatting, cell styling, macros (never).

Proposed budgets: open 100,000 cells in 2 s; recalculate 100,000 formulas in 1 s; key press to screen 50 ms.

Proof: invented workbooks with known answers, a written match rate for the function list, cycle and deep chain
tests, round trip tests, a kill-during-edit test.

## Dashboards (`kh-dash`)

Job: turn a cleaned table into a one-page view of numbers and charts.

Must:
- Pick a CSV or XLSX table. Number tiles (sum, count, average, smallest, largest, middle value).
- Group by a column and by month or week. Filters. Charts from F5.
- Saved as an ordinary file in the project folder. Reopens, refreshes from the source, and names missing columns
  instead of guessing.
- Save a chart or the page as a picture, and print through the system print window.

Should: export to XLSX with native charts, several tables on one page, send a chart to Slides.

Later: live connections, maps, joins between tables.

Proposed budget: refresh a 100,000 row dashboard in 1 s.

Proof: fixtures with hand-checked totals; each tile and chart value compared with them.

## Docs (`kh-docs` over vendored `hq-suite-md`)

Job: write a report that reads well and can be handed to someone.

Must:
- Headings, bold, italic, lists, tables, pictures from the project, links (shown, never fetched), page breaks.
- The file on disk is Markdown. People never need to see the marks.
- Outline, find and replace, word count, undo and redo, crash journal.
- Save a Word file (a small writer of our own), and print or save as PDF through the system print window.

Should: open a Word file (text, headings, lists, tables, pictures) with a list of what was left out; insert a
chart or table from Sheets or Dashboards; two or three page templates.

Later: tracked changes, comments, exact page layout.

Proposed budget: open and type in a 100 page document with no pause over 50 ms.

Proof: round trips (Markdown, Word out, Word in), hostile file tests, opened by hand in Word or LibreOffice.

## Slides (`kh-slides` over vendored `hq-suite-slides`)

Job: build a short deck and show it.

Must:
- Layouts: title, bullets, two columns, table, picture. Add, remove, copy and reorder slides. Speaker notes.
- Present full screen with the keyboard.
- Save `.pptx` and print or save as PDF.
- The writer's one dependency on `hq-export` (its Markdown reader) is replaced here. `hq-export` is not copied.

Should: chart slides from Dashboards, open the text of a `.pptx`.

Later: animations, transitions, free drawing, themes beyond the brand one.

Proof: written files opened by hand in PowerPoint or LibreOffice; layout tests at 1366 by 768.

## Annotate (`kh-annotate`)

Spec 7.2 is the definition.

Must: text records only: set up, label with the keyboard, copy for a second labeller, review with agreement and
kappa, export CSV and JSON Lines. Kill-during-labelling test and the 30 ms budget.

Should: nothing extra before the Musts are walked in the real window.

Later: image boxes (after text is proven), shapes, auto labelling.

## Speed and memory (all tools)

1. Measure private memory on Windows, not summed working sets, then cut: load each tool screen only when opened,
   trim web view features, release closed sessions.
2. Find the cause of the 28 second first launch.
3. Own scroll mapping for grids over a million rows.
4. Register folder listings in one database write.
5. Report installer and installed size in every pull request that adds a dependency. Installed budget: 60 MB for
   all tools (Proposed).

## Order

| Wave | Work |
|------|------|
| 0 | This plan, then F1 to F4 |
| 1 | Clean engine and screens; Sheets and Dashboards engines; F5; speed and memory measurements |
| 2 | Sheets and Dashboards screens; Docs and Slides engines; Annotate engine |
| 3 | Docs, Slides and Annotate screens; AI server tools for the new modules |
| 4 | Hostile file pass, budgets, walk every tool in the real window on macOS, Windows installer check, test release |

## Done means

For each pull request: format, Clippy, tests, `cargo deny`, privacy check and file size check pass; CI is green on
Windows; someone other than the author reviewed the diff and every confirmed finding is closed.

For each tool: its Musts have tests, it was walked in the real window (not only the browser mock), its numbers are
in `docs/benchmarks/`, and anything unproven is written down in `docs/techdebt/`. Windows on a real low-end laptop
stays unproven until a maintainer runs it.
