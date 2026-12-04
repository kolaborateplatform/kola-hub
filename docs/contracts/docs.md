# Docs commands

Commands for the Docs screen. Arguments and results use `camelCase`. Nothing holds a file path. The shapes are in
`ui/src/screens/docs/types.ts` and are checked against real results by `scripts/check-contract.sh`. Calls are in
`ui/src/screens/docs/api.ts`. A browser mock is in `ui/src/mock/docs.ts`.

The screen edits the document model (`Document`: blocks and spans), not Markdown text. Markdown is only the file
format. Errors are `{ code, message }`. Codes from the engine start with `docs-`.

| Command | Arguments | Result |
|---------|-----------|--------|
| `docs_list` | `projectId` | `DocRow[]`: Markdown documents and Word files at the top of the project |
| `docs_create` | `projectId`, `name`, `template?` | `SavedFile`: a new `.md` file (`blank`, `report`, `minutes`, or `letter`); a taken name gets `2`, `3`, and so on |
| `docs_open` | `projectId`, `fileId` | `DocSessionView` (includes `droppedMarks` when unsupported Markdown marks were found); at most 3 documents open |
| `docs_close` | `sessionId` | writes the journal first when it is behind; if that fails the document stays open and the error `journal-failed` is returned |
| `docs_set` | `sessionId`, `document` | `DocChange`: the whole model replaces the old one and one undo step is kept |
| `docs_checkpoint` | `sessionId` | writes the crash journal now |
| `docs_undo`, `docs_redo` | `sessionId` | `DocChange` |
| `docs_discard_changes` | `sessionId` | `DocChange`: drops unsaved edits and the journal, shows the saved file |
| `docs_save` | `sessionId` | `DocSaved`: a new version `name (edited).md` beside the file |
| `docs_find` | `sessionId`, `query`, `options` | `FindMatch[]`, at most 10,000 |
| `docs_replace_all` | `sessionId`, `query`, `with`, `options` | `ReplaceResult` |
| `docs_replace_one` | `sessionId`, `query`, `with`, `options`, `ordinal` | `ReplaceResult` |
| `docs_picture_files` | `projectId` | `PictureRow[]`: PNG, JPEG and GIF files in the project (top folder and subfolders, up to 4 levels deep, skipping hidden folders and links) |
| `docs_picture` | `sessionId`, `fileId`, `alt` | a `picture` `Block` to put in the model with `docs_set` |
| `docs_picture_data` | `sessionId`, `name` | `PictureData`: base64 bytes to draw a picture block, at most 10 MB |
| `docs_table_files` | `projectId` | `TableFileRow[]`: CSV and Excel (`.xlsx`) files at the top of the project |
| `docs_table_info` | `projectId`, `fileId`, `sheet?` | `TableSourceInfo`: sheet names, column headers, row count and copy limits (200 rows, 12 columns) |
| `docs_table_from_file` | `sessionId`, `fileId`, `sheet?`, `columns` | `TableInsertBlock`: a copied `table` `Block` (at most 200 rows and 12 columns) to put in the model with `docs_set` |
| `docs_import_word` | `projectId`, `fileId` | `ImportReport`: a new `.md` file, pictures in a new `<name>-pictures` folder |
| `docs_export_word` | `sessionId` | `ExportReport`: a new `.docx` beside the document, with page numbers in the footer, from the model as it is now |

## Rules

- Nothing is written over an existing file. Save, create, import and export pick a free name beside the others.
  All writes are atomic.
- `docs_set` and the replace commands return the document in canonical shape (empty blocks removed, equal
  neighbouring text joined, tables squared). A screen that wants to keep what the person typed exactly should call
  `docs_set` when typing pauses, not on every key.
- Crash journal: after each change the model is written to `.kola-hub/docs-journal/` (at most every 2 seconds;
  `docs_checkpoint` forces it). Opening a file with a journal made for the same saved file returns that text with
  `state.recovered = true`. A journal for an older file is dropped. Saving removes it. `docs_close` keeps it when
  edits are unsaved.
- Undo keeps at most 50 steps and about 64 MB of copies. A document over 16 MB or 200,000 blocks is refused with
  `docs-tooLarge`.
- Picture blocks name a project file relative to the project. `docs_picture_data` only reads project files, only
  PNG, JPEG or GIF, and refuses names with `..`, drives or the work folder.
- `LeftOut` lists what a Word file had that Docs does not keep (`kind`, `count`). `skippedPictures` lists picture
  names that could not go into the Word file; their description is written instead.
