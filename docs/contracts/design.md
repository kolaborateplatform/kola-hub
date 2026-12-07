# Design commands (Posters)

Added to the commands in `app.md`. Types are in `ui/src/screens/posters/types.ts`, calls in
`ui/src/screens/posters/api.ts`, results come from `kh_service::design`, rules from `kh_design`. Nothing here holds a
file path. Failures return `{ code, message }`. `scripts/check-contract.sh` type checks real results against the
interface types.

A design is an ordinary file ending in `.khdesign`: the `Design` type as JSON, at most 4 MiB. A design has one or
more pages (`pages`).

## Page sizes

| `size` | Portrait | Landscape |
|--------|----------|-----------|
| `a5` | 1480 x 2100 | 2100 x 1480 |
| `a4` | 2100 x 2970 | 2970 x 2100 |
| `a3` | 2970 x 4200 | 4200 x 2970 |
| `square` | 2000 x 2000 | 2000 x 2000 |

Paper sizes are saved as PNG at 300 dots per inch (`pixels = units * 300 / 254`, rounded). `square` is saved at
1080 x 1080.

## File format version 2

`version` is 2. A version 1 file (one page, with `size`, `landscape`, `background` and `items` at the top) still opens:
it becomes a design with one page and the same items, in memory only. Opening never writes. The opened file is not
touched; saving writes a new file beside it, which is version 2. A file with a newer `version` is refused
(`newer-version`).

A design has `title` and `pages`. A page has `id`, `name` (may be empty), `size`, `landscape`, `background` and `items`.
Page ids are unique in the design. Item ids are unique in the whole design, across pages and groups.

### Units and precision

Positions and sizes of items, and stroke widths, stay whole tenths of a millimetre, from the top left of the page.
Points inside a `path` are whole hundredths of a millimetre, measured from the top left of the item (`x`, `y`). Whole
numbers, never fractions, so a design is saved and compared exactly, undo restores it exactly, and a damaged file cannot
hold `NaN` or infinity. A hundredth of a millimetre is a sixth of a pixel at print sharpness (300 dots per inch), so
rounding a curve handle moves a curve by far less than a pixel. Tenths would be about one pixel and would show as steps
when someone zooms in and drags a point.

Rotation is whole tenths of a degree, clockwise, turning the item about the middle of its box, from 0 to 3599.

## Colours and paints

A `Colour` is a string: a brand name (`green`, `greenDark`, `greenLight`, `grey`, `yellow`, `white`, `black`), or
`#rrggbb`, or `#rrggbbaa` (the last pair is how solid it is, `ff` fully solid, `00` invisible). Codes are saved in
lower case. The window lists the brand names first.

A `Paint` is a `Colour`, or a gradient object:

- `{ kind: "linear", angle, stops }`: `angle` in tenths of a degree, 0 runs left to right across the item's box, 900 top
  to bottom.
- `{ kind: "radial", cx, cy, radius, stops }`: `cx`, `cy` and `radius` in thousandths of the box (500, 500, 500 is a
  circle filling the box from the middle). `cx` and `cy` from -1000 to 2000, `radius` 1 to 2000.
- A stop is `{ offset, color }`, `offset` 0 to 1000 (thousandths), 2 to 16 stops, offsets not going down.

A `fill` or `stroke` is a `Paint` or `null` (none). Text and line `color` is a `Colour` only.

## Items

Every item has `id`, `x`, `y`, `w`, `h`, `kind`, and `rotation` (0 to 3599), `name` (up to 120 characters, may be
empty), `hidden` and `locked`. A file may leave out the last four; they then mean 0, empty, false and false. Items
are drawn in list order, so the last one is in front. A hidden item is not drawn and not exported.

| `kind` | Extra fields |
|--------|--------------|
| `text` | `text` (new lines kept; long lines wrap to `w`), `size` (letter height in units), `bold`, `align` (`left`, `center`, `right`), `color` |
| `rect` | `fill`, `stroke`, `strokeWidth`, `join` |
| `ellipse` | `fill`, `stroke`, `strokeWidth` |
| `line` | `color`, `strokeWidth`, `flip`, `reverse`?, `cap`, `from`?, `to`?, `startArrow`?, `endArrow`?. Runs from (`x`, `y`) to (`x+w`, `y+h`), or (`x`, `y+h`) to (`x+w`, `y`) when `flip`; swapped when `reverse` |
| `picture` | `pictureId` (a project file id), `alt`, `fit` (`cover` or `contain`), `adjust` (optional, see "Picture settings") |
| `path` | `fill`, `stroke`, `strokeWidth`, `cap`, `join`, `fillRule`, `subpaths` |
| `group` | `children`: items, drawn in order, using page positions |

