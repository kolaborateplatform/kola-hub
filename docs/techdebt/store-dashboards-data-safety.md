# Shortcuts left in the store and Dashboards data-safety fix

- The editing lock is taken only when a folder is opened (`project_open`, `project_open_folder`). A second window is refused outright; there is no read-only mode yet.
- Deleted files keep a `files` row pointing at `.kola-hub/trashed/<id>`. Rows of items removed for good are not cleaned up.
- Set-aside recovery files (`.old`) are capped at 5 per file but still cannot be opened from the app.
- The lock is held until the app closes, even after switching to another folder.
