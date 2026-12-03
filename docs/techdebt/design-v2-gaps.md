# Design file version 2: what is not there yet

- No resize command for paths and groups. Scaling a path means sending the whole path with `setItem`, so a
  pen-tool drag of a large path sends up to 5,000 points per step. The 50 ms drag budget with that many points is
  not measured.
- Align and distribute refuse items inside a turned group. Only top level and unturned groups are supported.
- The page list, page switching, and page export (PNG and PDF of every page) have no screen yet. The preview in
  the browser keeps one page and refuses the page commands.
- Selection handles are drawn for the unturned box, so resizing a turned item looks wrong until the editor
  learns about rotation.
- A group holds one "picture missing" flag for everything inside it.
- Ungrouping a turned group folds its turn into each child and can drift by up to 0.05 mm from rounding.

Points of a path inside a turned group cannot be edited; ungroup first.
