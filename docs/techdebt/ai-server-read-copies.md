# AI server reads: where it differs from the window

- The AI server reads a document, workbook, presentation or dashboard source as it is on disk. Edits the window has
  not saved, which sit in its safety copies, are not seen, because reading them would mean replaying or setting aside
  those copies. The answer says nothing about unsaved edits.
- Annotate tools copy the project database (up to 256 MB, with its side files) to a temporary folder for each call.
  A read-only open in `kh-annotate` would avoid the copy, but that crate was not in scope.
- A tool call sees the project database through the shared store, which may still do its own housekeeping when the
  project opens. Only the safety copies and the labels are guaranteed untouched.
