# Slides commands

Added to the commands in `docs/contracts/app.md`. Types are in `ui/src/screens/slides/types.ts`, calls in
`ui/src/screens/slides/api.ts`, results come from `kh_service::slides`. Nothing here holds a file path. Failures
return `{ code, message }`. `scripts/check-contract.sh` type checks real results against the interface types.

A deck is an ordinary file ending in `.khslides` (the deck as JSON, at most 4 MiB). Slide numbers count from 0.

| Command | Arguments | Result |
|---------|-----------|--------|
| `slides_list` | `projectId` | `DeckRow[]`: decks at the top of the folder |
| `slides_list_pictures` | `projectId` | `PictureRow[]`: PNG and JPEG files at the top of the folder |
| `slides_list_powerpoint` | `projectId` | `DeckRow[]`: `.pptx` files at the top of the folder |
| `slides_import_pptx` | `projectId`, `fileId` | `PptxImportView`: `{ file, slides, leftOut }`. Reads the text, tables and speaker notes of a `.pptx` into a new `Name.khslides` (then `Name 2.khslides`), never over a file and never touching the PowerPoint file. `leftOut` is `{ kind, count }[]` (kinds in `ui/.../slides/types.ts`). Errors: `not-a-powerpoint`, `pptx-unreadable` (not a zip, old `.ppt`, password protected, over a size limit, no readable slide) |
| `slides_create` | `projectId`, `title` | `SavedDeckFile`: a new `Title.khslides` (then `Title 2.khslides`), never over a file |
| `slides_open` | `projectId`, `fileId` | `DeckOpened` |
| `slides_close` | `sessionId` | |
| `slides_state` | `sessionId` | `DeckState` |
| `slides_apply` | `sessionId`, `command` | `DeckState` |
| `slides_undo`, `slides_redo` | `sessionId` | `DeckState` (nothing to do is not an error) |
| `slides_add_picture` | `sessionId`, `index`, `fileId`, `alt` | `DeckState`; the slide becomes a picture slide |
| `slides_picture_data` | `sessionId`, `pictureId` | `PictureData`: `{ mime, base64 }` of a picture the deck uses, to draw it; `not-found` for any other id |
| `slides_dashboard_charts` | `projectId`, `fileId` | `ChartChoice[]`: `{ index, title, usable }` for each chart of a saved dashboard, worked out from its table as it is now |
| `slides_add_chart` | `sessionId`, `projectId`, `fileId`, `chart`, `after` | `ChartAdded`: `{ state, notice }`. A table slide with a copy of the chart numbers goes after slide `after` (one undo step). `notice` is set when the table was cut to the table limits; `chart-empty` when the chart has no numbers |
| `slides_save` | `sessionId` | `SavedDeckFile`: `Name (saved).khslides`, then `(saved 2)`; the opened file is not touched |
| `slides_export` | `sessionId` | `ExportView`: a new `Name.pptx`, then `Name 2.pptx`, beside the deck |

`command` is `{ kind, ... }` with `kind` one of `addSlide {index|null, layout}`, `insertSlide {index|null, slide}`, `removeSlide {index}`,
`copySlide {index}`, `moveSlide {from, to}`, `setSlide {index, slide}`, `setTitle {title}`. A refused command changes
nothing, not even the undo history. Layouts: `title`, `bullets`, `twoColumns`, `table`, `picture`.

## Rules

- At most 3 decks open (`too-many-open`). The same file cannot be open twice (`already-open`).
- Every change is also written to a safety copy in the project's `.kola-hub/slides-journal/`. Opening a deck whose
  safety copy differs brings the changes back (`recovered: true`, `unsaved: true`). Saving removes the safety copy.
  If it cannot be written, `journalFailed` is true and the screen should say so.
- A picture is named by the id of its project file, so it is found again after the deck is reopened. A picture file
  that is gone or unusable is flagged per slide with `pictureMissing`; export still works and counts it in
  `picturesMissing`. At most 50 different pictures per deck, 8 MiB each, 40 MiB in one export.
- `fit` on each slide gives the text sizes chosen and `overflow` when the text is too long even at the smallest size.
- Error codes: `bad-title`, `not-a-deck`, `deck-unreadable`, `deck-damaged`, `newer-version`, `too-big`,
  `last-slide`, `no-such-slide`, `bad-picture`, `too-many-pictures`, `already-open`, `too-many-open`,
  `too-many-copies`, `not-found`, `io`, `not-a-powerpoint`, `pptx-unreadable`.
- Opening a `.pptx` keeps text, tables (the first on a slide) and speaker notes. Pictures, charts, shapes, colours, fonts,
  bold and italic, animations and comments are not kept and are counted in `leftOut`. Text over a slide limit is cut and
  counted, never dropped quietly. The file is read with the Word reader's limits: 100 MB, 2,000 parts, 160 MB unpacked,
  32 MB per XML part, 200 to 1 packing ratio, no document type, 64 levels deep. Links that leave the file are never
  followed and pictures are never unpacked. A slide that is not good XML is skipped and counted (`skippedSlides`).
