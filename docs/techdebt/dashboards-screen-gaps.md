# Dashboards screen gaps

- Page picture export draws number tiles and rendered SVG charts onto a 2D canvas without filters or blocked-column banners, and uses a fixed 1280px layout rather than capturing the live DOM.
- Saving a chart or page picture goes through a native save dialog (`dash_save_picture`). It has been tested in Rust and in the browser preview only, not in the real window on Windows and macOS.
- Real Tauri window walkthrough (including printing through the system print window) is not yet verified in this wave; only TypeScript builds, `kh-settings` tests and browser preview were run.
