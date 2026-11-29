# Annotate engine gaps

- Cohen's kappa is only given for single-label sets. Multi-label sets show percent agreement only (exact match of label sets).
- Export builds all rows in memory first. Fine at the 200,000 record cap, not for more.
- JSON Lines is written inside `kh-annotate`. It should move to `kh-formats` when the COCO and YOLO writers arrive.
- Undo keeps the last 1,000 changes per set. There is no delete-set call yet (Recently deleted is the place for it).
- Time per label was measured on an SSD on macOS only. Spinning disk and Windows are not measured.
- Labels and pack files are one JSON document, read whole under a size limit (not streamed).
