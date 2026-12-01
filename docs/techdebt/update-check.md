# Update check: what is left out

- Updating from a stick works, but it has not been tried on a real stick or on a real Windows computer.
- On a Mac the app opens the disk image and the person drags it into Applications, because builds are not signed by
  Apple.
- A running AI server program (`kola-hub-mcp`) may stop the Windows installer replacing it until it is closed.
- On a drive that cannot lock files, a second copy can open. The installer then asks before closing anything.
- The installer is checked again just before it starts; a program already running as the same person could still
  swap it in the instant between.
- There is one release key and no way to change it. If it is lost, people install the next version by hand.
- Someone who controls the download site could keep serving an old signed list and hide a newer version. They cannot
  offer anything that was not signed with the release key, or anything older than what is installed.
- Download progress shows no percentage and cannot be cancelled.
- The real "Close and update" path has not been run on a Windows computer by hand.
- Windows installers are still not code-signed (spec decision 7, a certificate costs money). The update trusts the
  signed list and the file's SHA-256.
- The signing key is a repository secret, so anyone who may push a version tag could misuse it. A protected GitHub
  environment limited to release tags would narrow that.
