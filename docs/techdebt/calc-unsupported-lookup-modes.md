# Some lookup and wildcard cases give "cannot calculate"

`kh-calc` returns `#NAME?` instead of guessing for: the `~` escape in `COUNTIF` and `MATCH` patterns, `XLOOKUP` with a
match mode or search mode other than exact and first to last, `XLOOKUP` over a table of several columns, and approximate
`VLOOKUP` or `HLOOKUP` over cells that are not sorted. Implement them when a real workbook needs them.

A formula is also limited to 1,000 operators, 4,000,000 cells read in total, and 32,767 characters of text.
