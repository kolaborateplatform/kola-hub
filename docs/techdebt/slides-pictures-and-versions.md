# Slides: picture preview and version clutter

- The interface cannot show a picture yet. No command returns picture bytes, and a data link would cost memory on
  small laptops. A screen needs either a small preview command or a size-limited thumbnail.
- Every save writes a new file (`(saved)`, `(saved 2)`), as the rules require. Nothing tidies old versions.
- The safety copy of a deck is the whole deck JSON on every change. Fine at the 4 MiB limit, wasteful for large decks.
- A picture file is read again for each check (open, add, change that names a new one, export). Header-only
  reading for JPEG would avoid reading whole files.
