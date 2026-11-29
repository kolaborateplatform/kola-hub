# Sheets wiring gaps

- Memory is counted as 160 bytes per filled cell plus per cell kept for undo, not measured from the heap. The CSV or Excel text read
  before the workbook is built is not counted.
- Reading an Excel file ignores number formats, column widths and frozen rows. They are written back when Sheets saves, so a
  round trip through Sheets loses them. The reader needs to return them.
- After a save the recovery file is kept (it replays from the original file), so a crash after saving still offers the
  saved edits again. Rebasing the session on the saved copy would fix that.
- Excel saves write every cell of the sheet's rectangle, so a sheet spread over more than 3,000,000 cells is refused.
- A CSV save holds one sheet. There is no choice of delimiter or encoding.
