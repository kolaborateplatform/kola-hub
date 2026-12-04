# Opening PowerPoint files: shortcuts

- Text, the first table of a slide and speaker notes only. Pictures are not copied out of the file, so a picture slide
  opens as a points slide and the picture is counted as left out.
- Layout is guessed from placeholders, not from where shapes sit: a title placeholder and one body is "title and
  points", two body placeholders are "two lists", a table is "table". A text box that is not a placeholder joins the
  main list. Slides built from free text boxes may open in a different order than they look.
- Indented points are flattened to one level, bold and italic are dropped, and both are counted. Bold in table cells
  is not counted. Hidden slides are shown.
- Drawn shapes with no text are counted, so a file saved by Kola Hub itself reports its green accent bars as left out.
- A deck over 200 slides keeps the first 200. A deck whose saved copy would pass 4 MB is refused as too big, even
  though it was read.
- Tried on 8 real decks made by PowerPoint and by the Kola Hub writer, and on invented hostile files. Not fuzzed with
  `cargo fuzz`, only with random and damaged bytes in tests. Not tried on Windows or on files from Keynote, Google
  Slides or LibreOffice other than by hand-made XML.
- The window reads the file on a worker thread but holds up to 32 MB of XML per part in memory while it does.
