<p align="center"><img src="docs/images/logo.png" width="88" height="88" alt=""></p>
<h1 align="center">Findr</h1>
<p align="center">Find any file on your PC while you type. One shortcut, one small program for Windows.</p>
<p align="center">
  <a href="https://github.com/rfibyzan/Findr/releases/latest"><b>Download</b></a> ·
  <a href="#getting-it">Install</a> ·
  <a href="#keys">Keys</a> ·
  <a href="#what-it-costs">What it costs</a> ·
  <a href="#known-limits">Known limits</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/themes.png">
    <img src="docs/images/demo.webp" width="100%" alt="Findr over a desktop: “report” finds files while it is typed, “pic: lisbon” finds only pictures, “248*12” gives 2976, and “gh rust” offers a search on GitHub">
  </picture>
</p>

Press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Alt</kbd>+<kbd>/</kbd>, type a few letters, press <kbd>Enter</kbd>. Findr
looks through the names of all files on your drives, 1.9 million of them in about 45 ms on the laptop it was written on.
It is one native program of 1.4 MB, written in Rust. It needs about 4 MB of memory while it waits, and it never goes
online.

> **State: 0.9, young.** It is in daily use, but on one PC with Windows 11, so expect rough edges on others.

## What it does

**Search** does not need the whole name. `anrep 26` finds *Annual report 2026.docx*. Files whose name fits come before
files where only the folder does, and a match at the start of a word counts more than one in the middle. `pic:`, `doc:`,
`folder:` and others narrow it down to one kind.

**What you find** can be opened, shown in its folder, opened in a terminal, bookmarked, or have its path copied.
<kbd>F2</kbd> or a right click shows all of it. Bookmarks come first in later searches, and an empty search line offers
what you opened last.

**In Explorer**, type a letter in a file list and a small search bar opens in the corner of that window. A folder you pick
there opens in the same window.

**In Open and Save dialogs**, a search bar waits below the dialog. Pick a file and the dialog has it, pick a folder and
the dialog goes there. <kbd>Ctrl</kbd>+<kbd>G</kbd> jumps to the folder that is open in Explorer, and a file name you had
already typed is put back.

**More than files.** `248*12` is worked out as you type, and <kbd>Enter</kbd> copies the result. `yt lo-fi`, `wiki tram`
and `gh rust` search the web in your browser. `recycle`, `downloads` and `control panel` open those places. You can add web
searches and commands of your own.

