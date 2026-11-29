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
| `dash_refresh` | `sessionId` | `Evaluation` from `kh_dash` |

- `DashSession`: `{ sessionId, sourceName, sheet, rowCount, columns, state, recovered }`. `recovered` is true when `state` holds unsaved changes brought back from the safety copy of the last visit.
- `DashState`: `{ dashboard, file: {id, name} or null, unsaved, problems, journalFailed }`. Every `dash_new` and `dash_set` writes a safety copy under the work folder (one per table and sheet); a save or `dash_load` removes it; `dash_close` keeps it while changes are unsaved. `journalFailed` is true when that copy could not be written.
- `Dashboard`, `Evaluation`: the serde shapes in `kh-dash` (`definition.rs`, `result.rs`).

## Rules

- At most 3 dashboards are open (`too-many-dashboards`). Each holds its source table in memory. Close with `dash_close`.
- The first `dash_save` of a dashboard makes `<name>.khdash` (numbered ` 2`, ` 3` when taken). After that each save
  is a new version beside the file, `<name> (saved).khdash`, `<name> (saved 2).khdash`. No file is written over.
- A column the table lacks is named in `problems` and in the `Evaluation`; what needs it is not drawn. Nothing is guessed.
- Errors: `not-a-table`, `not-a-dashboard`, `cannot-open`, `dashboard-unreadable`, `dashboard-invalid`,
  `dashboard-too-large`, `newer-version`, `too-many-dashboards`, `too-many-copies`, `not-found`, `io`.
