# Sheets screen gaps

- Very large sheets (over ~500,000 rows) rely on native CSS scroll height, which browsers cap around 15 to 33 million pixels; custom virtual scroll mapping is deferred to the shared grid scroll-mapping pass in `docs/plans/six-tools.md`.
- Column width drag-resizing uses mouse events; keyboard users set widths through the toolbar width input.
- Real desktop Tauri window walkthrough (live `kh-sheets` / `kh-calc` backend, crash-journal replay on disk, and real system clipboard integration) is not yet verified in this wave; verification used TypeScript builds, `kh-settings` tests and the browser preview mock.
