# Update check: what is left out

- "Install an update from a file" with no internet (spec section 9) is not built. The USB route is still running the
  installer by hand.
- On a Mac the app opens the disk image and the person drags it into Applications, because builds are not signed by
  Apple.
- A running AI server program (`kola-hub-mcp`) may stop the Windows installer replacing it until it is closed.
- There is one release key and no way to change it. If it is lost, people install the next version by hand.
- Someone who controls the download site could keep serving an old signed list and hide a newer version. They cannot
  offer anything that was not signed with the release key, or anything older than what is installed.
- Download progress shows no percentage and cannot be cancelled.
- The real "Close and update" path has not been run on a Windows computer by hand.
- Windows installers are still not code-signed (spec decision 7, a certificate costs money). The update trusts the
  signed list and the file's SHA-256.
- The signing key is a repository secret, so anyone who may push a version tag could misuse it. A protected GitHub
  environment limited to release tags would narrow that.
