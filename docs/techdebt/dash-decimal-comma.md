# Decimal commas in Dashboards

Dashboards now count cells whose comma may be a decimal point and show the count as a note, but they still read
a comma as a thousands separator, as in Clean. `12,50` is not a number here (left out and counted as a non-number)
and `12,500` meant as twelve and a half is added up as 12500.

What is left:

- A column that holds only `12,500` style cells gives no warning, because it looks the same as ordinary thousands.
- `1.234,50` (dot for thousands, comma for decimals) is not recognised, so it gets no decimal warning.
- Filters on a number column do not count decimal commas.
- There is still no choice on the column for how to read commas.
