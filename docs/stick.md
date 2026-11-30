# Making a USB stick

For the person who hands sticks out. You need Node and a folder of one release that is already downloaded:
the offline and small Windows installers, the Mac disk image, `SHA256SUMS` and `update.json`.

Make a stick (the stick folder must be empty, or made by this tool):

    node scripts/make-stick.mjs <release folder> <stick folder> --public-key <base64> --helper "Ask Sam on 555 0100"

The tool checks the signature, every size and every fingerprint before it writes anything. It then copies each file
under a temporary name, renames it, and reads it back to check it.

Check a stick that has been shared around:

    node scripts/make-stick.mjs --check <stick folder> --public-key <base64>

It says in plain words what is damaged. The fix is to make the stick again.

The stick holds `1 START HERE.html`, `2 Install Kola Hub.exe`, `For Mac`, `Practice files`, `Help and guides`
(a printable A4 card), `who-helps.txt` and `update`. The file `.kola-hub-stick.json` lists what the tool wrote.
Words for the pages are in `stick/text.en.json`; add `text.<language>.json` and pass `--lang <language>`.
