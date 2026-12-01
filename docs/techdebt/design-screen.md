# Posters screen shortcuts

- **Live drag re-renders the SVG**: While dragging or resizing an item, `drag.ts` replaces the inner `<svg>` on pointer move so wrapped text and guides stay exact. If a page nears the 200-item cap on a slow laptop, mutating only the dragged `<g>` transform during move and re-wrapping text on resize would cut frame time.
- **Bulk problem list display cap**: `bulk.ts` scans all rows up to 500 for overflow and empty placeholders, but renders at most 60 problem lines in the panel to keep the DOM short. Add paging or a "show all" toggle if users need to inspect more than 60 failing rows at once.
- **Print and PNG export not yet checked on desktop**: `@page posters` CSSOM sizing and offline Poppins `data:` PNG export have not been run in Tauri on Windows or macOS yet.
