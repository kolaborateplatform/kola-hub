# AI server has no Posters tools

- `kh-mcp` has no tool that reads or makes a `.khdesign` file. `design_open_read_only` is ready in `kh-service`, so
  a read tool can be added without changing the engine.
- `FileKind::Design` exists in `kh-service`, but the `FileKind` type in `ui/src/types.ts` does not list `"design"`
  yet. Until it does, the file list can send a kind the interface does not name.
