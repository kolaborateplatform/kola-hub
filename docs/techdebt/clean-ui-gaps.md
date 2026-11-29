# Clean screen gaps left on purpose

- A typed fix can only be made from the "Cells that need a person" list. Any cell cannot be edited from the table yet,
  although the table now lets the keyboard pick a cell and read all of it.
- After the screen redraws, focus returns to the tabs, the sheet picker and the top buttons, but not to a cell in the
  table. The chosen cell and the scroll place are kept.
- Changing sheet keeps the same steps, because the store keys steps by file (see `clean-excel-gaps.md`). The screen
  says so beside the sheet picker.
- Row numbers in step names are source rows counted from 1; check against the engine once a real workbook is open.
