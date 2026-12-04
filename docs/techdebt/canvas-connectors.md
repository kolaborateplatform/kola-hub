# Canvas connectors

- While dragging a target shape on screen, attached lines snap to their new position on drop (when the engine applies
  the move) rather than rubber-banding on every pointer frame. Adding a live preview for attached lines during target
  drag would make dragging feel smoother without changing the engine.
- Dragging a line end onto a target hit-tests top-level items on the page. Attaching a line end to a child inside a
  group is supported by the engine and available in the side panel dropdowns, but not by dragging directly onto a nested
  group child on the canvas.
- When a line inside a rotated group is attached to an item outside that group and the line's box changes, `normalise`
  recomputes the group box once. On extreme rotations this can shift the group centre by a unit or two; connecting items
  inside the same group or outside rotated groups has no drift.
- Interactive dragging, arrow head appearance in PNG/SVG/PDF export, and keyboard/screen-reader walking of the new
  controls have not been verified in a running browser or desktop app yet.