`cap` is `butt`, `round` or `square`; `join` is `miter`, `round` or `bevel`; `fillRule` is `nonzero` or `evenodd`.
Missing ones mean `butt`, `miter` and `nonzero`.

A `path` is a list of subpaths: `{ closed, start, segments }`. `start` is `[x, y]`. A segment is `[x, y]` (a straight
line to that point) or `[c1x, c1y, c2x, c2y, x, y]` (a cubic curve with two handles, ending at `x`, `y`). A closed
subpath is joined from its last point back to `start` by a straight line. A subpath has at least one segment.

`x`, `y`, `w` and `h` of a `path` and a `group` are worked out by the engine after every change: the box that holds all
its points and handles (for a group, all its children as they are rotated), and for a path the points are moved to
be measured from the new `x`, `y`. The window may send any box; it is replaced. A rotated group turns its children
about the middle of the group's box. Ungrouping gives each child the turn, so nothing moves.

A `locked` item, and everything inside a locked group, refuses commands that move, change, rotate, reorder, group,
ungroup or remove it (`locked`). `setItemProps` can still lock, unlock, hide and rename it.

## Commands

| Command | Arguments | Result |
|---------|-----------|--------|
| `design_list` | `projectId` | `DesignRow[]`: designs at the top of the folder |
| `design_list_pictures` | `projectId` | `PictureRow[]`: PNG and JPEG files at the top of the folder |
| `design_list_drawings` | `projectId` | `PictureRow[]`: `.svg` files at the top of the folder |
| `design_create` | `projectId`, `title`, `template` | `SavedDesignFile`: a new `Title.khdesign` (then `Title 2.khdesign`). `template` is `blank`, `poster`, `flyer`, `certificate` or `social` |
| `design_open` | `projectId`, `fileId` | `DesignOpened` |
| `design_close` | `sessionId` | |
| `design_state` | `sessionId` | `DesignState` |
| `design_apply` | `sessionId`, `command` | `DesignState` |
| `design_undo`, `design_redo` | `sessionId` | `DesignState` (nothing to do is not an error) |
| `design_add_picture` | `sessionId`, `fileId`, `alt` | `DesignState` with a new picture item in the middle of the page, in front, keeping the picture's shape |
| `design_add_svg` | `sessionId`, `fileId` | `DesignSvgAdded`: `{ state, skipped }`. The SVG file as one group of paths, see "Drawings (SVG files)" |
| `design_trace_picture` | `sessionId`, `fileId`, `mode` (`logo` or `lineArt`) | `DesignSvgAdded`: `{ state, skipped }`. Traces a PNG or JPEG picture into one group of paths, see "Tracing pictures into shapes" |
| `design_picture_data` | `sessionId`, `pictureId` | `PictureData` of a picture the design uses; `not-found` for any other id |
| `design_select_page` | `sessionId`, `page` (a page id) | `DesignState` showing that page. Not an edit: no undo step, nothing saved |
| `design_save` | `sessionId` | `SavedDesignFile`: `Name (saved).khdesign`, then `(saved 2)`; the opened file is not touched |
| `design_save_picture` | `sessionId`, `dataBase64` | `SavedDesignFile`: a new `Name.png`, then `Name 2.png`, beside the design. PNG signature checked, at most 48 MiB decoded |
| `design_save_svg` | `sessionId`, `svg` | `SavedDesignFile`: a new `Name.svg`, then `Name 2.svg`, beside the design. Self-contained SVG text, at most 64 MiB |
| `design_pdf_begin` | `sessionId`, `pages` | Starts one PDF of 1 to 500 pages for this design. A PDF already being made for it is dropped |
| `design_pdf_page` | `sessionId`, `svg`, `width`, `height` | Adds the next page from its SVG text at `width` by `height` tenths of a millimetre. Returns the number of pages added |
| `design_pdf_finish` | `sessionId` | `SavedDesignFile`: a new `Name.pdf`, then `Name 2.pdf`, beside the design. Needs exactly the announced number of pages |
| `design_pdf_cancel` | `sessionId` | Drops the PDF being made (nothing to drop is not an error) |
| `design_table` | `projectId`, `fileId`, `sheet` (or `null`) | `DesignTable`: sheet names (empty for CSV), column names and up to 500 rows of a CSV or Excel file, for certificates in bulk; `truncated` when there were more |

