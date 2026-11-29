# Clean: Excel files, typed fixes, notices and memory

Extends the Clean commands in `docs/contracts/app.md`. Nothing here holds a file path.

## Opening

`clean_open(projectId, fileId, sheet?)` opens `.csv` and `.xlsx` files. The file's extension decides how it is read.
An Excel file opens on its first sheet, or on `sheet` when given. `sheet` is ignored for CSV. Names come from the
`sheets` list of the result, so the interface never has to guess one. To change sheet, close the session and open again.

`CleanSession` adds:

| Field | Meaning |
|-------|---------|
| `format` | `csv` or `xlsx` |
| `sheets` | every sheet name in order, empty for CSV |
| `sheet` | the sheet that is open, null for CSV |
| `notKept` | plain sentences: what a cleaned copy will not hold (macros, charts, pictures, comments, pivot tables; colours, fonts and widths always) |
| `notices` | plain sentences about how a CSV was read: renamed column names, blank lines left out, short rows padded, Windows-1252 text, replaced characters, a file cut short |

`notices` is empty when nothing was changed. Excel files report no `notices`: renamed column names are not counted for them yet.

Errors (stable `code`): `locked`, `not-xlsx`, `damaged`, `too-large`, `unsupported`, `no-such-sheet`, `empty-sheet`,
`too-much-memory`, plus the existing ones. Every error has a plain message.

## Saving

`clean_save(sessionId, format?)` returns `CleanSaved`: `{ id, name, note }`, a new file beside the original. `format` is
`csv` or `xlsx`; left out, the copy is the same kind as the original. An Excel original gives `name (cleaned).xlsx`
written with the Excel writer: one sheet named like the open sheet, column names first, numbers and `YYYY-MM-DD` dates
typed only when writing them back gives the same text, so codes with leading zeros, long digit strings and text that
starts with `=` stay text. `note` says what the copy leaves out (colours, fonts, widths, other sheets) when the original
is a workbook, and is null for a CSV original. Choosing `csv` for a workbook gives `name (cleaned).csv`. The original is
never written to.

## Typed fixes

`clean_fix_cell(sessionId, row, column, value)` takes `row` and `column` of the table the person sees. It adds a step
`{ type: "setCell", sourceRow, column, value }` to the end of the list, so the fix follows its source row when other
steps are added, moved, switched off or removed, is saved with the steps, and is undone by undo. Typing again into
the same cell replaces the earlier fix. Fixes are left out when the steps are used on another file (`clean_reuse`).
Limits: 200 steps and 1,000 fixes per file, and the saved text size limit.

## Memory

All open sessions share 400 MiB for their tables (as read plus the cleaned copy). `clean_open`, or a step that makes
the cleaned copy bigger, fails with `too-much-memory` and changes nothing. One table may hold at most 192 MiB of
cell text. At most 3 sessions are open at once.
