# Findr

A Windows launcher: instant file search, a whole-drive index, actions on results,
calculator and bookmarks, and quick switch inside file dialogs.

Findr is a clean reimplementation focused on one measurable goal: stay far below
the memory footprint of the launcher it replaces. On this machine Listary 6.3.5.94
idles at 426 MB working set, 389 MB of it in the WPF UI process. Findr targets
under 50 MB idle as a single native process, and needs about 4.

Findr is written in Rust, and its program is `findr.exe` (1.4 MB). Up to v0.7.0 it was
written in C#. The Rust version took over because it searches faster and needs less memory; the
comparison is in `docs/performance.md`.

Up to v0.8.0 its name was Glide. Findr has folders and a service of its own and leaves those of
Glide alone. To go on with the settings, history and bookmarks from then, copy the files in
`%APPDATA%\Glide` to `%APPDATA%\Findr` before the first start. An index service of Glide goes away
with `sc.exe stop GlideIndex` and `sc.exe delete GlideIndex`, both elevated.

## Status

| Version | Scope | State |
|---|---|---|
| v0.1.0 | Search core: query parsing, fuzzy matching, ranking | done, 30 tests |
| v0.1.1 | Native-AOT shell and memory gate | done, 8.3 MB p95 idle |
| v0.2.0 | Snapshot store, latency and memory gates | done, 5.2 ms p95, 32.9 MB with 100k entries |
| v0.3.0 | Window, global hotkey, folder scan | done, 38.5 MB with 100k entries shown, UI smoke green |
| v0.4.0 | NTFS USN index for whole drives | done, 18.4 MB with a 100k index, 19 ms p50 at 1M |
| v0.5.0 | Dark mode, configurable hotkey, actions, calculator, bookmarks, history | done, 19.5 MB with a 100k index, UI smoke 6/6 in both themes |
| v0.6.0 | Listary parity: Options window, tray icon, Explorer and dialog bars, Quick Switch, filters, folder scope and browsing, web searches, commands; quiet service | done, 13.3 MB idle with a 100k index, 181 tests |
| v0.7.0 | Redesign (icon tiles, key footer, grouped Options); size and position of the launcher and both bars set on a picture in Options; drag or Alt+arrows to move the open window; shell icons warmed up at start | done, 9.7 MB p95 idle, 274 tests, GDI handles flat over a 150-cycle soak |
| v0.8.0 | Rust in place of C#; a theme in black, white and grey; glass for the search window and the bars; Options without a mouse; names and roles for screen readers | done, 4.2 MB of private memory at rest, 218 tests |
| v0.9.0 | The name Findr in place of Glide, and a new logo | done, as fast and as small as v0.8.0, 220 tests |

v0.6.0 was planned from a metadata-only analysis of the installed Listary 6
(settings classes, enums, PE imports); see `docs/listary-analysis.md`.

One window, one hotkey, real search. Typing filters the loaded entries, arrow
keys move the selection, Enter opens the result, Escape hides the window, and
losing focus hides it too. `--scan` walks a folder in the background so the
window is usable while indexing.

The v0.3 folder scan is a stopgap: every entry is a path string on the managed
heap, which costs about 390 bytes per entry on real profile paths. The default
cap is 75,000 entries (43.8 MB measured), and a 200,000 entry profile scan reaches
88 MB, over the budget.

v0.4.0 replaces that with an index file per volume. A small service reads each
volume's USN journal without a UAC prompt, writes a compact index, and rebuilds
it a few seconds after the journal moves. The launcher streams the file during a
query: it decodes only the 50 rows that survive, so memory no longer grows with
the number of indexed files. See `docs/index.md`.

### Keys

| Key | Action |
|---|---|
| `Ctrl+G` inside an Open/Save dialog | Quick Switch: jump the dialog to the folder open in Explorer |
| `Enter` | open the selected result; over a file dialog, send it to the dialog |
| `Tab` | on a folder row, type that folder into the query to browse inside it |
| `Ctrl+1` … `Ctrl+9` | open one of the first nine results; the numbers stay with those results when the list scrolls |
| a letter or digit in an Explorer file list | open a compact search bar inside that Explorer window, bottom right; Enter on a folder opens it in the same window |
| an Open/Save dialog opens | a search bar appears under it and stays while the dialog is open; click it for the folders open in Explorer and recent places, or type in the dialog's file list to search. Enter on a folder moves the dialog there, on a file picks it; Esc goes back to the dialog |
| `Ctrl+Enter` | open its containing folder |
| `Shift+Enter` or `Ctrl+C` | copy its full path; the end of the row says "Copied" for a moment |
| `F2`, the context-menu key, or right click | actions menu: open, open folder, copy path, open in terminal, bookmark, properties |
| `Up` / `Down` | move the selection |
| `Escape` | hide the window |
| `Ctrl+V` | paste a path into the query |

All of the Options window works without a mouse:

