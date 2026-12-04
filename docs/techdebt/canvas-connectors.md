# Canvas connectors

- When a line inside a rotated group is attached to an item outside that group and the line's box changes, `normalise`
  recomputes the group box once. On extreme rotations this can shift the group centre by a unit or two; connecting items
  inside the same group or outside rotated groups has no drift.
- Live connector preview while dragging targets, dragging line ends onto items inside groups, arrow head appearance in
  PNG/SVG/PDF export, and keyboard/screen-reader walking of the controls have not been verified in a running browser or
  desktop app yet.
