# Canvas pages

- The PDF writer takes one page size for the whole file, so a design whose pages differ in size or turning cannot be saved as one PDF yet. The screen refuses and names the first page that differs. The seam is `collectPdfPages` in `ui/src/screens/posters/pages.ts`; when the writer can take a size for each page, drop the check there.
- While the PDF is made, the screen shows each page in turn and then returns to the page that was on show. The pictures on other pages are kept in memory only until the next change to the design.
- The browser preview numbers new items one page at a time, so two pages can share an item id. The real engine keeps ids unique across the design.
- The page strip was checked in the type checker and with the preview handlers only. It has not been seen in a running window at 1366x768, with a screen reader, or with keyboard use by hand.
