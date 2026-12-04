# Canvas outline line

- Outlining uses `kurbo` stroking without `linesweeper` cleanup (per `docs/benchmarks/POSTERS_STAGE2.md`, cleaning a
  stroked path with `linesweeper` is about 55 times slower and uses far more memory). Self-overlapping strokes and arrow
  head overlaps are filled cleanly via `FillRule::Nonzero`, and users can still join or cut the result with
  `combineItems`, which applies its own overlap cap.
- Pixel comparison of outlined strokes (caps, joins, arrow heads, gradients and rotated items) against live SVG drawing,
  and walking the side panel button, `O` shortcut and command palette entry in a running browser or desktop app, have
  not been done yet.
