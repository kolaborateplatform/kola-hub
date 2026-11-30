# Sheets: limits of sort, find and the new functions

- Sort refuses instead of adjusting formulas. A formula outside the sorted rows that reads a cell inside them is
  refused, unless it is a total (SUM, AVERAGE, COUNT, COUNTA, MIN, MAX, PRODUCT, MEDIAN, COUNTIF) over a range that
  covers every sorted row. A formula inside the sorted rows may only read its own row, inside the sorted columns, with
  no `$` on the row. A workbook with a formula Sheets cannot read at all (and cannot parse) also blocks sorting.
- Sort has no multi-column keys and no custom order. Filter views are not built.
- Find and replace has no "find next", no wildcards and no regular expressions. Numbers are searched as typed, so
  searching `1` in `12` changes it to a different number. Number formats are not searched.
- `SUMPRODUCT` takes ranges of the same size only. A range on its own that runs to the sheet's end, a calculation on a
  range, or a single value is still "cannot calculate". `CHOOSE` works out only the chosen argument.
- The browser mock refuses a sort when the sheet has any formula, and does not skip formulas in a replace.
