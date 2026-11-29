# Docs commands: shortcuts left

- `docs_set` sends the whole document each time. A very large document typed into quickly will cost more than a
  per-block edit command would. Add block level edits if the screen needs them.
- Picture blocks use the file's own name, so only pictures at the top of a project can be inserted. Imported
  pictures live in a folder and are found by their folder name.
- Find and replace does not match text that spans a bold and a plain run (engine limit).
- The journal is checked against the saved file's size and modified time (whole seconds). Two edits to the file
  within one second and of the same size would not drop an old journal.
