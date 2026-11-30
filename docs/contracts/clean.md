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

## More steps

These steps are added with `clean_add_step` like the older ones. Each is bounded, runs on text only and never
changes the original file. A step list that holds them still has `version` 2: an older app refuses such a list as
unreadable and never reads it wrongly. Limits are checked when a step is added, previewed or loaded, and a step
that breaks one fails with code `bad-step` and a plain sentence.

| `type` | Fields | What it does |
|--------|--------|--------------|
| `splitColumn` | `column`, `separator`, `parts` | Cuts at a plain text separator into 2 to 10 new columns named `column 1`, `column 2`, and so on, beside the original, which stays. Pieces are trimmed. Extra pieces stay in the last one. |
| `joinColumns` | `columns` (2 to 10), `separator`, `name` | Joins columns into one new column placed after the last one joined. Empty cells are left out. The columns stay. |
| `findReplace` | `column`, `find`, `replace`, `matchCase` | Plain text only, no patterns. `find` is not empty and at most 200 bytes. A cell that would grow past 1 MiB is left as it was. |
| `fillEmpty` | `column`, `value` | Puts `value` in empty cells and settles any flag on them. |
| `changeCase` | `column`, `style` (`upper`, `lower`, `title`) | Changes letters. |
| `removeColumn` | `column` | Takes a column out. The last column cannot be removed. |
| `moveColumn` | `column`, `before` | Stands the column before `before`, or at the end when `before` is null. |
| `keepRows` | `column`, `test` | Removes rows that fail the test. `test.kind` is `equals`, `contains` (both with `text`, `matchCase`), `isEmpty` or `numberRange` (`min`, `max`, both included, empty means no limit, at least one given). |
| `flagOutsideRange` | `column`, `min`, `max` | Marks numbers outside the range for a person (reason `outsideRange`). Nothing is changed. Text and empty cells are not marked. |

A step that names a column made by an earlier step (such as `place 1`) is found when a list is run on another file, and the
column check reports only columns the new file really needs. A preview of a step that changes columns keeps one cell per
column before the step: a removed column shows as emptied, the cut column shows its pieces joined by ` | `, and the first
column of a join shows the joined text. `newColumns` lists the columns after the step.

## Open after saving

The interface offers buttons beside a saved copy to open it in Sheets, Dashboards or Annotate, using the id that
`clean_save` returns. No new command is needed.
