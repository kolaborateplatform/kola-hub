# Sheets engine shortcuts

- Range subscriptions are indexed by column, not by row. A column with very many range formulas makes finding dependants a linear scan.
- A date with a time of day keeps the time in its value but shows only the date.
- Copying an unsupported formula to a new place loses its saved value (shows #NAME?).
- No column-wide default format. Formatting creates blank cells that count toward the 1,000,000 cell limit.
- Inserting or deleting rows does not move frozen rows.
- The journal does not name its base file; the caller must pair it with the right file.
- No rename or delete sheet.
- Circular cells export as the error text #CIRC!; the writer must handle that.
- The Fx hasher has no collision defence.