`command` is `{ kind, ... }`. Every command is one undo step, and a refused command changes nothing, not even the undo
history. Items are found by id wherever they are. A list of `ids` that names both a group and something inside it moves
that thing once. An unknown id is `no-such-item`, a locked one `locked`.

| `kind` | Fields | What it does |
|--------|--------|--------------|
| `addItem` | `item`, `page`?, `parent`? | New item (and every item inside a group) with new ids, in front. `page` is a page id (the page on show when left out), `parent` a group id (the page when left out) |
| `setItem` | `id`, `item` | Replaces an item. The id stays |
| `removeItem` | `id` | |
| `removeItems` | `ids` | |
| `copyItem` | `id` | Copy with new ids, 50 units down and right, in front inside the same page or group |
| `copyItems` | `ids` | Copies several items by 50 units down and right; attached lines copied with their targets attach to the copies |
| `connectItems` | `from`, `to`, `startArrow`?, `endArrow`? | Adds a line attached to two non-line items on the same page, with optional arrow heads |
| `orderItem` | `id`, `to` | `to` is `front`, `back`, `forward` or `backward`, inside the item's own page or group |
| `orderItems` | `ids`, `to` | The same for several items; they keep their order among themselves |
| `moveItems` | `ids`, `dx`, `dy` | Moves items, and everything in groups, by whole units |
| `rotateItems` | `ids`, `by` | Turns each item by `by` tenths of a degree about its own middle |
| `setItemProps` | `ids`, `name`?, `hidden`?, `locked`?, `rotation`? | Changes only the fields given. `rotation` is refused on a locked item |
| `groupItems` | `ids` | Items of one page or group become one group where the front-most of them was. Needs at least one item. Group depth at most 8 |
| `ungroupItems` | `ids` | Each group is replaced by its children, in the same place in the order, keeping how they look |
| `combineItems` | `ids`, `mode` | Combines two or more shapes into one path, see "Combining shapes" below |
| `outlineItem` | `id` | Turns a line, or a path with an outline, into a filled path matching how it is drawn, see "Outlining lines" below |
| `alignItems` | `ids`, `edge`, `to` | `edge` is `left`, `centerX`, `right`, `top`, `centerY` or `bottom`; `to` is `selection` or `page`. Uses the box of each item as it is turned |
| `distributeItems` | `ids`, `axis` | `axis` is `horizontal` or `vertical`. Needs three items or more, on one page. The gaps become equal and the outer two stay |
| `setPage` | `page`?, `size`, `landscape`, `background`, `name`? | Changes a page (the one on show when `page` is left out) |
| `addPage` | `after`?, `size`, `landscape`, `background` | A new empty page after page `after` (the end when left out). It then shows |
| `duplicatePage` | `page` | A copy right after it, with new item ids. It then shows |
| `removePage` | `page` | Never the last page |
| `movePage` | `page`, `to` | `to` is the new position, from 0 |
| `setTitle` | `title` | |

Results show the ids the command made in `created` (a new item, a new group, a new page), so a pen tool can go on
editing what it just drew.

## Picture settings

A `picture` may carry `adjust`, which cuts, turns and tones the picture without changing the picture file. It is set
with `setItem` (or `addItem`), so a change of settings, together with the new box, is one undo step. A picture with
nothing changed has no `adjust` in the saved file, and every older file reads that way.

| Field | Meaning | Limit |
|-------|---------|-------|
| `cropLeft`, `cropTop`, `cropRight`, `cropBottom` | Thousandths of the turned picture cut from that side | each 0 to 1000; `cropLeft + cropRight` and `cropTop + cropBottom` at most 950, so at least 5% of each direction stays |
| `turn` | Quarter turns clockwise, done first | 0 to 3 |
| `mirror` | Flipped left to right, done after the turn | true or false |
| `brightness` | Darker to lighter | -100 to 100, 0 changes nothing |
| `contrast` | Flatter to stronger | -100 to 100, 0 changes nothing |
| `mono` | Shades of grey | true or false |

