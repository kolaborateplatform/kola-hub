# Sheets wiring gaps

- Memory is counted as 160 bytes per filled cell plus per cell kept for undo, not measured from the heap. The CSV or Excel text read
  before the workbook is built is not counted.
- Excel files keep number formats, column widths and frozen rows, but only for cells that hold something. A column formatted
  while empty loses its format, and hidden columns, frozen columns and time-only formats are not kept.
- After a save the session moves to the saved copy, which is read back from disk on the next open. A formula Sheets cannot
  calculate, or an error value in a plain cell, comes back as the file writes it (text), not as it was in memory.
- Excel saves write every cell of the sheet's rectangle, so a sheet spread over more than 3,000,000 cells is refused.
- A CSV save holds one sheet. There is no choice of delimiter or encoding.
