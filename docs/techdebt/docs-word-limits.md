# Docs Word reader and writer: known gaps

- Not yet opened by hand in Word or LibreOffice. LibreOffice would not start in the build sandbox. Do this before release.
- The reader takes formatting only from the paragraph and run itself: bold and italic set through a character or
  paragraph style are missed. Fonts, colours and underline are never read.
- A page break in the middle of a paragraph becomes a page break after the paragraph.
- A paragraph numbered through a style only (no `numPr`) is a list only for the `List Bullet` and `List Number` styles.
- Merged cells are read unmerged and counted as left out. Tables read as a header row plus body rows, whatever the
  file says about headers.
- The whole file is read into memory (up to 100 MB packed, 160 MB unpacked) before parsing.
- Find and replace never matches across a change of style inside a word.
- Table column widths are equal. Pictures are sized at 96 pixels per inch and scaled to fit an A4 page.