A file may leave out any of them, which then mean 0 and false. Every number is a whole number: a fraction, a number that
is not finite (which JSON cannot even hold), a string or `null` is not accepted, so a file with one is unreadable
(`design-unreadable`) and a command with one never reaches the engine. A whole number outside its limit is refused with
`too-big` and a message that names the field. Nothing changes when a command is refused, not even the undo history.

The crop is measured on the picture after the turn and the mirror, which is what a person sees. The box of the item
(`x`, `y`, `w`, `h`) is where the kept part is drawn, filled as `fit` says. The window trims the box when it cuts an
edge, so what stays does not move or stretch, and swaps `w` and `h` on a quarter turn.

Order of work, which every drawing follows: turn, mirror, cut, then colour. Colour is worked on the red, green and blue
channels in sRGB, never on the see-through channel, and a picture with `mono` first becomes grey with the weights 0.299,
0.587 and 0.114. With `k = (100 + contrast) / 100` and `b = brightness / 200`, each channel `v` from 0 to 1 becomes
`clamp(k * v + 0.5 - 0.5 * k + b)`.

The window draws it with plain SVG (a nested `svg` for the cut, a matrix for the turn and mirror, an `feColorMatrix` and
`feComponentTransfer` filter for the colour), so the screen, the PNG, the SVG file and the PDF pages all come from the
same markup. It does not use a CSS filter, which a saved SVG or a picture made from it would lose.

## Drawings (SVG files)

`design_add_svg` reads an `.svg` file from the project by its opaque file id and puts one `group` of `path` items in
front on the page on show, scaled to fit inside 80% of the page and centred (one undo step; the new group's id is in
`created`). The group is named "Drawing". The file is only read: it is never changed and the window never sees a path.

What it keeps: straight lines, curves (a curve with one handle becomes one with two), closed and open pieces, fill and
stroke colour with their see-through, stroke width, ends and corners, the fill rule, and linear and round blends
(moved onto the box of the shape, as the editor draws them). Opacity of a group is worked into the colours inside it.
Turns, scales, `use` and nested groups are worked into the points, and the groups are flattened into the one group.

What is left out is counted, never silent. `skipped` is `{ words, pictures, effects, other }`:
`words` is the pieces of text (words are not read), `pictures` the pictures in the file, `effects` the clip paths,
masks, filters and pattern fills (the shapes are drawn without them), and `other` the details drawn more simply
(dashed lines drawn solid, repeating blends drawn plain, blends cut to 16 colours, shapes with a number that cannot be
used). The window says so in plain words after adding.

The file is treated as hostile, in this order:

1. At most 2 MiB. A compressed file (gzip) is refused. The text must be UTF-8.
2. The XML is read with no document type and no entities, and with at most 100,000 parts.
3. Before anything is expanded, one pass over the XML measures it: at most 64 levels deep, and at most 40,000 elements
   once every `use`, pattern, clip path, mask and filter is counted as many times as it is used. A style sheet
   that points a class at one of those counts as if every element with a class used it. A shape that points at itself
   is refused.
4. Both of the converter's picture link readers (a file name and an embedded `data:` picture) are replaced by ones that
   return nothing, so no file is read and no picture is decoded. Pictures are only counted.
5. The drawing's own size must be from 0.001 to 1,000,000 units on each side. At most 400 shapes, 256 pieces and 5,000
   points in one shape, and 20,000 points in the file. Every number must be finite: a shape with one that is not is
   left out and counted. Points far from the page are pulled inside a window of 300 mm before and 700 mm after the
   corner of the page, so one far away number cannot make a huge box.

Files with line markers, a setting longer than 1,024 bytes (path outlines and links apart) or more than 16 KiB of
style sheet are refused, and long path outlines count as several elements each time they are copied.

A file over a limit, not a drawing, empty of shapes, or in one of the refused forms returns `bad-drawing` with a plain
message, and nothing changes, not even the undo history. The program is built to stop dead on a crash (`panic = abort`),
so none of the code above may panic on any bytes; the checks come first and the walk over the converted tree has its own
depth limit.

## Tracing pictures into shapes

