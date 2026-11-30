# Parser limits still open

From the 30 November parser review. None can crash the app by itself on a normal computer, each can cost much memory.

- Word and Markdown count only top level blocks against a limit. Text spans, table rows and list items inside them have no shared budget, and Markdown checks its block limit after building.
- The Word XML reader copies every attribute of every element.
- One very large XML tag or text value in a workbook is read whole before any limit.
- A Markdown file with a table over 256 columns or 500,000 cells is refused as too big, without naming the table.
- Not read line by line: Annotate set checks, Dashboards chart and total code, and the Excel library itself.
