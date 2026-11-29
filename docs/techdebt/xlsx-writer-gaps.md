# Excel writer gaps

- A formula the writer cannot calculate is saved as typed, with no result, and the file asks Excel to calculate on
  open. Formulas that reach outside the file (program links, other workbooks, fetching functions) become text. The
  list in `xlsx_write_guard.rs` is a block list, so a new such function would pass until it is added.
- The workbook is built in memory. A very large sheet needs the same again in memory while it is packed.
- Dates before 1901 are not written as dates, because Excel counts a 29 February 1900 that never existed.
- Charts read at most 2,000 points and sit to the right of the data. No secondary axis, no custom colours (brand shades only).
- The LibreOffice check in `tests/xlsx_write.rs` is skipped on machines where LibreOffice cannot start headless.
- Characters XML cannot hold (most control characters) are dropped from text without saying so.
