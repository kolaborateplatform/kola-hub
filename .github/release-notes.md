This is an early test build. Please use copies of your files, and tell us what goes wrong by opening an issue.

## What is new in 0.7.0

- Posters is now called Canvas. Your saved design files open as before.
- Canvas lines can be attached to shapes, with arrow heads. They follow when you move a shape.
- Canvas can turn a line into a shape.
- Canvas can add an SVG file, such as a logo, as shapes you can edit. It tells you what it left out. Some files
  are refused, for example ones that use line markers.

## What is new in 0.6.0

- Posters is no longer marked "Soon". It is new, so please tell us what goes wrong.
- Posters can crop, turn and flip a picture, change brightness and contrast, and make it black and white. The
  picture file is never changed.
- Posters can join shapes, cut one out of another, or keep only where they overlap.
- Fixed: in Posters you could not choose more than one item, so grouping and lining items up with each other did
  not work.
- Fixed: double clicking a cell in Clean now opens the cell fix box.

## What is new in 0.5.0

- Posters has a pen tool, point editing, groups, layers, zoom, any colour with blends, and saving as SVG. Design
  files now hold several pages. Older design files still open. Posters is still marked "Soon".
- Sheets can make charts from a selection and keeps them in Excel files. It also has a filter view, sorting by up to
  three columns, and renaming, moving and deleting sheets.
- Slides can open the text, tables and speaker notes of a PowerPoint file as a new presentation.
- Docs can remove table rows and columns, adds page numbers to Word files, and warns about Markdown marks it cannot keep.
- Dashboards read more number and date shapes, and warn when a comma may mean a decimal point.
- Clean lets you fix one cell from the table, and reusing saved steps works for any sheet.
- Annotate can label rows from an Excel file, redo, and delete a set.
- The library that reads Excel files has a security fix.

## What is new in 0.4.0

- Tools are grouped as Data, Documents and Design. "Find a tool" searches by everyday words such as "certificate" or
  "Excel". The number shortcuts now follow the side bar, so some have changed.
- Posters, an early new tool: posters, flyers, certificates and social pictures, saved as a picture or as a PDF at the
  exact paper size, and one certificate for each name in a list. It is still marked "Soon" while we test it.
- Help on every screen, with steps for when something is wrong, larger text and stronger contrast.
- Home starts from what you want to do, with an example project and new projects made for you.
- Update from a USB stick with no internet. Kola Hub opens only once at a time.
- On Windows, the installer asks one question, and "Close and update" runs by itself after this version.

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

- Nothing has been opened in Microsoft Office yet.
- A PowerPoint slide title is only recognised when the file marks it as a title. Other text becomes points.
- Canvas has been tried on a Mac and not yet on a real Windows computer. Text in its PDF files cannot be selected.
- Updating from a real USB stick has not been tried.
- It has not been tried on an older Windows laptop.
- Printing from other tools has not been tried on Windows, and on a Mac it ignores the page size.
- On a Mac, Save as PDF from the print window may suggest the app name instead of the document name.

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
