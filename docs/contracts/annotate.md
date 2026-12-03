# Annotate commands

Same rules as `docs/contracts/app.md`: `camelCase`, no paths in any result, failures are `{ code, message }`.
Types are in `ui/src/screens/annotate/types.ts` and are checked against real results by `scripts/check-contract.sh`.
Calls are in `ui/src/screens/annotate/api.ts`. A command that opens a dialog returns `null` when the person cancels.

One session per open project (at most 3). Opening the same project again returns the same session. The labels
live in the project's own database, and every label is saved the moment it is given, so closing loses nothing.
A set is a table column turned into records. `setId` and `reviewId` are numbers that are only meaningful inside one project.

| Command | Arguments | Result |
|---------|-----------|--------|
| `annotate_open` | `projectId` | `AnnotateSession` `{ sessionId, sets: SetInfo[] }` |
| `annotate_close` | `sessionId` | |
| `annotate_sets` | `sessionId` | `SetInfo[]` |
| `annotate_file_columns` | `sessionId`, `fileId`, `sheet?` | `FileColumns` `{ fileName, sheets, sheet, columns, rowCount }`, for picking the sheet and text column |
| `annotate_create_set` | `sessionId`, `fileId`, `sheet?`, `column` (index), `spec` | `SetInfo` |
| `annotate_update_set` | `sessionId`, `setId`, `spec` | `SetInfo` |
| `annotate_delete_set` | `sessionId`, `setId` | |
| `annotate_queue` | `sessionId`, `setId` | `QueueView` |
| `annotate_label` | `sessionId`, `setId`, `key` (1 to 9) | `QueueView` |
| `annotate_skip`, `annotate_toggle_flag`, `annotate_undo`, `annotate_redo` | `sessionId`, `setId` | `QueueView` |
| `annotate_move_to` | `sessionId`, `setId`, `index` | `QueueView` |
| `annotate_move_by` | `sessionId`, `setId`, `delta` | `QueueView` |
| `annotate_records` | `sessionId`, `setId`, `start`, `count` (at most 500) | `RecordView[]` |
| `annotate_pack_make` | `sessionId`, `setId` | `ExportedFile` or null (choose where to save) |
| `annotate_pack_open` | `sessionId`, `labeller` | `SetInfo` or null (choose a pack) |
| `annotate_labels_save` | `sessionId`, `setId` | `ExportedFile` or null (choose where to save) |
| `annotate_labels_load` | `sessionId`, `setId` | `LabelsReport` or null (choose a labels file) |
| `annotate_reviews` | `sessionId`, `setId` | `ReviewInfo[]` |
| `annotate_delete_review` | `sessionId`, `reviewId` | |
| `annotate_agreement` | `sessionId`, `reviewId` | `Agreement` |
| `annotate_disagreements` | `sessionId`, `reviewId`, `offset`, `limit` (at most 500) | `DisagreementPage` |
| `annotate_decide` | `sessionId`, `reviewId`, `index`, `choice`, `otherLabels`, `decidedBy` | `Decision` |
| `annotate_clear_decision` | `sessionId`, `reviewId`, `index` | |
| `annotate_export` | `sessionId`, `setId`, `format` (`csv` or `jsonl`), `options` | `ExportedFile` or null (choose where to save) |

`options` is `{ review?, keepLabeller?, onlyAgreed? }`. `choice` is `labellerA`, `labellerB` or `other`.

## Rules

- Packs, labels files and exports are always new files. If the chosen name is taken the command fails with
  `file-exists` and nothing is changed. They are written to a temporary file first and given their name last.
- Packs and labels files are read with size limits. A file that is not one of ours fails with `wrong-file`.
  Entries that do not match the records are listed in `LabelsReport.rejected`, not used.
- Once a label has been given, its number key and name are fixed: it cannot be removed, renamed to another word,
  or moved to another key (`invalid`). Case, spaces, description and colour may change. Labels files are matched by number
  key, so this keeps other people's files meaning what they said.
- Error codes: `invalid`, `too-large`, `wrong-file`, `not-found`, `file-exists`, `not-a-file`, `io`,
  `newer-version`, `annotate-database`, `annotate-too-many-open`, `cannot-open`. Messages are plain English and name no folder.
