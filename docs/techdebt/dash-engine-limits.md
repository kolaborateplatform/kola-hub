# Dashboards engine shortcuts

- Numbers are read only in the plain shape Clean writes (`1200.5`). `1,200` and `UGX 1200` count as "not a number" and are
  reported. Reading them here would duplicate Clean's rules.
- Dates are read only as `YYYY-MM-DD`. Other shapes are counted as unreadable, never guessed.
- When a chart has more than 500 groups or 12 series, the most filled ones are kept and the rest become Other. For
  month and week groups the newest 499 are kept instead, and the earlier ones become one Other group placed first, so
  the order stays in time. The screen still names it "Other"; it should say "Earlier" for date groups (UI change needed).
- Equals and OneOf filters compare text exactly (`5` and `5.0` differ).
- The definition holds no link to its source table. The service keeps that link in a note in the work folder, so a copy of the `.khdash` file moved to another folder, or restored from a backup without the work folder, no longer finds its table.
