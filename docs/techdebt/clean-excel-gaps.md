# Clean on Excel files: gaps left on purpose

- The saved steps belong to the file, not the sheet. Opening another sheet of the same workbook runs the same steps,
  and a typed fix keeps its row number, so it can land on a different row there. Key steps by sheet in the store.
- Excel files do not report renamed column names, because the reader does not count them.
- A cleaned copy of a workbook is a new workbook with the cleaned sheet only, built in memory before it is written. `save_beside`
  keeps the original's extension, so the service writes the copy itself and only for files at the top of the project folder.
- Finding which source row a typed fix belongs to reads the steps through the preview in chunks when a step removes
  rows. A `kh-clean` call that returns the row list would be cheaper.
- A cleaned copy's size is measured after the steps run, so the check refuses it after the memory was used for a moment.
