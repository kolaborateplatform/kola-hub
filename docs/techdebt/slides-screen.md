# Slides screen shortcuts

- Pictures are shown as a labelled box (file name and description), not as the picture. There is no command that
  returns picture bytes to the interface (Docs has `docs_picture_data`; Slides has no equivalent). The show and the
  print therefore do not draw the real picture.
- Print uses the system print window with one slide per page. Not tried in the desktop shell on any system; the
  macOS web view may not open the print window.
- The full screen show asks the web view for full screen and falls back to a window that fills the page.
- Undo and redo steps made while the text of a slide is still being typed are separate from the text editor's own
  undo. Typed text goes to the engine when the field loses focus, so one undo step covers one finished edit.
- The slide preview uses the text sizes of the last engine answer until the typed text is sent.
- `error.too-many-open` in `en.json` says "files are open for cleaning", so Slides keeps its own message for that
  code in `slides.json`.
- Walked in the browser mock only, with Chrome at 1366 by 768. Not walked in the desktop window.
