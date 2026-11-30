This is an early test build. Please use copies of your files, and tell us what goes wrong by opening an issue.

## What is new in 0.2.0

- Six tools instead of one: Clean, Sheets, Docs, Slides, Dashboards and Annotate.
- Excel files open and save, with number formats, column widths, a frozen heading row and dates.
- Clean can split and join columns, find and replace, fill empty cells, change capital letters, filter rows and more.
- Sheets can find and replace and sort. Docs can copy in a table from a file and start from a template.
- Dashboards can save the numbers and charts as an Excel workbook.
- Work that is not saved yet is kept after a crash, and a folder can be open in only one window.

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
