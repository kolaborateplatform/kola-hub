# Unmaintained font crates behind the PDF writer

`rustybuzz` and `ttf-parser` come in through `krilla-svg` and are ignored in `deny.toml`. They only read the fonts
shipped with the app. Remove both entries when `krilla-svg` and `usvg` move to maintained replacements.
