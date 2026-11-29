# Slides text fit is an estimate

The fit rules guess line width from the number of characters (0.55 of the font size), not from real font
metrics. Text in other scripts or very wide letters may still spill. Written files have not yet been opened by
hand in PowerPoint or LibreOffice, and layout at 1366 by 768 is not checked on screen.

Also left out for now: nested bullet levels, bold and italic runs, reading a `.pptx`, charts, and a Markdown
reader (`pulldown-cmark` was allowed but not needed).
