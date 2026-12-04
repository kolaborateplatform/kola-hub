# Clean on Excel files: gaps left on purpose

- Steps are kept per sheet. The first sheet of a workbook is stored under an empty name, which is also where every
  list saved before sheets were told apart went. If someone replaces a workbook with one whose sheets are in another
  order, the first sheet's list is applied to the new first sheet. Clean then blocks with a missing-column report when
  the columns differ, but it cannot tell when they happen to match.
- Excel files do not report renamed column names, because the reader does not count them.
- A cleaned copy of a workbook is a new workbook with the cleaned sheet only, built in memory before it is written. `save_beside`
  keeps the original's extension, so the service writes the copy itself and only for files at the top of the project folder.
- Finding which source row a typed fix belongs to reads the steps through the preview in chunks when a step removes
  rows. A `kh-clean` call that returns the row list would be cheaper.
- A cleaned copy's size is measured after the steps run, so the check refuses it after the memory was used for a moment.
