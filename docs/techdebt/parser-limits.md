# Parser limits still open

From the 30 November parser review. None can crash the app by itself on a normal computer, each can cost much memory.

- One very large XML tag or text value in a workbook is read whole before any limit.
- A Markdown file with a table over 256 columns or 500,000 cells is refused as too big, without naming the table.
- The Excel library itself has not been read line by line.
- Dashboards count rows per group key in one map before the cap, so a table with millions of different values in the group column costs memory in proportion. The table is already in memory, so it is about one more copy of the keys.
- Annotate export copies every record's text twice before writing a CSV. It stays under the 64 MB text limit.

Done: Word and Markdown share one budget of 1,000,000 text spans, table cells and list items per document
(Word leaves out the rest and reports it as too long, Markdown refuses the file). The Word XML reader keeps at most 32
attributes per element. Annotate set checks and Dashboards chart and total code were read line by line.
