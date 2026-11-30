# Plan: install, first use and help for people new to computers

Written 30 November 2026. Status: **approved to build** on 30 November 2026, with the decisions below. If it
disagrees with `docs/BUILD_SPEC.md`, the spec wins.

## Decisions taken on 30 November 2026

- Signing is parked while we are testing on our own devices. Section 3.2 stays as the record for later.
- Stick tests need a real stick, planned for 1 December 2026. The stick files and the stick maker are built first.
- Build the other work now. Running from the stick (section 5) waits for the stick test.
- Working defaults until a maintainer says otherwise: install from the stick; English only, with every new string
  in the catalogue; online updates become one press once only one copy of the app can run.

Facts are marked **Checked** (read in the code, measured here, or read on the owner's own page) or **Unverified**
(reports, or not yet tried by us).

## 1. Who we plan for, and what success means

One person, shared or second-hand Windows laptop, maybe never installed a program, reads simple English or another
language first, no internet, no administrator account, little free disk. Someone hands them a USB stick.

Success (proposed test): given only the stick and the printed card, they open Kola Hub and save a first file without
anyone speaking to them, in under 10 minutes. Measured with 5 people per language before 1.0.

Rules that do not change: no network except the update check, no accounts, nothing sent automatically, no support
server, budgets in spec section 4.

## 2. "Installable on a flash drive" can mean two things

| | A. Install from the stick | B. Run from the stick |
|---|---|---|
| What the person does | Opens the stick, installs, then removes it | Opens the stick and uses the app there |
| Files and settings | On the computer | On the stick, travel with the person |
| Works on a locked or shared computer | Needs permission to install for their user | May work where installing is blocked (Unverified) |
| New engineering | Small | Medium to large (section 5) |
| Main risk | Windows warnings | Stick pulled out mid save, slow sticks, antivirus, web view runtime |

Recommendation: ship A first, run a one week test of B, then decide. Both can sit on the same stick.

## 3. The journey, stage by stage

### 3.1 Getting the file

| Problem today | Build | Proof |
|---|---|---|
| Browsers may warn about an uncommon download before Windows does (Unverified) | Pictures of every prompt on the download page, captured on a clean virtual machine | Walk it in Edge and Chrome |
| The page assumes reading and choosing | One "Which computer do you have?" helper with pictures; one main button | Watched users |
| 302 MB offline installer costs data | Say "download once, copy to sticks"; offer it only for that | Page review |
| Stick format may decide whether Windows warns: copies on FAT32 or exFAT carry no "from the internet" mark (Unverified) | Test both formats; state one format in the stick guide | Real stick, clean Windows 10 and 11 |

### 3.2 Windows and Mac warnings (the biggest blocker)

Checked, Microsoft's Smart App Control questions page: when its cloud service cannot judge an unsigned app it
blocks it, there is no way to allow a single app, and "in most cases" it turns on by itself. A person would have to
switch the protection off, which we should never ask of this audience. Whether it blocks files run from a stick is
Unverified. Our installers are not signed (spec decision 7, still open).

| Route | Cost | Name Windows shows | Catch |
|---|---|---|---|
| Stay unsigned | None | Unknown publisher | SmartScreen warning on downloads; Smart App Control can block with no per app bypass |
| SignPath Foundation (open source programme) | Free | SignPath Foundation | Terms (marked draft) bar proprietary components, need verifiable reputation and a manual approval per release. Our offline installer carries Microsoft's web view installer: ask them whether that is allowed |
| Azure Artifact Signing | About US$10 a month | The organisation | Organisations only in a listed set of countries; Uganda is not listed. Needs an entity in a listed country |
| Certificate from a certificate authority, organisation | Yearly fee, quote needed | The organisation | Identity checks; key held in hardware or a cloud service |
| Certum open source certificate | About €69 a year listed, confirm | The individual's own name | Individuals only |
| Microsoft Store package | Account reported free (Unverified) | The organisation, signed by Microsoft | Online only; does not sign the stick installer. Reaches computers limited to Store apps |

Microsoft's page also says a newly signed file can still warn until it earns reputation, and that costlier extended
certificates no longer skip that. So signing reduces warnings; it does not promise none.

Recommendation: apply to SignPath and ask for an organisation certificate quote in the same week; decide when both
answer.

Mac: removing "Open Anyway" needs Apple's developer programme (US$99 a year, not rechecked). Second priority.

Also build: a "Windows is blocking this" page in the stick guide, with pictures, saying who to ask. Antivirus false
alarms: submit each release to Microsoft for analysis and record results.

### 3.3 The installer

Checked: today's Windows update walk needed "Next" four times and then "Finish". The Tauri 2.12.6 template shows
welcome, reinstall, folder, start menu, progress and finish pages. We saw no free space check in it and no refusal
of 32-bit Windows.

| Build | Notes | Proof |
|---|---|---|
| One screen: **Install**, progress, then **Open Kola Hub** ticked and a desktop shortcut ticked | No setting removes the pages, so we keep our own template (record in `docs/techdebt/`), or start the installer in its progress only mode | Automated Windows test counts presses |
| Plain refusal before anything is copied: "This computer is too old" (32-bit, Windows 7 or 8, low space) with what to do | Installer check | Virtual machines |
| Real app icon, installer pictures, a name a person recognises | Today the icon is a plain green square (Checked) | Look at it |
| Installer languages | Which languages the installer tool ships is Unverified; Luganda likely needs our own file | Native reader |
| Install for this user only, no administrator | Already so (Checked). Test on a standard account | Clean Windows 10 |

### 3.4 First opening

| Problem | Build | Proof |
|---|---|---|
| A 28 second first launch is listed with no cause found (Checked in the six tools plan). People click again and again | Find the cause. Show "Kola Hub is opening" within one second | Timed on the reference laptop |
| Nothing stops a second copy | One copy only; a second click brings the window forward. A new plugin needs a reason, licence and size check | Double click test |
| First screen asks for a folder | See 3.5 | Watched users |

### 3.5 The first real job

Folders and file pickers are the hardest part for this person.

- **Try an example.** A small invented project that copies itself to Documents (already listed as tech debt).
- **Start something new.** Makes a folder in Documents with no file window.
- **Use a file someone gave me.** Shows Downloads, Desktop and plugged in sticks, copies the file into a project.
- **Home by task, not tool name:** "Fix a messy list", "Write a letter", "Add up numbers", "Make a chart",
  "Show slides", "Sort answers into groups".
- **Language choice** on first opening, once a second language exists.
- **Show where it went** after every save: "Saved in this folder", with a button that opens it.

### 3.6 Help inside the app, offline

| Build | Detail |
|---|---|
| A "?" on every screen | One short page per screen: pictures, numbered steps, no jargon |
| "Show me" | Highlights the next button for the three most common jobs. Start with one tool and test it |
| "Something is wrong" | Steps for: cannot find my file, will not open, looks different, disk full, forgot backup words |
| **Copy problem details** | App version, Windows version, free disk, recent error codes. No file names, paths or contents. Shows the exact text first. Also saves it to the stick. Never sends it |
| **Who helps me** | Name and phone read from a file on the stick, written by whoever hands it out. Never in this repository |
| Comfort | Larger text setting, high contrast, words beside every icon, works with mouse only and keyboard only |
| Safety messages | "Your original file is safe" wherever people hesitate; undo stated plainly |

The download page says to open a GitHub issue. This person has no account. Replace it with "ask the person who gave
you this", plus the issue link for helpers.

### 3.7 Staying up to date

| Build | Notes |
|---|---|
| **Update from a stick** | Required by spec section 9, not built. The stick carries the signed update list and installer; the app checks the signature and hash it already knows, then installs. Works with no internet |
| Fewer presses online | The installer's progress only mode (`/UPDATE /P /R`) reopens the app with nothing to press. Catch (Checked): it closes any other running copy without asking, so do the one copy rule first |
| Never go backwards | An older stick must not replace a newer app |
| Mac | Still drag and replace until signed |

### 3.8 Moving on and recovering

Uninstalling keeps project folders (say so on that screen; test it). Shared computers: a "clear my recent list"
button. A broken settings file already falls back to defaults (Checked). Backups to a stick need a picture guide and
a plain warning about the passphrase.

## 4. The stick

```
KOLA HUB (stick)
  1 START HERE.html          pictures, works offline, language buttons
  2 Install Kola Hub.exe     the offline installer, never the small one
  For Mac                    folder with the disk image
  Practice files             invented examples
  Help and guides            printable card and lesson sheet
  who-helps.txt              written by the person handing it out
  update                     signed list and installers for "update from a stick"
```

- Windows no longer starts anything by itself from a stick, so the root must be obvious. File endings are often
  hidden, so names must make sense without them. Keep seven items or fewer.
- **Stick maker:** one command or small tool that downloads a release, checks the signature and hashes, lays out the
  stick, writes the helper contact, and verifies the copy. For distributors, not end users.
- **Check this stick** button or script, to find damaged copies after hand to hand sharing.
- Size: about 300 MB for Windows plus Mac and guides, so a 1 GB stick. Option B needs about 2 GB or more
  (Unverified).
- Printed card, one side: three pictures (plug in, open the stick, double click number 2), the warning screens, and
  who to ask.

## 5. Option B, run from the stick: test before promising

Questions a one week test must answer:

1. Can the app keep its data and web view profile on the stick? `KH_DATA_DIR` exists for programs without a window;
   the window does not use it yet (Checked).
2. Use the computer's web view when present, and carry a fixed one only for those without? A fixed one adds about
   180 MB to a download (Tauri's figure) and more unpacked.
3. Microsoft asks for folder permissions on a fixed web view; FAT32 and exFAT cannot hold them. Does it still run
   (Unverified)?
4. What happens when the stick is pulled out while saving? Kill tests, and a "safe to remove" button.
5. Drive letters change between computers: recent projects must still resolve.
6. Start time on a slow USB 2 stick against the 2 second budget.
7. Updates must replace files on the stick, never run the installer.

## 6. Computers we cannot serve, and what the person sees

| Computer | State | What to tell them |
|---|---|---|
| Windows 7, 8 | Web view stopped at version 109. About 0.2 percent of Uganda desktop traffic (StatCounter, September 2026; online users only) | Not supported |
| 32-bit Windows 10 | Not built; share unknown | Decide after counting in the pilot |
| Windows limited to Store apps | Stick install will not run (Unverified) | Store listing, later |
| Intel Mac, Linux | Not built | Say so |
| Phone or tablet only | Out of scope (spec) | Needs a computer |

StatCounter shows Windows 11 at about 63 percent and Windows 10 at about 36 percent of Uganda desktop Windows
traffic, which is why section 3.2 comes first.

## 7. Proof

- Clean Windows 10 virtual machine, no web view, no network, standard account (spec pilot test c; the plan in
  `docs/benchmarks/WEBVIEW2.md` has not been run).
- Clean Windows 11 with Smart App Control on.
- One real low-end laptop, one real cheap USB 2 stick in both formats, one common free antivirus.
- Watched sessions: 5 people, stick and card only. Record time to first saved file, presses, where they stop, and
  every word they ask about ("x64", "setup", "folder").
- Every release: automated install, update and press count tests.

## 8. What to build, in order

Size: S up to a day, M a few days, L a week or more, for one worker with review. Estimates are guesses.

| Phase | Id | Work | Size | Needs |
|---|---|---|---|---|
| 0 Decide and measure | P1 | Test machines and sticks; run the clean machine plan; stick format test | M | Hardware |
| | P2 | Signing applications and quotes | S | Decision 1 |
| | P3 | Watch 3 people install today's build; fix this plan with what we see | S | People |
| 1 Smooth install | I1 | Icon and installer pictures | S | Brand art approval |
| | I2 | One screen installer and refusal messages | M | P1 |
| | I3 | Opening screen, one copy, first launch cause | M | |
| | I4 | Sign Windows files in the release job | M | P2 |
| | I5 | Stick maker, stick layout, START HERE, printed card | M | I2 |
| | I6 | Download page: pictures of prompts, computer helper, help wording | S | P1 |
| 2 First job and help | H1 | Example project, new project, use a received file, show where saved | L | |
| | H2 | Task based home | M | H1 |
| | H3 | "?" pages and "Something is wrong" | L | |
| | H4 | Copy problem details, who helps me | M | |
| | H5 | Larger text, high contrast, mouse and keyboard pass | M | |
| 3 Offline updates | U1 | Update from a stick | M | I5 |
| | U2 | Progress only updates | S | I3 |
| 4 Run from stick | B1 | One week test, section 5 | M | Decision 2 |
| | B2 | Build it, only if B1 passes | L | B1 |
| 5 Reach | L1 | Second language: app strings, guides, installer, native review | L | Translator |
| | L2 | Trainer lesson sheet and short captioned videos | M | H1 |
| | V1 | Pilot: 10 named users (spec phase 3) | L | Phases 1 to 3 |

Size limits: the offline installer is 288 MB against a 300 MB budget (measured by the installer check), so guides
and examples must be small, and videos go on the stick, not in the installer.

## 9. Decisions only a maintainer can make

1. Signing route and yearly spend. Is there a registered entity outside Uganda?
2. Install from the stick only, or also run from it?
3. May online updates become one press (progress only mode)?
4. Which languages first, and who translates and checks them?
5. How much does Mac matter, and Linux or 32-bit?
6. Who are the named helpers, and who writes the stick contact file?
7. Which real laptop is the reference machine (spec section 3)?

## 10. Sources

- Smart App Control: https://support.microsoft.com/en-us/windows/security/threat-malware-protection/smart-app-control-frequently-asked-questions
- Signing options and reputation: https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options
- Artifact Signing countries: https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart
- SignPath Foundation terms: https://signpath.org/terms.html
- Certum open source certificate: https://shop.certum.eu/open-source-code-signing-code.html
- Windows versions in Uganda: https://gs.statcounter.com/windows-version-market-share/desktop/uganda
- Installer template: https://github.com/tauri-apps/tauri/blob/tauri-cli-v2.12.6/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi
- Web view modes: `docs/benchmarks/WEBVIEW2.md`
