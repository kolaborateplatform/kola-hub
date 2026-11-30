This is an early test build. Please use copies of your files, and tell us what goes wrong by opening an issue.

## What is new in 0.3.1

- A small release to check that updating from inside the app works. Nothing else has changed since 0.3.0.

## What is new in 0.3.0

- Kola Hub can update itself. When online it checks about once a day, tells you on Home, and installs only when you
  ask. You can turn the check off in Settings.
- Slides can add a slide with the numbers of a chart from a saved dashboard.
- Large tables in Sheets and Clean can be scrolled to the last row.
- Sheets opens columns wide enough to read dates.
- Tighter limits on very large or unusual files, and smaller screen fixes.

## Known limits in this build

- Nothing has been opened in Microsoft Office yet, and printing has not been tried on Windows.
- It has not been tried on an older Windows laptop.
- On a Mac, Save as PDF suggests the app name instead of the document name.

## Windows 10 and 11 (64-bit)

1. Download one installer:
   - `x64-setup.exe` is small. Use this one if the computer is online.
   - `x64-offline-setup.exe` is much larger and installs with no internet, for example from a USB stick.
2. Open it. Windows may say "Windows protected your PC" because the installer is not signed yet. Choose
   **More info**, then **Run anyway**.
3. It installs for your user only and does not need an administrator.

## Mac (Apple silicon: M1 or newer)

1. Download the file ending in `.dmg`, open it and drag Kola Hub into Applications.
2. Open Kola Hub. macOS will refuse the first time because the app is not signed with an Apple certificate.
   Open **System Settings**, then **Privacy & Security**, and choose **Open Anyway**.

## Check your download (optional)

Compare the file's SHA-256 with its line in `SHA256SUMS`. On Windows: `certutil -hashfile <file> SHA256`.
On a Mac: `shasum -a 256 <file>`.
