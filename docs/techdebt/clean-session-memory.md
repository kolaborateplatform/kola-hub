# A Clean session holds the file twice when steps are on

Each open Clean session keeps the table as read, plus the cleaned table when at least one step is enabled. With no
enabled steps the result shares the first table, so there is one copy. Sessions are counted by the memory their
tables hold (400 MiB shared, one table at most 192 MiB of cell text), and at most three can be open. The cleaned
copy is measured after the steps run, so the memory is used for a moment before a too-large copy is refused. Reading
rows back from disk on demand would halve this, at the cost of speed.
