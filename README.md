# Glide

A Windows launcher: instant file search, a whole-drive index, actions on results,
calculator and bookmarks, and quick switch inside file dialogs.

Glide is a clean reimplementation focused on one measurable goal: stay far below
the memory footprint of the launcher it replaces. On this machine Listary 6.3.5.94
idles at 426 MB working set, 389 MB of it in the WPF UI process. Glide targets
under 50 MB idle as a single native-AOT process.

## Two versions

Glide exists in C# (`glide.exe`, .NET 10, native AOT) and in Rust (`glide-rs.exe`).
They look and work the same, and share the settings, history, bookmarks and index
files, so you can switch by starting the other one. Only one runs at a time.

| | C# | Rust |
|---|---|---|
| Launcher, tray icon, Explorer and dialog bars, Quick Switch | yes | yes |
| Index service | yes | yes |
| Options window | yes | yes |
| Program file | 4.2 MB | 1.3 MB |
| Private memory, hidden after start | 6.2 MB | 4.1 MB |

The other measurements are in `docs/performance.md`. What the two do differently on
purpose is in `PROGRESS.md`.

"Start Glide when Windows starts" is one entry for both: it starts the version whose
Options window was last used with OK or Apply.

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
most recent Explorer window. Opening Glide over a dialog lists the folders open
in Explorer first, then history; Enter sends the chosen folder or file to the
dialog. A file name already typed in a Save dialog is put back after the jump.
`Ctrl+G` is registered only while a file dialog is in front, so it keeps its
meaning in every other program. No DLL is injected anywhere: Explorer's folders
come from `IShellWindows`, and the dialog is driven with window messages.

### Calculator

A query that starts with a digit, `-`, `(` or `=` is evaluated as arithmetic:
`2+3*4` shows `14` as the first row, and Enter copies it. The parser is a small
recursive-descent routine in `src/Glide.Core/Calculator.cs`; no scripting engine
and no `DataTable.Compute`.

### Bookmarks and history

Bookmarked paths are matched ahead of file results and labelled `Bookmark`. Add
or remove one from the actions menu. Opened paths land in history (50 entries,
most recent first) and are offered when the query is empty. Both files live next
to the settings, in `%APPDATA%\Glide`.

## Settings

`%APPDATA%\Glide\settings.json` is written with the defaults on first run:

```json
{
  "hotkey": { "modifiers": ["Ctrl", "Shift", "Alt"], "key": "/" },
  "theme": "system",
  "maxResults": 8
}
```

- `theme` is `system`, `dark` or `light`; `system` follows `AppsUseLightTheme`
  and re-reads it on `WM_SETTINGCHANGE`.
- `maxResults` is the number of rows drawn, clamped to 1–9. It no longer doubles
  as the scan cap; that is `--max-entries`.
- `layout` holds `launcher`, `explorerBar` and `dialogBar`, each
  `{ "custom", "x", "y", "width", "rows", "inside" }`. With `custom` false the
  window sits where Glide puts it. Otherwise `x` and `y` are shares of the room
  from 0 to 1 (0 = left or top, 0.5 = centred, 1 = right or bottom): the screen's
  work area for the launcher, the Explorer window or dialog for the bars, so the
  spot survives a change of resolution or window size. `width` is in pixels at
  100% scaling and `rows` caps the bar's list; 0 means automatic. `inside` puts
  the dialog bar over the dialog's file list instead of under the dialog. The
  Window page in Options sets all of this by dragging the window on a picture.
- Dragging the search line outside its text, or Alt+arrows (Alt+Shift+arrows for
  small steps), moves the open window; it opens in its usual spot again next
  time. Until Glide exits, the Window page can make the last spot the one the
  window opens at.
- `hotkey` is modifiers plus a key character, so `/` resolves to the right
  virtual-key code for the layout.
- If the shortcut is already claimed by another application, Glide keeps running
  on `Ctrl+Alt+Space` and paints a one-line notice in the window instead of
  failing silently.
- A missing or malformed file is logged to stderr and replaced by the defaults;
  it never blocks startup.
