# Annotate wiring shortcuts

- `kh-service` hard-codes the project database file name (`project.sqlite`) because `kh-store` keeps it private.
  A test checks the file is there. Better: `Project` exposes the database path to Rust code.
- Annotate opens its own SQLite connection beside the project's one (both WAL, busy timeout 5 s). A single shared
  connection would avoid lock waits.
- Saving a pack, labels file or export uses a name the person typed in a dialog and refuses a name already taken,
  even if the person agreed to replace it in the dialog. A save-beside style numbering could be offered instead.
- Annotate reads only CSV tables. Excel files wait for the Clean xlsx work.
- The browser mock follows the contract but not every engine rule (no kappa, simple agreement).
