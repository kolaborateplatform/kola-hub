# Sheets chart from selection gaps

- Opening an existing `.xlsx` file still does not read back charts that were already in the file (`kh-formats` only detects them and warns they are not kept). Charts created in the current Sheets session are saved as native charts when saving as Excel.
- Charts are saved in Excel beside the sheet data (using `WriteChart` default placement); users cannot drag or resize chart anchors inside the spreadsheet grid.
- A scatter chart with blank or text cells in its left column is drawn on screen (skipping those rows), but left out of the Excel export with a note because `WriteChart` requires every label cell in a scatter range to be numeric.
- Exported Excel files with Sheets charts have not yet been opened by hand in Excel or LibreOffice, and the Sheets chart panel has not been walked in a real Tauri desktop window on Windows or macOS.
