# Design commands (Posters)

Added to the commands in `app.md`. Types are in `ui/src/screens/posters/types.ts`, calls in
`ui/src/screens/posters/api.ts`, results come from `kh_service::design`, rules from `kh_design`. Nothing here holds a
file path. Failures return `{ code, message }`. `scripts/check-contract.sh` type checks real results against the
interface types.

A design is an ordinary file ending in `.khdesign`: the `Design` type as JSON, at most 4 MiB. A design has one page.

## Units and page

Positions and sizes are whole numbers of tenths of a millimetre, from the top left of the page.

| `size` | Portrait | Landscape |
|--------|----------|-----------|
| `a5` | 1480 x 2100 | 2100 x 1480 |
| `a4` | 2100 x 2970 | 2970 x 2100 |
| `a3` | 2970 x 4200 | 4200 x 2970 |
| `square` | 2000 x 2000 | 2000 x 2000 |

Paper sizes are saved as PNG at 300 dots per inch (`pixels = units * 300 / 254`, rounded). `square` is saved at
1080 x 1080.

Colours are names, never codes: `green`, `greenDark`, `greenLight`, `grey`, `yellow`, `white`, `black`. A shape's
`fill` or `stroke` may be `null` (none).

## Items

Every item has `id`, `x`, `y`, `w`, `h` and a `kind`. Items are drawn in list order, so the last one is in front.

| `kind` | Extra fields |
|--------|--------------|
| `text` | `text` (new lines kept; long lines wrap to `w`), `size` (letter height in units), `bold`, `align` (`left`, `center`, `right`), `color` |
| `rect`, `ellipse` | `fill`, `stroke`, `strokeWidth` |
| `line` | `color`, `strokeWidth`, `flip`. From (`x`, `y`) to (`x+w`, `y+h`), or from (`x`, `y+h`) to (`x+w`, `y`) when `flip` |
| `picture` | `pictureId` (a project file id), `alt`, `fit` (`cover` or `contain`) |

## Commands

| Command | Arguments | Result |
|---------|-----------|--------|
| `design_list` | `projectId` | `DesignRow[]`: designs at the top of the folder |
| `design_list_pictures` | `projectId` | `PictureRow[]`: PNG and JPEG files at the top of the folder |
| `design_create` | `projectId`, `title`, `template` | `SavedDesignFile`: a new `Title.khdesign` (then `Title 2.khdesign`). `template` is `blank`, `poster`, `flyer`, `certificate` or `social` |
| `design_open` | `projectId`, `fileId` | `DesignOpened` |
| `design_close` | `sessionId` | |
| `design_state` | `sessionId` | `DesignState` |
| `design_apply` | `sessionId`, `command` | `DesignState` |
| `design_undo`, `design_redo` | `sessionId` | `DesignState` (nothing to do is not an error) |
| `design_add_picture` | `sessionId`, `fileId`, `alt` | `DesignState` with a new picture item in the middle of the page, in front, keeping the picture's shape |
| `design_picture_data` | `sessionId`, `pictureId` | `PictureData` of a picture the design uses; `not-found` for any other id |
| `design_save` | `sessionId` | `SavedDesignFile`: `Name (saved).khdesign`, then `(saved 2)`; the opened file is not touched |
| `design_save_picture` | `sessionId`, `dataBase64` | `SavedDesignFile`: a new `Name.png`, then `Name 2.png`, beside the design. PNG signature checked, at most 48 MiB decoded |
| `design_pdf_begin` | `sessionId`, `pages` | Starts one PDF of 1 to 500 pages for this design. A PDF already being made for it is dropped |
| `design_pdf_page` | `sessionId`, `dataBase64` | Adds the next page, a JPEG picture of the whole page. Returns the number of pages added |
| `design_pdf_finish` | `sessionId` | `SavedDesignFile`: a new `Name.pdf`, then `Name 2.pdf`, beside the design. Needs exactly the announced number of pages |
| `design_pdf_cancel` | `sessionId` | Drops the PDF being made (nothing to drop is not an error) |
| `design_table` | `projectId`, `fileId`, `sheet` (or `null`) | `DesignTable`: sheet names (empty for CSV), column names and up to 500 rows of a CSV or Excel file, for certificates in bulk; `truncated` when there were more |

`command` is `{ kind, ... }`: `addItem {item}` (its `id` is replaced), `setItem {id, item}` (the id stays),
`removeItem {id}`, `copyItem {id}` (placed 50 units down and right, in front), `orderItem {id, to}` with `to` one of
`front`, `back`, `forward`, `backward`, `setPage {size, landscape, background}`, `setTitle {title}`. A refused command
changes nothing, not even the undo history.

## Limits

200 items; 2,000 characters of text per item; title and `alt` as in Slides (120 and 300); `x` and `y` from -10000 to
10000; `w` and `h` from 1 to 10000 (a `line` may have one of them 0, not both); text `size` 20 to 2000;
`strokeWidth` 0 to 200; 100 undo steps; table cells cut at 300 characters, at most 50 columns.

## Rules

- At most 3 designs open (`too-many-open`). The same file cannot be open twice (`already-open`).
- Every change is also written to a safety copy in `.kola-hub/design-journal/`, handled exactly as in Slides.
- Pictures follow the Slides rules: PNG or JPEG, 8 MiB each, at most 50 different ones per design. A picture file
  that is gone or unusable is flagged on its item (`pictureMissing`).
- Unlike Slides, an export is refused when any picture on the page cannot be shown (missing, unusable, or over 40 MiB
  of pictures together). The window chooses that item and says so, so no certificate prints with a gap.
- The window draws the page as SVG and makes the PNG from that same SVG, with the font and pictures inside it as
  `data:` addresses. The content policy refuses network requests, so the font bytes come from a module built into the
  interface.
- PDF: the app writes the file itself, with no print window. Each page is one picture at the PNG size of the page, and
  the PDF page is the exact paper size (`points = units * 72 / 254`; `square` is 200 mm). Text in the PDF cannot be
  selected. A JPEG page must have three colour channels, sides of at most 8,000 pixels, at most 40 million pixels and
  16 MiB; one PDF at most 512 MiB. Pages are written to a working file in `.kola-hub/` as they arrive and the finished
  file appears whole, never over another file. Closing the design or the app drops an unfinished PDF.
- Bulk certificates: text may hold `{Column name}`. The window fills each row in, draws one page per row and sends the
  pages one at a time. Nothing about the rows is stored in the design.
- Error codes: `bad-title`, `not-a-design`, `design-unreadable`, `design-damaged`, `newer-version`, `too-big`,
  `no-such-item`, `bad-picture`, `too-many-pictures`, `already-open`, `too-many-open`, `too-many-copies`,
  `bad-table`, `no-pdf`, `pdf-incomplete`, `not-found`, `io`.