- Everything below can also be changed in the Options window (tray icon → Options, or type `settings`). OK and Apply take effect at once: the shortcut is re-registered, and if another program owns it the window says so and keeps the old one.
- `hotkey.pressAgainHides`, `hotkey.disableInFullScreen`, `hideWhenLosingFocus`, `openFolderWith` (`path`, `arguments` with `%1`) and `customCommands` (`title`, `target`, `arguments`) follow Listary's options of the same purpose. "Start Glide when Windows starts" is the `Glide` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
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
glide                            run the launcher (Ctrl+Shift+Alt+/ by default)
glide --show                     open the window, starting the app if needed
glide --hotkey <spec>            override the shortcut, e.g. Ctrl+Shift+Alt+/
glide --theme <system|dark|light> override the theme for this run
glide --index <path>             search index files from the service (file or folder)
glide --no-index                 ignore index files and scan the profile instead
glide --scan <folder>            index a folder instead of the user profile
glide --max-entries <n>          cap the scanned entries (default 75000)
glide --snapshot <file>          load a path-per-line snapshot instead of scanning
glide --snapshot <file> --bench  measure query latency on the snapshot
glide --index-bench <path>       measure query latency on an index file, or on a folder of them
```

Without arguments the launcher picks up `index-*.gidx` files from
`%ProgramData%\Glide`, so a machine with the service installed needs no flags.

## Service

Reading a volume's USN journal needs administrator rights. Installing the service
once means the index stays current without an elevation prompt at every start.
The service is part of `glide.exe`: the SCM starts `glide.exe --service`, a
second process that only indexes, while the launcher itself stays unelevated.

```
artifacts\publish\glide.exe --service-install     (elevated)
```

`--service-install` also moves an existing `GlideIndex` service (for example one
registered from the old `glide-service.exe`) to this executable.
`--service-build` writes the indexes once and exits, and `--service-console`
runs the same loop in the foreground for debugging. `--service-uninstall`
removes the service and leaves the index files in `%ProgramData%\Glide`. All
of them need an elevated prompt.

## Build

```
dotnet build Glide.sln
dotnet test Glide.sln
dotnet publish src\Glide.App\Glide.App.csproj -c Release -r win-x64 -o artifacts\publish
powershell -File scripts\ui-smoke.ps1 -AppArgs "--index artifacts\bench-100k.gidx --hotkey Ctrl+Shift+Alt+F9 --theme dark" -Hotkey "Ctrl+Shift+Alt+F9"
```

`ui-smoke.ps1` presses the shortcut in `-Hotkey`, so it must match whatever the
app was started with. Pick a combination that is free on the machine; the script
waits 800 ms after the window appears so the first press does not race
`RegisterHotKey`.

The Rust version is built with cargo, and does not need .NET:

```
cd rust
cargo test
cargo build --release
```

The program is `rust\target\x86_64-pc-windows-msvc\release\glide-rs.exe`. Without a
command it starts the launcher; `glide-rs --help` lists the rest.

Either program can be the index service, and `--service-install` of one takes over
from the other. Copy `glide-rs.exe` out of `rust\target` first: a running service
locks its file, and the next build could not replace it.

A release has both programs. Set the new number in `Directory.Build.props` and
`rust\Cargo.toml`, then push a tag such as `v0.8.0`: `.github/workflows/release.yml`
tests and builds both versions and puts them, with their checksums, in a draft release
on GitHub. Nothing is public until that draft is published by hand.

The C# version requires the .NET 10 SDK. NativeAOT publishing needs the MSVC build tools on the
machine that publishes. With Visual Studio 18, its `vcvarsall.bat` calls
`vswhere.exe` from `PATH`; if the link step fails with "vswhere.exe is not
recognized", add `%ProgramFiles(x86)%\Microsoft Visual Studio\Installer` to `PATH`.
The NativeAOT compiler comes with the SDK. `global.json` asks for 10.0.403 or
newer, the first SDK whose compiler has the fix for GHSA-p3jp-9v83-76w9.

## Design

- Single 64-bit process. No WPF, no WebView2, no gRPC, no telemetry.
- One popup window custom-drawn with Win32 and GDI, one UI thread, no child controls.
  Dark and light are two sets of greys over the same paint code; no control restyle. Only the
  icons of files, folders and programs, which come from Windows, have colors.
- One global hotkey, `Ctrl+Shift+Alt+/` by default, registered with
  `RegisterHotKey`. It is read from `settings.json` and can be overridden per run
  with `--hotkey`. Typing in Explorer and file dialogs is noticed by a low-level keyboard hook on its own
  thread inside Glide, so a slow query can never delay typing elsewhere. No hook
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
- Plugin compatibility with Listary plugins. Glide will define its own surface.
