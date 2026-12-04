# Posters picture settings

- The drawing (turn, mirror, crop, black and white, brightness and contrast) has not been compared pixel by pixel in the desktop app on macOS or Windows. The same SVG is used everywhere, but SVG filters and nested `svg` elements are drawn by each web view.
- There is no test runner for the interface yet, so the box arithmetic in `ui/src/screens/posters/picture-adjust.ts` (turn, flip and crop composition) has no test kept in the repository.
- The crop number boxes take whole percents. The handles and the arrow keys on a handle (1%, or 0.1% with Shift) reach every thousandth.
- While cropping, the whole picture is drawn at the size the box would have with no crop. The page window clips the drawing, so a handle that falls outside the page cannot be dragged: use the number boxes or the arrow keys.
- A box that no longer matches the shape of the kept part (resized by hand after cropping) fills as `fit` says, so the next crop edit moves edges in proportion to the box, not to the picture.
- Contrast and brightness are a straight line on each colour channel. There are no curves, levels or sharpening.
