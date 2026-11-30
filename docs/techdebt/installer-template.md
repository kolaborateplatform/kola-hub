# We keep our own copy of Tauri's installer template

Tauri has no setting to remove the installer's folder, start menu and reinstall pages, so
`crates/kh-app/installer/installer.nsi` is a copy of the 2.12.6 template with our changes.

- When the Tauri CLI version changes, compare the new template with ours and carry the changes over.
- Only the Windows build proves it works. Nobody has run it yet on a clean Windows 10 or 11.
- The size check skips network shares. Windows 10 is found with the NSIS version check.
- A reinstall over the same version no longer asks; files are copied over the old ones.
