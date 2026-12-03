# Sheets commands

Implemented in `kh_service::sheets`, wrapped in `kh-app/src/sheets_commands.rs`. Types are in
`ui/src/screens/sheets/types.ts`, calls in `ui/src/screens/sheets/api.ts`, browser mock in `ui/src/mock/sheets.ts`.
Nothing here holds a file path. `scripts/check-contract.sh` checks real results against the types.
Rows, columns and sheets count from zero. A cell is `(col, row)`. All edit commands return `SheetsState`.

| Command | Arguments | Result |
|---------|-----------|--------|
| `sheets_files` | `projectId` | `SheetFile[]`: CSV and Excel files at the top of the project |
| `sheets_open` | `projectId`, `fileId` | `SheetsSession` (all sheets of an Excel file) |
| `sheets_close` | `sessionId` | Error `journal-failed` when unsaved edits are only in memory; the workbook stays open |
| `sheets_discard_changes` | `sessionId` | `SheetsState`, reloaded from the file (the last saved copy, if there was a save), recovery file cleared |
| `sheets_state` | `sessionId` | `SheetsState` |
| `sheets_window` | `sessionId`, `sheet`, `row0`, `col0`, `rows`, `cols` | `WindowView` (at most 1,000 rows and 256 columns) |
| `sheets_set_cell` | `sessionId`, `sheet`, `col`, `row`, `input` | `SheetsState`; a leading `=` makes a formula |
| `sheets_copy` | `sessionId`, `sheet`, `range` | `Block` |
| `sheets_paste` | `sessionId`, `sheet`, `col`, `row`, `block` | `SheetsState`; formulas move their relative references |
| `sheets_paste_text` | `sessionId`, `sheet`, `col`, `row`, `rows` (`string[][]`) | `SheetsState`; each piece is read as if typed |
| `sheets_clear` | `sessionId`, `sheet`, `range` | `SheetsState`; number formats stay |
| `sheets_fill` | `sessionId`, `sheet`, `range`, `direction` (`down`, `right`) | `SheetsState` |
| `sheets_replace` | `sessionId`, `sheet`, `range` (`Range` or `null` for the whole sheet), `find`, `with`, `options` (`{ matchCase, wholeCell, formulas }`) | `SheetsReplaced`: `{ state, replaced, skipped }`. Plain text only; formulas are untouched unless `formulas` is set, and a formula whose new text would not calculate is skipped. One undo step |
| `sheets_sort` | `sessionId`, `sheet`, `range`, `by` (column inside the range), `descending`, `header` | `SheetsState`. One undo step. Refused with `sort-changes-formulas` when a formula would read different cells afterwards |
| `sheets_sort_by` | `sessionId`, `sheet`, `range`, `keys` (1 to 5 of `{col, descending}`, columns inside the range, compared in order), `header` | `SheetsState`. One undo step. Equal rows keep their order. Same `sort-changes-formulas` refusal as `sheets_sort` |
| `sheets_filter_view` | `sessionId`, `sheet`, `query` (`header`, `rules` up to 5 of `{col, test}`, `offset`, `count` up to 500, `col0`, `cols` up to 256) | `FilterPage`: `matching`, `scanned`, optional `heading`, and the matching `rows` with their real row numbers. Read only: no edit, no undo step, no dirty flag, never a saved file. Tests are `contains`, `equals`, `greater`, `less`, `blank`, `notBlank`. Refused with `bad-filter` |
| `sheets_insert`, `sheets_delete` | `sessionId`, `sheet`, `axis` (`row`, `column`), `at`, `count` | `SheetsState`; deleted references show `#REF!` |
| `sheets_add_sheet` | `sessionId`, `name` | `SheetsState` (up to 31 characters, none of `[ ] : * ? / \`) |
| `sheets_rename_sheet` | `sessionId`, `sheet`, `name` | `SheetsState`. Same name rules as adding. Formulas on every sheet that read from it are rewritten to the new name. One undo step |
| `sheets_delete_sheet` | `sessionId`, `sheet` | `SheetsState`. Formulas that read from it show `#REF!` (never a number). The last sheet is refused with `last-sheet`. One undo step |
| `sheets_move_sheet` | `sessionId`, `from`, `to` (the place the sheet ends up) | `SheetsState`. Formulas keep reading the same sheets. One undo step |
| `sheets_set_format` | `sessionId`, `sheet`, `range`, `format` (`NumberFormat`) | `SheetsState` |
| `sheets_set_width` | `sessionId`, `sheet`, `col`, `width` (characters) | `SheetsState` |
| `sheets_set_frozen` | `sessionId`, `sheet`, `rows` | `SheetsState` |
| `sheets_undo`, `sheets_redo` | `sessionId` | `SheetsState` |
| `sheets_save_xlsx` | `sessionId` | `SheetsSaved`: `<name> (edited).xlsx` beside the original. The session then starts from the saved copy (see Rules) |
| `sheets_save_csv` | `sessionId`, `sheet` | `SheetsSaved`: `<name> (edited).csv` beside the original. The edits stay unsaved: a CSV holds one sheet's values only |

- `SheetsSession`: `{ sessionId, fileName, format, state, notKept, notices, recoveredEdits }`.
- `SheetsState`: `{ sheets: [{ name, columns, rows, frozenRows }], canUndo, canRedo, dirty, recoveryOn, filledCells }`.
- `SheetsSaved`: `{ file: {id, name}, formulasKeptAsText, notKept, state }`. Show `notKept` before or after saving.
- `WindowView`, `CellView`, `Block`, `Range`, `NumberFormat`: the serde shapes in `kh-sheets` (`model.rs`, `edits.rs`).

## Rules

- At most 2 workbooks are open (`too-many-open`). Sessions draw on the same memory budget as Clean
  (`too-much-memory`). A change that would not fit is taken back and not recorded.
- A CSV file over 40 MB, an Excel file over 25 MB, or a workbook of more than 1,000,000 filled cells is refused with
  `too-big-for-sheets`, and the message points to Clean. `SheetFile.tooBig` lets the screen say so before opening.
- Every edit is written to a recovery file in `.kola-hub/sheets-journal` before the command returns. Opening the same
  file again replays it and reports `recoveredEdits`; the screen should offer `sheets_discard_changes`. The file is
  removed on close when everything was saved. A recovery file made for an older version of the file is ignored.
- Saving always writes a new file (`(edited)`, then `(edited 2)`) and never touches the original. Excel saves keep
  formulas as formulas with their calculated values. A formula that reaches outside the workbook is written as text
  and counted in `formulasKeptAsText`. A CSV save holds one sheet, as values; cells that start with `=`, `+`, `-`
  (unless a plain number) or `@` get a quote in front so another program cannot run them.
- An Excel file's number formats (number, percent, currency such as UGX, date), column widths and frozen rows are read and
  written back. Dates open as real dates and save as Excel dates. A format Sheets cannot show is left plain, and
  `notKept` says so, as it does for frozen columns.
- After `sheets_save_xlsx` the session continues from the saved copy: the recovery file is begun again for it, so a crash
  replays only edits made after the save, and the original file no longer has a recovery file. If a save fails nothing
  changes and every unsaved edit stays in the recovery file.
- Errors: `too-many-open`, `too-much-memory`, `too-big-for-sheets`, `not-a-table`, `cannot-open`, `locked`, `damaged`,
  `not-xlsx`, `unsupported`, `outside-sheet`, `no-such-sheet`, `bad-sheet-name`, `too-many-sheets`, `text-too-long`,
  `bad-format`, `bad-search`, `bad-sort-range`, `sort-changes-formulas`, `too-spread-out`, `cannot-save`, `cannot-save-here`, `too-many-copies`, `not-found`, `io`.
