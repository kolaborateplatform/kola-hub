# Service limits: not proven at full size

- The Sheets Excel limits (shared text and unpacked size) are set, but no test builds a workbook that reaches them,
  because a file big enough to hit 64 MB of shared text is too large to build in a unit test. The limits themselves are
  tested in `kh-formats`.
- Dashboards memory is charged when the table is read, so one table of up to 192 MB can briefly exist before it is
  refused for lack of room.
- A recovered Docs journal is parsed before its paragraph count is checked, so a journal near 96 MB still allocates once.
