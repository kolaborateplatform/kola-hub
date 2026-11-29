# Excel reader: gaps left on purpose

- A broken workbook could still make `calamine` panic, and release builds close on a panic. The checks refuse the
  cases we found (huge declared counts, backwards sheet sizes). Run `cargo fuzz` on the reader before 1.0.
- Every part is unpacked twice, once to check and once to read. Measure on the reference machine.
- A sheet is held in memory as a list of cells and then copied into a table.
- Cell styles are not read.
