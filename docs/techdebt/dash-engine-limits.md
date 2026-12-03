# Dashboards engine shortcuts

- Numbers and dates are read with Clean's readers (`1,200`, `UGX 1200`, `12 Nov 2026`). A date such as `03/12/2026` is read only when another cell in the same column settles day or month first; otherwise it is counted as unclear and left out. The order is judged per column, so a column that mixes both orders keeps its unclear cells out. The browser-only mock still reads plain shapes.
- When a chart has more than 500 groups or 12 series, the most filled ones are kept and the rest become Other. For
  month and week groups the newest 499 are kept instead, and the earlier ones become one Other group placed first, so
  the order stays in time.
- Equals and OneOf filters compare text exactly (`5` and `5.0` differ).
- The definition holds no link to its source table. The service keeps that link in a note in the work folder, so a copy of the `.khdash` file moved to another folder, or restored from a backup without the work folder, no longer finds its table.