| Key in Options | Action |
|---|---|
| `Tab` / `Shift+Tab` | next or previous control; a line around it shows where you are |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | next or previous page |
| `Up` / `Down` on the pages | another page; `Enter`, `Space` or `Right` goes into it |
| `Space` | press a button, switch a check box, open a choice, record a shortcut |
| arrow keys | another theme, tab, choice or row; on the picture they move the window, with `Shift` they size it |
| `Enter` | OK, except on a button, a choice or a shortcut, which it presses, and in a box of several lines, where it starts a new line |
| `Escape` | stop recording a shortcut, otherwise Cancel |

Screen readers such as Narrator and NVDA find the search line, the results and
everything in Options with its name, role and state, and are told the first result
while you type. There is nothing to turn on.

### Query syntax

| Query | Result |
|---|---|
| `report 2024` | every term matches the name or the path (fuzzy) |
| `doc: budget`, `pic:`, `folder: src` | filters: `folder`, `file`, `doc`, `pic`, `audio`, `video`, `zip`, `app`, `code` |
| `invoice ext:pdf,docx` | only those extensions |
| `C:\Us` | browse: the children of `C:\` that match `Us`, read from disk (works on USB and network drives too) |
| `D:\Projects\ readme` | search the index under that folder only; other volumes' index files are skipped |
| `gg weather`, `yt`, `wiki`, `gh`, `ddg`, `bing`, `maps` | open a web search |
| `settings`, `exit`, `recycle` | built-in commands |

A query that matches nothing on disk offers the first web search instead.

### Quick Switch

When an Open or Save dialog is in front, `Ctrl+G` jumps it to the folder of the
most recent Explorer window. Opening Findr over a dialog lists the folders open
in Explorer first, then history; Enter sends the chosen folder or file to the
dialog. A file name already typed in a Save dialog is put back after the jump.
`Ctrl+G` is registered only while a file dialog is in front, so it keeps its
meaning in every other program. No DLL is injected anywhere: Explorer's folders
come from `IShellWindows`, and the dialog is driven with window messages.

### Calculator

A query that starts with a digit, `-`, `(` or `=` is evaluated as arithmetic:
`2+3*4` shows `14` as the first row, and Enter copies it. The parser is a small
recursive-descent routine in `rust/crates/findr-core/src/calculator.rs`; no scripting
engine.

### Bookmarks and history

Bookmarked paths are matched ahead of file results and labelled `Bookmark`. Add
or remove one from the actions menu. Opened paths land in history (50 entries,
most recent first) and are offered when the query is empty. Both files live next
to the settings, in `%APPDATA%\Findr`.

## Settings

`%APPDATA%\Findr\settings.json` is written with the defaults on first run:

```json
{
  "hotkey": { "modifiers": ["Ctrl", "Shift", "Alt"], "key": "/" },
  "theme": "system",
  "glass": true,
  "maxResults": 8
}
```

- `theme` is `system`, `dark` or `light`; `system` follows `AppsUseLightTheme`
  and re-reads it on `WM_SETTINGCHANGE`.
- `glass` lets what is behind the search window and the bars show through,
  blurred. Windows has that since 11 22H2; before it, with "Transparency
  effects" off or in a contrast theme they are solid.
- `maxResults` is the number of rows drawn, clamped to 1–9. It no longer doubles
  as the scan cap; that is `--max-entries`.
- `layout` holds `launcher`, `explorerBar` and `dialogBar`, each
  `{ "custom", "x", "y", "width", "rows", "inside" }`. With `custom` false the
  window sits where Findr puts it. Otherwise `x` and `y` are shares of the room
  from 0 to 1 (0 = left or top, 0.5 = centred, 1 = right or bottom): the screen's
  work area for the launcher, the Explorer window or dialog for the bars, so the
  spot survives a change of resolution or window size. `width` is in pixels at
  100% scaling and `rows` caps the bar's list; 0 means automatic. `inside` puts
  the dialog bar over the dialog's file list instead of under the dialog. The
  Window page in Options sets all of this by dragging the window on a picture.
- Dragging the search line outside its text, or Alt+arrows (Alt+Shift+arrows for
  small steps), moves the open window; it opens in its usual spot again next
  time. Until Findr exits, the Window page can make the last spot the one the
  window opens at.
- `hotkey` is modifiers plus a key character, so `/` resolves to the right
  virtual-key code for the layout.
- If the shortcut is already claimed by another application, Findr keeps running
  on `Ctrl+Alt+Space` and paints a one-line notice in the window instead of
  failing silently.
- A missing or malformed file is logged to stderr and replaced by the defaults;
  it never blocks startup.
- Everything below can also be changed in the Options window (tray icon → Options, or type `settings`). OK and Apply take effect at once: the shortcut is re-registered, and if another program owns it the window says so and keeps the old one.
- `hotkey.pressAgainHides`, `hotkey.disableInFullScreen`, `hideWhenLosingFocus`, `openFolderWith` (`path`, `arguments` with `%1`) and `customCommands` (`title`, `target`, `arguments`) follow Listary's options of the same purpose. "Start Findr when Windows starts" is the `Findr` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- `showTrayIcon` (default `true`): click the icon to search, right-click for Options and Exit.
- `integration.explorerTypeToSearch` (default `true`): type in Explorer or a file dialog to search.
- `integration.quickSwitchHotkey` (default `Ctrl+G`) and
  `integration.enableQuickSwitch` control Quick Switch.
- `searchFilters` is a list of `{ "keyword", "name", "extensions", "foldersOnly",
  "filesOnly" }`; `webSearches` is a list of `{ "keyword", "name", "url" }` where
  the URL contains `{query}`. A file written before v0.6.0 gets the defaults; an
  empty list turns the feature off.

Nothing in this repository runs as a Windows shell extension yet. The core is a
plain library and can be exercised from tests.

## Usage

```
findr                         run the launcher (Ctrl+Shift+Alt+/ by default)
findr --show                  open the window, starting the app if needed
findr --hotkey <spec>         override the shortcut, e.g. Ctrl+Shift+Alt+/
findr --theme <system|dark|light> override the theme for this run
findr --index <path>          search index files from the service (file or folder)
findr --no-index              ignore index files and scan the profile instead
findr --scan <folder>         index a folder instead of the user profile
findr --max-entries <n>       cap the scanned entries (default 75000)
findr --snapshot <file>       load a path-per-line snapshot instead of scanning
findr --index-bench <path>    measure query latency on an index file, or on a folder of them
```

Without arguments the launcher picks up `index-*.gidx` files from
`%ProgramData%\Findr`, so a machine with the service installed needs no flags.

## Service

Reading a volume's USN journal needs administrator rights. Installing the service
once means the index stays current without an elevation prompt at every start.
The service is part of `findr.exe`: the SCM starts `findr.exe --service`, a
second process that only indexes, while the launcher itself stays unelevated.

```
findr.exe --service-install     (elevated)
```

Copy `findr.exe` out of `rust\target` first: a running service locks its file, and the next
build could not replace it.

`--service-install` also moves an existing `FindrIndex` service, such as that of an older Findr,
to this executable.
`--service-build` writes the indexes once and exits, and `--service-console`
runs the same loop in the foreground for debugging. `--service-uninstall`
removes the service and leaves the index files in `%ProgramData%\Findr`. All
of them need an elevated prompt.

## Build

```
cd rust
cargo test
cargo build --release
```

The program is `rust\target\x86_64-pc-windows-msvc\release\findr.exe`. Without a
command it starts the launcher; `findr --help` lists the rest. Building needs Rust and the
MSVC build tools.

The tests of `findr-core` replay the answers in `rust/parity`; see the README there.

```
powershell -File scripts\ui-smoke.ps1 -AppArgs "--snapshot artifacts\bench-100k.txt --hotkey Ctrl+Shift+Alt+F9 --theme dark" -Hotkey "Ctrl+Shift+Alt+F9"
```

`scripts\generate-snapshot.ps1` makes the list of paths for it. `ui-smoke.ps1` ends every Findr
that runs. It presses the shortcut in `-Hotkey`, so it must
match whatever the app was started with. Pick a combination that is free on the machine; the
script waits 800 ms after the window appears so the first press does not race `RegisterHotKey`.

For a release, set the new number in `rust\Cargo.toml`, then push a tag such as `v0.9.0`:
`.github/workflows/release.yml` tests and builds Findr and puts it, with its checksum, in a
draft release on GitHub. Nothing is public until that draft is published by hand.

## Design

- Single 64-bit process. No WPF, no WebView2, no gRPC, no telemetry.
- One popup window custom-drawn with Win32 and GDI, one UI thread, no child controls.
  Dark and light are two sets of greys over the same paint code; no control restyle. Only the
  icons of files, folders and programs, which come from Windows, have colors, and what shows
  through the glass. The blur is Windows' own; Findr says how clear each pixel is.
- One global hotkey, `Ctrl+Shift+Alt+/` by default, registered with
  `RegisterHotKey`. It is read from `settings.json` and can be overridden per run
  with `--hotkey`. Typing in Explorer and file dialogs is noticed by a low-level keyboard hook on its own
  thread inside Findr, so a slow query can never delay typing elsewhere. No hook
  DLL is injected into other processes.
- The index is a file that is streamed per query, not a heap graph; a million
  entries occupy 50 MB on disk and none of the launcher's heap.
- Ranking is a pure function, documented in `docs/ranking.md`.
- The memory baseline and the gate are documented in `docs/memory.md`.
- Latency and memory measurements are recorded in `docs/performance.md`.

## Ranking in one paragraph

A query is split into terms. Every term must match either the file name or the
full path. A name match outranks a path-only match, consecutive characters beat
scattered ones, word starts beat mid-word, and shorter names win ties before
path order does. The exact point values are in `docs/ranking.md` and are covered
by tests.

## Non-goals

- Loading or redistributing code, icons, or localization files from Listary.
- Bypassing licensing or integrity checks of any installed application.
- Plugin compatibility with Listary plugins. Findr will define its own surface.
