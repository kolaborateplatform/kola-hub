# Sheets commands

Implemented in `kh_service::sheets`, wrapped in `kh-app/src/sheets_commands.rs`. Types are in
`ui/src/screens/sheets/types.ts`, calls in `ui/src/screens/sheets/api.ts`, browser mock in `ui/src/mock/sheets.ts`.
Nothing here holds a file path. `scripts/check-contract.sh` checks real results against the types.
Rows, columns and sheets count from zero. A cell is `(col, row)`. All edit commands return `SheetsState`.

| Command | Arguments | Result |
|---------|-----------|--------|
| `sheets_files` | `projectId` | `SheetFile[]`: CSV and Excel files at the top of the project |
| `sheets_open` | `projectId`, `fileId` | `SheetsSession` (all sheets of an Excel file) |
| `sheets_close` | `sessionId` | |
| `sheets_discard_changes` | `sessionId` | `SheetsState`, reloaded from the file, recovery file cleared |
| `sheets_state` | `sessionId` | `SheetsState` |
| `sheets_window` | `sessionId`, `sheet`, `row0`, `col0`, `rows`, `cols` | `WindowView` (at most 1,000 rows and 256 columns) |
| `sheets_set_cell` | `sessionId`, `sheet`, `col`, `row`, `input` | `SheetsState`; a leading `=` makes a formula |
| `sheets_copy` | `sessionId`, `sheet`, `range` | `Block` |
| `sheets_paste` | `sessionId`, `sheet`, `col`, `row`, `block` | `SheetsState`; formulas move their relative references |
| `sheets_paste_text` | `sessionId`, `sheet`, `col`, `row`, `rows` (`string[][]`) | `SheetsState`; each piece is read as if typed |
| `sheets_clear` | `sessionId`, `sheet`, `range` | `SheetsState`; number formats stay |
| `sheets_fill` | `sessionId`, `sheet`, `range`, `direction` (`down`, `right`) | `SheetsState` |
| `sheets_insert`, `sheets_delete` | `sessionId`, `sheet`, `axis` (`row`, `column`), `at`, `count` | `SheetsState`; deleted references show `#REF!` |
| `sheets_add_sheet` | `sessionId`, `name` | `SheetsState` (up to 31 characters, none of `[ ] : * ? / \`) |
| `sheets_set_format` | `sessionId`, `sheet`, `range`, `format` (`NumberFormat`) | `SheetsState` |
| `sheets_set_width` | `sessionId`, `sheet`, `col`, `width` (characters) | `SheetsState` |
| `sheets_set_frozen` | `sessionId`, `sheet`, `rows` | `SheetsState` |
| `sheets_undo`, `sheets_redo` | `sessionId` | `SheetsState` |
| `sheets_save_xlsx` | `sessionId` | `SheetsSaved`: `<name> (edited).xlsx` beside the original. Does not clear the unsaved state or the recovery file: a CSV holds one sheet's values only |
| `sheets_save_csv` | `sessionId`, `sheet` | `SheetsSaved`: `<name> (edited).csv` beside the original |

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
- Number formats, column widths and frozen rows already in an Excel file are not read yet (they are written when saved
  from Sheets). `notKept` says so.
- Errors: `too-many-open`, `too-much-memory`, `too-big-for-sheets`, `not-a-table`, `cannot-open`, `locked`, `damaged`,
  `not-xlsx`, `unsupported`, `outside-sheet`, `no-such-sheet`, `bad-sheet-name`, `too-many-sheets`, `text-too-long`,
  `bad-format`, `too-spread-out`, `cannot-save`, `cannot-save-here`, `too-many-copies`, `not-found`, `io`.
