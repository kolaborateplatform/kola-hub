# Memory limit inside a Clean run

Steps that add text stop at 384 MiB of cells and 192 MiB of new text in one step. The service still measures the
cleaned table only after the run, and saved step lists are limited when written, not when read from the project
database.
