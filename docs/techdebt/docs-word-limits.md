# Docs Word reader and writer: known gaps

- Not yet opened by hand in Word or LibreOffice. Do this before release.
- Bold and italic are read from the run, its character style and its paragraph style (following `basedOn`, up to 20
  styles deep, at most 10,000 styles). Fonts, colours and underline are never read, and the document defaults and
  table styles are not applied.
- A page break in the middle of a paragraph becomes a page break after the paragraph.
- A style's own `numPr` makes a paragraph a list. A style without one is a list only if it is `List Bullet` or
  `List Number`. Heading styles are found by name only, not through `basedOn`.
- Merged cells are read unmerged and counted as left out. Tables read as a header row plus body rows, whatever the
  file says about headers.
- The whole file is read into memory (up to 100 MB packed, 160 MB unpacked) before parsing.
- Find and replace never matches across a change of style inside a word.
- Table column widths are equal. Pictures are sized at 96 pixels per inch and scaled to fit an A4 page.
