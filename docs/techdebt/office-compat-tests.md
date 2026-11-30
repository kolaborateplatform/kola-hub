# Office compatibility test gaps

- The checks follow the Open XML element order and reference rules by hand. They are not run against the published schemas, so a rule nobody listed can still slip through.
- Nothing here has been opened in Excel, Word or PowerPoint. LibreOffice conversion tests run only with `KH_SOFFICE=1`, because a sandboxed
  `soffice` aborts and macOS shows a crash window. Run them by hand, outside a sandbox, before a release; they passed on
  macOS on 30 November 2026. CI does not run them.
- The three crates each carry a small copy of the XML tree helper in their tests. It could move to a shared test crate.
