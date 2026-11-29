# The AI server (`kola-hub-mcp`)

A small console program that lets an AI tool the person already uses work with Kola Hub's tools, through the Model
Context Protocol (MCP). Kola Hub itself contains no AI model.

## Rules

- **Standard input and output only.** Newline-delimited JSON-RPC 2.0. No HTTP, no sockets, no network crates.
- **Off by default.** Every tool call reads the settings again and refuses unless `aiAccess` is true.
- **Only projects already opened in the app.** No tool takes a path or opens a new folder.
- **No paths in any result**, only opaque ids and names.
- Not offered: emptying Recently deleted, backup, restore and test (the passphrase would end up in the AI
  conversation), forgetting projects, changing settings.
- Everything goes through `kh-service`, with its limits. Originals are never changed.
- What a tool returns from a file is data from that file. Tool descriptions say so, because a file can contain
  text that tries to instruct the assistant.
- One request at a time. A request line over 4 MiB is refused. A broken line gets a JSON-RPC error and the server
  keeps running. Nothing but protocol messages goes to standard output.

## Protocol

`initialize` (answer with the client's protocol version when it is one we know, otherwise our newest),
`notifications/initialized` (no answer), `ping`, `tools/list`, `tools/call`. Unknown methods get `-32601`. A tool
that fails returns a normal result with `isError: true` and the plain message and code from `kh-service`.

## Data folder

`kh_service::data_dir::default_data_dir()`, or `KH_DATA_DIR`.

## Tools

| Tool | Arguments | Changes anything |
|------|-----------|------------------|
| `list_projects` | | no |
| `list_files` | `projectId` | no |
| `read_rows` | `projectId`, `fileId`, `start`, `count` (at most 100) | no |
| `profile_file` | `projectId`, `fileId` | no |
| `suggest_spelling_groups` | `projectId`, `fileId`, `column` | no |
| `preview_step` | `projectId`, `fileId`, `step`, `start`, `count` | no |
| `list_steps` | `projectId`, `fileId` | no |
| `add_step` | `projectId`, `fileId`, `step` | saved step list |
| `remove_step` | `projectId`, `fileId`, `index` | saved step list |
| `reuse_steps` | `projectId`, `fileId`, `fromFileId` | saved step list |
| `save_cleaned_copy` | `projectId`, `fileId`, `sheet` | writes a new file beside the original: `.csv` for a CSV file, `.xlsx` for an Excel file |
| `list_trash` | `projectId` | no |
| `move_to_trash` | `projectId`, `fileId` | moves a file to Recently deleted |
| `restore_from_trash` | `projectId`, `trashId` | moves it back |

The tools for the other modules only read, or write a new file beside the original. Each opens a read-only session
in `kh-service`, does its work and closes the session again, also when it fails.

A read-only session never reads, writes, sets aside, replays or removes a recovery file or other work-folder state
the window keeps: the Docs, Sheets, Slides and Dashboards safety copies stay exactly as they are, and a document or
workbook is read as it is on disk, not as the window left it unsaved. Annotate tools read a private copy of the labels
database in a temporary folder that is removed afterwards, so the project's own database is never opened, switched to
another mode or brought to a newer version, and a project with no labels yet gets none made. A test keeps a pending
safety copy for each module and checks every tool leaves it byte for byte the same. The Clean tools are the one
exception that is on purpose: `add_step`, `remove_step` and `reuse_steps` save the step list, as the window does.

| Tool | Arguments | Changes anything |
|------|-----------|------------------|
| `sheets_list_files` | `projectId` | no |
| `sheets_read` | `projectId`, `fileId`, `sheet`, `start`, `startColumn`, `count` (at most 100 rows, 26 columns) | no |
| `sheets_export_copy` | `projectId`, `fileId`, `sheet`, `format` (`xlsx` or `csv`) | writes a new file beside the original |
| `dashboards_list` | `projectId` | no |
| `dashboards_evaluate` | `projectId`, `fileId`, `sheet`, `dashboardFileId` | no, nothing is saved |
| `docs_list` | `projectId` | no |
| `docs_read` | `projectId`, `fileId` | no |
| `docs_export_word` | `projectId`, `fileId` | writes a new file beside the original |
| `slides_list` | `projectId` | no |
| `slides_read` | `projectId`, `fileId` | no |
| `slides_export_powerpoint` | `projectId`, `fileId` | writes a new file beside the original |
| `annotate_list_sets` | `projectId` | no |
| `annotate_read_records` | `projectId`, `setId`, `start`, `count` (at most 100) | no |

An answer over 512 KiB is refused with `result-too-large`. Annotate export is not offered, because `kh-service`
only exports to a path the person chooses.

Each tool declares a JSON schema, including every `step` shape, and the `readOnlyHint` and `destructiveHint`
annotations.

## Two programs, one project

The window and the server can have the same project open. If the saved step list changed since a session loaded
it, saving the list fails with `steps-changed-elsewhere` and nothing is overwritten.
