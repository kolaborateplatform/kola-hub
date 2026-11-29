# Two copies of "save a new file beside the original"

Clean (`clean/files.rs`) and Sheets (`sheets/files.rs`) each have their own loop for saving a copy with another extension,
and both work only at the top of the project folder. Proper fix: one helper in `kh-store` beside `save_beside` that takes the
extension.
