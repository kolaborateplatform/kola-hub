# Docs screen gaps

- The screen was built and checked against the browser mock only. It has not been opened in the desktop app, in Word or on a Windows laptop.
- The page uses `contenteditable` with `document.execCommand` for bold, italic, links, lists and headings. It is deprecated but still works in WebView2. A hand written editor would replace it later.
- Find results and the outline use the engine's block numbers. The page skips blocks the engine drops (empty ones) when it jumps, so a document with blank lines made of spaces only could jump one block off.
- Typing is sent to the engine after a 700 ms pause as a whole document. A 100 page document has not been timed against the 50 ms budget.
- Tables can be added, and rows and columns added. Removing a row or column, and merging cells, are not offered.
- Pictures cannot be resized or moved, and picture descriptions are edited in the line under the picture.
- Print uses the system print window with a plain print style. Page numbers and margins are not set.
