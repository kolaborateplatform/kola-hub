# Dashboards screen gaps

- Page picture export draws number tiles and rendered SVG charts onto a 2D canvas without filters or blocked-column banners, and uses a fixed 1280px layout rather than capturing the live DOM.
- Saving a chart or page picture uses browser Blob downloads (`<a download>`) because the Dashboards command contract has no native save-image command; this should be verified in the real Tauri window on Windows and macOS.
- Real Tauri window walkthrough (including printing through the system print window) is not yet verified in this wave; only TypeScript builds, `kh-settings` tests and browser preview were run.
