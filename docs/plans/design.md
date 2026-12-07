# Plan: Design, starting with Posters

Written 1 December 2026 (spec decision 16). If this file and the spec disagree, the spec wins. The lists mean the same
as in `six-tools.md`: **Must**, **Should**, **Later**. A tool whose Musts are not all proven shows as not built yet.

## Canvas, first called Posters (`kh-design`)

Renamed on 4 December 2026 by a maintainer. Code, ids and the `.khdesign` format keep the old name.

On 4 December 2026 a maintainer made Posters available without the "Soon" tag while it is circulated internally, before
every Must is proven. What is not proven yet is listed below.

Job: make a poster, flyer, certificate or social picture from a template, change the words and pictures, and get a file
to print or send.

Must:
- Page sizes: A5, A4 and A3 (upright or sideways) and a square social picture.
- Text boxes, rectangles, ellipses, lines and pictures from the project folder. Add, move, resize, copy, delete,
  bring forward and send back. Align to the page. Snap to the page middle and edges.
- Everything reachable from the keyboard, including moving and resizing.
- Undo and redo. A safety copy after each change. Saving writes a new file beside the original.
- A few templates in the brand colours: poster, flyer, certificate, social picture.
- Save as a PNG picture at print sharpness, with the font and pictures inside it.

Should:
- Certificates in bulk: take the names (and other columns) from a CSV or Excel file in the project and make one page
  for each row, with a plain list of rows that did not fit.
- Save as PDF at the exact page size, one file with every page, written by the app with no print window.

Photo work on the same canvas (approved by a maintainer on 4 December 2026), first slice, for a chosen picture:
- Crop with draggable handles and number boxes, turn by quarter turns, flip, brightness, contrast, black and white, and
  "Reset picture". The picture file is never changed; the settings are saved with the item and older design files still
  open (`docs/contracts/design.md`, "Picture settings").
- The result is plain SVG, so it looks the same on screen and in the PNG, SVG and PDF files. Every change is one undo
  step and reachable from the keyboard.

Connectors (lines attached to shapes):
- Choose two items and press Connect (or press C) to join them with a line that follows when either item is moved,
  resized, rotated or aligned.
- Drag either end of a chosen line onto an item (including an item inside a group) to attach it, or drag it off to
  detach; attached lines follow live while dragging, resizing or rotating targets; switch an arrow head on or off at
  each end; use the side panel controls from the keyboard for every action.
- Deleting an attached item leaves the line where it was, detached. Duplicating a line with its targets attaches to the
  copies. Older design files open unchanged (`docs/contracts/design.md`, "Connectors").

Outlining lines:
- Choose a line, or a path with an outline, and press "Turn line into shape" (or press O, or run it from the command
  palette) to turn it into a filled path with the same colour, thickness, caps, joins and arrow heads, ready for point
  editing, joining or cutting. One undo step; a connector turned into a shape is detached
  (`docs/contracts/design.md`, "Outlining lines").

Later: QR codes, more fonts, screen mockups, and more photo work (a free-hand crop shape, curves, sharpening, red-eye).

## Vector editor (decision 17)

Aim: work a designer would otherwise do in a professional vector editor, on a weak laptop with no internet. This is a
long road, taken in stages. Each stage must be proven before the next starts.

Stage 1, Must:
- Design file version 2. Version 1 files still open, and the opened file is not changed.
- Paths made of straight and curved segments, drawn with a pen tool and edited point by point.
- Select several items, group them, rotate them, align and spread them evenly.
- A layers list: rename, reorder, hide and lock.
- Zoom and pan.
- Any colour with see-through, the brand colours first in the list. Straight and round blends of colours.
- Save as SVG.
- Everything reachable from the keyboard.
- A measured limit: dragging a point in a drawing of 5,000 points stays at 50 ms a frame or less on the reference
  machine (`docs/BUILD_SPEC.md` section 3). Until measured on such a machine, this is not proven.

Stage 1, Should: several pages in one design, shown and exported in order.

Stage 2, measured first and not started until a written result: combining and cutting shapes, outlining lines, opening
SVG files, PDF with vector shapes and text that can be selected.