**Folders** open inside the search line: <kbd>Tab</kbd> on a folder, or a path such as `D:\Projects\`, lists what is in it.
That is read from the disk itself, so it also works on USB sticks and network drives.

![The same search in the dark and in the light theme, on glass that lets the colors behind it through](docs/images/themes.png)

**Black, white and grey** are the only colors of the two themes, so the icons of your files stand out. The search window is
made of glass: what is behind it shows through, blurred by Windows itself. If you like it solid, that is one switch.

**Options** hold everything, from the shortcut to the folders that should come first. Place and size of each window are set
on a small picture of the screen. All of it works without a mouse, and screen readers get names, roles and states.

![The Window page of Options, where the search window is placed by dragging it on a picture of the screen](docs/images/options.png)

## Getting it

Findr is for Windows 11 on x64.

1. Download `findr.exe` from the [latest release](https://github.com/rfibyzan/Findr/releases/latest) and put it in a
   folder where it can stay. It is one file; there is no installer.
2. Start it and press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Alt</kbd>+<kbd>/</kbd>. Another shortcut can be set in Options,
   which you find in the menu of the tray icon or by typing `settings`.
3. To search whole drives, run this once in that folder, in a terminal opened as administrator:

   ```
   .\findr.exe --service-install
   ```

   It installs a small service that keeps the list of files up to date. Without it, Findr searches your user folder only.

The file is not signed, so Windows may warn about it the first time. `SHA256SUMS.txt` beside it has the checksum to compare
with `Get-FileHash findr.exe`.

To remove Findr, turn off *Start Findr when Windows starts* in Options and exit it from the tray icon. Then run
`.\findr.exe --service-uninstall` as administrator, and delete the program and the folders `%APPDATA%\Findr`,
`%LOCALAPPDATA%\Findr` and `%ProgramData%\Findr`.

## What you can type

| | |
|---|---|
| `report 2026` | every word fits the name or the path |
| `doc: budget` | only one kind: `folder:`, `file:`, `doc:`, `pic:`, `audio:`, `video:`, `zip:`, `app:`, `code:` |
| `invoice ext:pdf,docx` | only these endings |
| `D:\Projects\ readme` | only below this folder |
| `C:\Us` | what is in `C:\` and fits `Us` |
| `(12+30)/4` | a sum |
| `gg weather` | a web search: `gg`, `ddg`, `bing`, `yt`, `wiki`, `gh`, `maps` |
| `settings`, `recycle`, `exit` | a command |

## Keys

| | |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Alt</kbd>+<kbd>/</kbd> | open Findr |
| <kbd>Enter</kbd> | open the chosen result, or hand it to the Open or Save dialog |
| <kbd>Ctrl</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | open that result |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd> | open the folder it is in |
| <kbd>Shift</kbd>+<kbd>Enter</kbd> | copy its path |
| <kbd>Tab</kbd> | look into the chosen folder |
| <kbd>F2</kbd> | everything you can do with it |
| <kbd>Alt</kbd>+arrows | move the window; with <kbd>Shift</kbd> in small steps |
| <kbd>Ctrl</kbd>+<kbd>G</kbd> in an Open or Save dialog | go to the folder open in Explorer |
| <kbd>Esc</kbd> | close |

The keys of the Options window are in [docs/settings.md](docs/settings.md#keys-in-options).

## What it costs

Release build, Ryzen 7 4800H, Windows 11, 1.9 million files on two drives, December 2026:

| | |
|---|---|
| Program file | 1.4 MB, nothing beside it |
| From the shortcut to the window | 2–3 ms |
| From the first letter to the list | about 50 ms |
| Private memory while it waits | 4 MB after the start, 11 to 13 MB after some use |
| Index service | under 4 MB, for a moment 33 MB when it reads a drive anew |
| Index on the disk | 212 MB |
| First index of both drives | 8 s |

How this was measured, and everything measured before, is in [docs/performance.md](docs/performance.md).

## Privacy

Findr has no code that talks to the network, so there is no telemetry and no account. A web search is an address
that it hands to your browser when you press <kbd>Enter</kbd>.

It knows the names and places of your files, never what is in them. That list is in `%ProgramData%\Findr`, and your settings,
history and bookmarks are in `%APPDATA%\Findr`. On a PC with several accounts, the list has the file names of all of them,
and each of them can read it.

## Known limits

- Whole drives means built-in drives with NTFS. Other drives can be searched by typing a folder on them.
- It searches names, not the text inside files.
- There is no check for updates. *Watch → Custom → Releases* on GitHub tells you about new versions.
- The interface is in English.
- Not tried at all: Windows 10, ARM64, touch screens, glass in a contrast theme, and a full session with Narrator or NVDA.
  Please [open an issue](https://github.com/rfibyzan/Findr/issues) if something looks or sounds wrong.

## The code

| | |
|---|---|
| [`findr-core`](rust/crates/findr-core) | everything decided without asking Windows: matching, order, index, settings |
| [`findr-launcher`](rust/crates/findr-launcher) | the window, the bars, Options and the tray icon, drawn with GDI |
| [`findr-service`](rust/crates/findr-service) | reads the file table and the change journal of NTFS |
| [`findr`](rust/crates/findr) | the program that holds the three |

To build it, get [Rust](https://rustup.rs) and the Visual Studio C++ build tools, then:

```
cd rust
cargo test
cargo build --release
```

[docs/building.md](docs/building.md) explains tests, releases and the design,
[docs/index.md](docs/index.md) the index, [docs/ranking.md](docs/ranking.md) the order of the results, and
[docs/settings.md](docs/settings.md) every setting and option of the command line.

Up to 0.8.0 the program was called Glide. What came with each version is in [docs/history.md](docs/history.md), and with it
how to bring your settings along.

Findr is an independent project, not affiliated with or endorsed by Microsoft. Windows is a trademark of Microsoft.