`design_trace_picture` reads a PNG or JPEG file from the project by its opaque file id, traces it off the UI thread with
`kh-trace` in either `logo` (flat colours, logos and icons) or `lineArt` (dark lines on a light page) mode, and imports
the resulting SVG through the same path as `design_add_svg`. It puts one `group` named "Traced shapes" in front on the
page on show, scaled to fit inside 80% of the page and centred, in one undo step (`created` holds the new group's id).
The original picture file is never changed and the window never sees a path.

Safety limits: the file is read up to 8 MiB; only PNG and JPEG pictures are accepted; dimensions are capped at 8,000
pixels on a side and 40 million pixels total (larger pictures over 1,024 pixels are shrunk to 1,024 pixels on the longest
side before tracing on 2 worker threads); the traced SVG is capped at 512 KiB and passes through `import_svg` with all
of its shape, point and nesting limits. Any refusal (not a PNG or JPEG, file or dimensions too large, too much detail,
or nothing found to trace) returns `bad-trace` with a plain message for non technical users, and changes nothing, not
even the undo history.
- A very busy picture (more than 30% of pixels at a sharp colour step) is refused before tracing: it would take tens
  of seconds and still have too many shapes.

## Combining shapes

`combineItems` takes `ids` (two or more) and `mode`: `join` (everything any shape covers), `cutOut` (the bottom shape
with the shapes above it taken out) or `keepOverlap` (only the area every shape covers). Rectangles, ellipses and closed
paths can be combined, turned or not, and a group counts as the join of the shapes inside it. Open paths, lines, text and
pictures are refused (`bad-command`, with a plain message), as are hidden shapes, a single shape and shapes inside a
turned group (ungroup first). A locked shape is refused (`locked`).

The answer is one `path` that keeps its curves. It takes the fill, stroke, stroke width, ends and corners of the bottom
shape (the one drawn first; for a group, its first shape), its name, and its place in the drawing order, and it is not
turned (the turn is worked into the points). The other shapes are removed. The new id is in `created`. It is one undo
step. Holes are extra subpaths of the same path: the file format did not change and older files still open. The answer
is drawn with `fillRule` `nonzero`, which draws holes because the engine makes the outlines of holes run the other way,
so the screen, PNG, SVG and PDF all show them.

Safety limits, checked before the shapes reach the geometry library (the program stops dead on a crash, so bad input is
refused first): every coordinate must be finite and within 10 metres of the page corner; the pairs of segments whose
boxes overlap must be at most 100,000 (a shape that crosses itself very many times is refused as too detailed); the
answer must fit the usual 5,000 points and 256 subpaths. An empty answer is refused with a message and nothing changes,
not even the undo history. Curves are kept as cubic curves; points are rounded to whole hundredths of a millimetre.

## Outlining lines

`outlineItem` takes `id` for a `line` or a `path` with a stroke and `strokeWidth` above zero. It replaces the item in
place with one filled `path` matching how the item is drawn today: the same colour or gradient fill (from the line
colour or path stroke), stroke width, caps, joins and arrow heads, with `stroke` cleared, `fillRule` set to `nonzero`,
and any rotation worked into the points. The new id is in `created`. It is one undo step. A connector line turned into
a shape is detached from its targets. Locked items, hidden items, paths without a visible stroke, and other item kinds
are refused (`locked` or `bad-command`) without changing the design or undo history.

Safety limits, checked before stroking: every coordinate must be finite and within 10 metres of the page corner, and a
path may have at most 2,500 input segments (more would always exceed the 5,000-point output limit). Outlines are built
with `kurbo` stroking without `linesweeper` cleanup; the output must fit the usual 5,000 points, 256 subpaths and
coordinate bounds, or the command is refused with a plain message.

## Connectors (attached lines)

A `line` may carry optional `from` and `to` (target item ids on the same page), `startArrow` and `endArrow` (arrow heads
at each end) and `reverse` (true when the `from` end sits to the right of the `to` end). All five are left out of the
saved file when unset or false, so older designs open and save unchanged.

The engine owns the geometry. After every command, and on undo and redo, each attached end is placed on the middle of
the target side that faces the other end (in whole units, accounting for rotated targets and ancestor groups), and the
line's `x`, `y`, `w`, `h`, `flip` and `reverse` are updated to match. When both ends meet at the same rounded point, the
engine keeps a 1-unit line so the design stays valid.

Deleting a target leaves the line where it was, detached on that end. Copying a line together with its targets
(`copyItems`, copying a group with `copyItem`, or `duplicatePage`) attaches the copy to the copied targets; copying a
line without its target detaches that end. Commands that try to attach a line to itself, a missing id, another line, an
item on another page, or the same item at both ends are refused without changing the design or undo history. On open,
hostile files with any such attachment have the invalid end detached without crashing.

The window draws arrows as plain SVG triangles in `render.ts` (shortening the line shaft behind the tip), so screen,
PNG, SVG, PDF and bulk export all match.

## Pages on the screen

Under the toolbar a page strip lists every page ("Page 1", "Page 2", and so on). Pick one to show it (`design_select_page`),
or use the left and right arrow keys, Home and End inside the strip. The buttons next to it run `addPage` (after the page
on show, same size and background), `duplicatePage`, `removePage` and `movePage` one place earlier or later. Removing asks
first and can be undone. The strip is labelled "Pages", marks the page on show with `aria-current="page"`, and each change
is read out to screen readers.

- Save as picture and Save as SVG save the page on show. With more than one page their buttons and messages say "page" and
  name the page number.
- Save as PDF writes every page in order. The screen shows each page in turn to draw it, then goes back to the page that
  was on show; nothing is edited or saved by this.
- Each page of the PDF keeps its own size and turning; `collectPdfPages` in `ui/src/screens/posters/pages.ts` carries
  the width and height of every page to `design_pdf_page`.
- "Make one for each name" fills the page on show and says which page that is.

## Limits

A design file is at most 4 MiB (checked on every change, so a design that could not be saved is refused). At most 50
pages, 500 items on a page and 2,000 in a design (a group and everything in it each count as one), groups nested 8
deep, 5,000 points in one path, 256 subpaths in one path and 40,000 points in a design (a point is the end of a
segment or a `start`). Point coordinates from -200000 to 200000 before the engine moves them. 2,000 characters of
text per item; title and `alt` as in Slides (120 and 300); item and page names 120; `x` and `y` from -10000 to 10000;
`w` and `h` from 1 to 10000 (a `line` may have one of them 0, not both); text `size` 20 to 2000; `strokeWidth` 0 to
200; table cells cut at 300 characters, at most 50 columns. Undo keeps at most 100 steps and about 64 MiB of them, so
the oldest steps of a big drawing go first.

## Design state

`DesignState` has `title`, `pages` (each `{ id, name, size, landscape }`), `page` (the id of the page on show), and for
that page `size`, `landscape`, `background`, `width`, `height` and `items` (the top level items, with groups holding
their children). It also has `created` (ids made by the last command, empty otherwise), `canUndo`, `canRedo`, `unsaved`,
`journalFailed` and `pictures`. The page on show belongs to the open design, not to the file. `pictureMissing` on an item
is true when it, or anything inside a group, uses a picture that cannot be shown.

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
- PDF: the app writes the file itself, with no print window. Each page is converted in Rust from the page SVG to real
  vector shapes, embedded subset Poppins fonts (weights 400 and 600, never system fonts) and selectable text, at the
  exact physical page size (`points = units * 72 / 254`; `square` is 200 mm; pages of one PDF may differ in size).
  Fonts are shared across pages and subsetted once. Each page SVG is treated as untrusted (64 MiB max, no DTD/entities,
  node/depth/expansion limits, file and network picture readers disabled, embedded PNG/JPEG data URLs bounded to 8 MiB
  each, 40 MiB per page, 8,000 px max side and 40 million pixels; one PDF at most 512 MiB). Text using a character the
  embedded font lacks is refused (`unsupported-text`) with the missing characters named, never dropped silently. The
  finished file is saved atomically, never over another file. Closing the design or the app drops an unfinished PDF.
- Bulk certificates: text may hold `{Column name}`. The window fills each row in, draws one page per row and sends the
  pages one at a time. Nothing about the rows is stored in the design.
- `bad-command` is a command that makes no sense (for example grouping items that are in different groups, or
  spreading two items). `bad-design` is a design or file with a value that is not allowed.
- Error codes: `bad-title`, `not-a-design`, `design-unreadable`, `design-damaged`, `newer-version`, `too-big`,
  `no-such-item`, `no-such-page`, `locked`, `bad-command`, `bad-design`, `bad-picture`, `too-many-pictures`, `already-open`, `too-many-open`, `too-many-copies`,
  `bad-table`, `bad-drawing`, `bad-trace`, `unsupported-text`, `no-pdf`, `pdf-incomplete`, `not-found`, `io`.
