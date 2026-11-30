# Dashboards commands

Implemented in `kh_service::dashboards`, wrapped in `kh-app/src/dashboards_commands.rs`. Types are in
`ui/src/screens/dashboards/types.ts`, calls in `ui/src/screens/dashboards/api.ts`, browser mock in
`ui/src/mock/dashboards.ts`. Nothing here holds a file path. `scripts/check-contract.sh` checks real results
against the types.

| Command | Arguments | Result |
|---------|-----------|--------|
| `dash_files` | `projectId` | `DashFiles`: `{ tables: [{ id, name, sizeBytes, kind: csv or xlsx }], dashboards: [{ id, name, sizeBytes }] }` |
| `dash_sheets` | `projectId`, `fileId` | sheet names (`string[]`); empty for CSV |
| `dash_open_source` | `projectId`, `fileId`, `sheet` (name or null) | `DashSession`; for Excel, a null sheet means the first |
| `dash_close` | `sessionId` | |
| `dash_state` | `sessionId` | `DashState` |
| `dash_columns` | `sessionId` | `Problems`: `{ missing, repeated }` column names the dashboard needs |
| `dash_new` | `sessionId`, `name` | `DashState`: a blank dashboard, nothing written yet |
| `dash_load` | `sessionId`, `fileId` | `DashState` from a `.khdash` file |
| `dash_set` | `sessionId`, `dashboard` | `DashState`: the edited definition, validated, not written |
| `dash_save` | `sessionId` | `SavedFile` |
| `dash_export_xlsx` | `sessionId` | `SavedFile`: a new `.xlsx` beside the project files |
| `dash_refresh` | `sessionId` | `Evaluation` from `kh_dash`, worked out over the table already held (cheap, used after every edit) |
| `dash_reread` | `sessionId` | `Reread`: reads the source file again and replaces the held table |
| `dash_open_saved` | `projectId`, `fileId` (a `.khdash`) | `DashSession` for the table and sheet the dashboard was saved from, with the dashboard loaded |
| `dash_save_picture` | `kind` (`png` or `svg`), `suggestedName`, `dataBase64` | file name saved, or `null` when the person cancelled |

- `DashSession`: `{ sessionId, sourceName, sheet, rowCount, columns, state, recovered }`. `recovered` is true when `state` holds unsaved changes brought back from the safety copy of the last visit.
- `DashState`: `{ dashboard, file: {id, name} or null, unsaved, problems, journalFailed }`. Every `dash_new` and `dash_set` writes a safety copy under the work folder (one per table and sheet); a save or `dash_load` removes it; `dash_close` keeps it while changes are unsaved. `journalFailed` is true when that copy could not be written.
- `Reread`: `{ reread, problem, rowCount, columns, state }`. `reread` is true only when the file was read again. When false the held table is kept and `problem` says why in plain words. The screen shows "refreshed" only when `reread` is true. Columns the dashboard names that the new table lacks are in `state.problems`.
- Every save writes a small note in the work folder (`dashboard-sources`, ids only) linking the saved file to its table and sheet. `dash_load` writes one for a file that has none. `dash_open_saved` uses it and fails with `source-unknown` (no note) or `source-missing` (table gone or renamed). It fails with `unsaved-dashboard` when the table has an unsaved dashboard kept for it that is not this file; that copy is left in place.
- `dash_export_xlsx` works the numbers out again and writes `<name>.xlsx` (numbered ` 2`, ` 3` when taken, never written over): a `Summary` sheet with the tiles, then one sheet per chart holding its data as shown, with a native chart for every kind except a scatter of more than 2,000 dots or a chart with no data. Combined `Other` (`Earlier` for month and week groups) rows, skipped cells and missing columns are noted in words on the sheet. Text that starts with `=`, `+`, `-` or `@` stays text.
- `dash_save_picture` takes the picture as base64 text (PNG signature or SVG text checked, at most about 36 MB), asks for a place in a native save dialog, and writes a new file there. It never writes over a file (`name-taken`). The reply holds the file name only. The window loads chart pictures from `data:` addresses, which the content policy allows.
- `Dashboard`, `Evaluation`: the serde shapes in `kh-dash` (`definition.rs`, `result.rs`).

## Rules

- At most 3 dashboards are open (`too-many-dashboards`). Each holds its source table in memory, charged to the same memory budget as Clean (`too-much-memory`). Close with `dash_close`.
- A table is read under Clean's limits: a CSV file over 192 MB, an Excel file over 50 MB, or a table over its cell or text limits is refused before it is read in full with `too-big-for-dashboards` ("open it in Clean").
- The first `dash_save` of a dashboard makes `<name>.khdash` (numbered ` 2`, ` 3` when taken). After that each save
  is a new version beside the file, `<name> (saved).khdash`, `<name> (saved 2).khdash`. No file is written over.
- A column the table lacks is named in `problems` and in the `Evaluation`; what needs it is not drawn. Nothing is guessed.
- Errors: `not-a-table`, `not-a-dashboard`, `cannot-open`, `dashboard-unreadable`, `dashboard-invalid`,
  `dashboard-too-large`, `newer-version`, `too-big-for-dashboards`, `too-much-memory`, `source-unknown`, `source-missing`, `unsaved-dashboard`, `bad-picture`, `picture-too-big`, `name-taken`, `too-many-dashboards`, `too-many-copies`, `not-found`, `io`.
