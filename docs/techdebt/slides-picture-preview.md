# Slides: pictures are still sent whole to the screen

- No image decoder that reads JPEG is a dependency (only a PNG reader is, for other tools), so there is no
  command that returns a small preview. Adding one needs a maintainer to approve a permissive JPEG decoder.
- Until then the editor keeps only the picture of the slide on screen in memory and releases the rest. The full
  screen show and print still load every picture whole, capped by bytes (about 24 MB of text) and by count.
- Slides does not send typed text after a short pause (Docs does), so a crash can lose a few seconds of typing.
- A chart slide is a copy of the numbers. It cannot be refreshed from the dashboard later.