Opening SVG files (logos and icons), stage 2, approved by a maintainer on 4 December 2026 with `usvg` 0.50 and no
default features:
- "Add drawing (SVG)" in the toolbar and the command palette picks an `.svg` file from the project and adds it as one
  group of editable paths, scaled to fit the page, as one undo step. Lines, curves, fill, stroke, opacity and simple
  blends are kept. Words, pictures and effects are left out, and the window says how many
  (`docs/contracts/design.md`, "Drawings (SVG files)").
- Hostile files: limits on size, depth, growth by `use`, patterns and masks, shapes and points, no entities, no
  compressed files, no file reads and no picture decoding. Measured first in `docs/benchmarks/POSTERS_STAGE2.md`
  section 2.

Tracing pictures into shapes ("Trace to shapes"), approved by a maintainer on 7 December 2026 using `kh-trace`:
- "Trace to shapes" in the toolbar and command palette picks a PNG or JPEG picture from the project, lets the person
  choose "Logo or icon" or "Line drawing", traces it off the UI thread, and adds one group of editable paths scaled to
  fit the page as one undo step (`docs/contracts/design.md`, "Tracing pictures into shapes").
- Hostile files: 8 MiB file limit, PNG and JPEG only, 8,000 px max side and 40 million pixels, shrunk to 1,024 px before
  tracing on 2 threads, and imported through the SVG importer's shape and point limits. Plain-word errors for non
  technical users; original picture is never changed.

Stage 3, Later: more fonts, CMYK and print marks, pictures trimmed by shapes, effects.

## Limits

- At most 500 items on a page, 50 pages, 5,000 points in a path, text of 2,000 characters per box, and a design file of 4 MiB. The exact list is in `docs/contracts/design.md`.
- Largest page is A3, which needs about 70 MB while it is drawn. A1 would need about 280 MB.
- At most 500 pages in one bulk run.

## How it works

The engine (`kh-design`) holds the design, checks every change and keeps undo. The window draws the page as SVG,
which is also how the PNG is made, so what is on screen is what is saved. The contract is `docs/contracts/design.md`.

## Not proven yet

- PNG and PDF export on a real Windows laptop, and speed on a low-end machine.
- Walked in the desktop app on macOS on 1 December 2026: templates, adding and dragging a picture, saving a picture,
  certificates in bulk and reopening worked. That walk used the old print window for PDF, which ignored the page size.
- The new PDF writer is tested on its own and through the service, but a PDF made by the desktop app has not been
  opened in a viewer yet: check a sideways A4 certificate and a bulk run, and measure speed and memory with 500 pages
  (`docs/techdebt/posters-pdf-text.md`).
- A design export test passed in headless Chrome on a developer Mac on 1 December 2026. That is not the app.

- Picture settings (crop, turn, flip, brightness, contrast, black and white): the engine limits and hostile files are
  tested, but the drawing has not been compared pixel by pixel in the desktop app on macOS or Windows, and the new
  screen controls have not been walked with a keyboard or a screen reader (`docs/techdebt/posters-picture-adjust.md`).
- Connectors (attached lines and arrow heads): engine rules, rotated targets, groups, copy/duplicate and hostile files
  are tested, and the contract and UI build pass, but dragging line ends (including onto group children), live preview
  while dragging targets, arrow head rendering and keyboard navigation have not been walked in a browser or the desktop
  app yet (`docs/techdebt/canvas-connectors.md`).
- Outlining lines: engine tests (caps, joins, arrows, gradients, rotation, connectors, undo and hostile/oversized
  inputs), contract check and UI build pass, but the rendered outline and keyboard/palette flow have not been walked in
  a running browser or the desktop app yet (`docs/techdebt/canvas-outline.md`).

- Opening SVG files: the engine and service tests cover normal files and each hostile case, and the contract and UI
  build pass, but a real logo from a design tool has not been opened and compared by eye in the desktop app, and the
  new picker has not been walked with a keyboard or a screen reader (`docs/techdebt/canvas-svg-open.md`).
- Tracing pictures into shapes: engine proptests (2,000 cases per property over random small pictures, edge dimensions,
  noise, checkerboards, full transparency, and corrupt/truncated PNG and JPEG bytes), service tests, contract check and
  UI build pass, but real photos and logos have not been traced and checked by eye in the desktop app yet.

## Proof

Engine tests including hostile files, a browser walk of the screen, a walk in the desktop app, exported files opened by
hand, and a printed page measured with a ruler.
