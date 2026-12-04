# Canvas: opening SVG files

Shortcuts taken on purpose (`docs/contracts/design.md`, "Drawings (SVG files)"):

- Words are not read. `usvg` is built without text so there is no font database or shaping. Text in a logo is lost and
  counted. Turning text into outlines needs the `text` feature (not measured) or fonts we do not ship.
- Clip paths, masks, filters and pattern fills are left out, so a shape that was clipped shows in full. Clipping
  could become a real cut later, using the same geometry library as "Combine shapes".
- A group's opacity is multiplied into the colours of the shapes inside it. Two overlapping shapes in a half see-through
  group then show the overlap, which the original did not.
- Blends are moved onto the box of each shape. A blend that is skewed, turned in a stretched box, or has a focal
  point away from its middle is drawn approximately. A round blend is a circle in the file but follows the box here.
  Repeating and mirrored blends are drawn plain and counted.
- Dashed lines are drawn solid and counted. Stroke miter limits, paint order (stroke before fill) and markers
  other than as plain shapes are not kept.
- A stroke under a squeezing transform is given one width (the geometric mean of the two scales).
- Strokes can be 0.1 mm at thinnest, as everywhere in a design.
- Groups in the file are flattened into one group. Names of shapes come from their `id`.
- Limits are fixed numbers (400 shapes, 20,000 points, 2 MiB). A busy logo over them is refused whole rather than cut
  down. Nothing offers to simplify it.
- The file list shows only `.svg` at the top of the project folder, as for pictures.
- The 40,000 element growth limit and the 100,000 part limit were chosen from `docs/benchmarks/POSTERS_STAGE2.md`
  (100,000 shapes took 135 MB); they were not measured again on a low-end machine.
- Not walked yet: a real logo from a design tool compared by eye, the picker with a keyboard and screen reader, and
  the desktop app on Windows.
