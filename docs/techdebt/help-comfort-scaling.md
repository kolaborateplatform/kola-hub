# Help icon and Comfort text scaling

- `ui/src/screens/help/comfort.ts` renders the question-mark icon inline instead of adding a `"help"` entry to `ui/src/dom.ts` because `dom.ts` was outside the W18/W19 file list. Move it into `dom.ts` when convenient.
- Comfort text sizes (`Large`, `Larger`) override shared shell, card, button, input and Help font sizes from `ui/src/styles/help.css`. Tool-specific stylesheets (`clean.css`, `sheets.css`, `docs.css`, `slides.css`, `dashboards.css`, `annotate.css`, `posters.css`) still declare fixed `px` sizes for inner tool widgets; migrating shared sizing to `rem` or CSS variables would scale every tool uniformly.
- `help.css` is loaded at start-up when Large, Larger or Stronger contrast is enabled; at default settings it remains lazy-loaded on first open of Help.
