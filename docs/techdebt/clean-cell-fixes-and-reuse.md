# Typed cell fixes belong to one file

A "set cell" step is keyed by source row, so it stays right while the steps change. Run on a different file, the same
row number is a different row. Use `StepList::without_cell_fixes` when a list is saved to reuse. The service still
keeps its own fixes outside the step list until it switches to the step.

A file saved partly in Windows-1252 is decoded cell by cell: cells that are valid UTF-8 stay as they are.
