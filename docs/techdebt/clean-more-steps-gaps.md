# Clean "should" steps: gaps left on purpose

- Fill empty cells takes one typed value only, not "the cell above".
- Find and replace and "keep rows" compare plain text. Case-insensitive matching uses simple lower-casing, so rare
  letters that change length in other cases may not match.
- The table preview widens a column only for the older steps (`previewTargetIndices` in `ui/src/grid.ts` does not list
  the new ones), so a changed cell can look cramped. Needs a small change in that shared file.
- A preview of split, join, remove and move shows the old columns with the change inside them, not the new column layout.
- Annotate is opened by waiting up to two seconds for its session. A screen-level "open this file" call would be cleaner.
- Dashboards opens an Excel copy on its first sheet.
