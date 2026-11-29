# Office compatibility test gaps

- The checks follow the Open XML element order and reference rules by hand. They are not run against the published schemas, so a rule nobody listed can still slip through.
- Nothing here has been opened in Excel, Word or PowerPoint. LibreOffice conversion tests skip when `soffice` cannot start (it could not on the machine used to write them).
- The three crates each carry a small copy of the XML tree helper in their tests. It could move to a shared test crate.
