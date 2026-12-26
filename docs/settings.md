# Settings, keys and options

The short version is in the [README](../README.md). This page has all of it.

## Keys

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

## Keys in Options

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

## Query syntax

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

## Quick Switch

When an Open or Save dialog is in front, `Ctrl+G` jumps it to the folder of the
most recent Explorer window. Opening Findr over a dialog lists the folders open
in Explorer first, then history; Enter sends the chosen folder or file to the
dialog. A file name already typed in a Save dialog is put back after the jump.
`Ctrl+G` is registered only while a file dialog is in front, so it keeps its
meaning in every other program. No DLL is injected anywhere: Explorer's folders
come from `IShellWindows`, and the dialog is driven with window messages.

## Calculator

A query that starts with a digit, `-`, `(` or `=` is evaluated as arithmetic:
`2+3*4` shows `14` as the first row, and Enter copies it. The parser is a small
recursive-descent routine in `rust/crates/findr-core/src/calculator.rs`; no scripting
engine.

## Bookmarks and history

Bookmarked paths are matched ahead of file results and labelled `Bookmark`. Add
or remove one from the actions menu. Opened paths land in history (50 entries,
most recent first) and are offered when the query is empty. Both files live next
to the settings, in `%APPDATA%\Findr`.

## settings.json

`%APPDATA%\Findr\settings.json` is written with the defaults on first run:

```json
{
  "hotkey": { "modifiers": ["Ctrl", "Shift", "Alt"], "key": "/" },
  "theme": "system",
  "glass": true,
  "maxResults": 9
}
```

- `theme` is `system`, `dark` or `light`; `system` follows `AppsUseLightTheme`
  and re-reads it on `WM_SETTINGCHANGE`.
- `glass` lets what is behind the search window and the bars show through,
  blurred. Windows has that since 11 22H2; before it, with "Transparency
  effects" off or in a contrast theme they are solid.
- `maxResults` is the number of rows drawn, 1 to 9. It no longer doubles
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
- Everything here can also be changed in the Options window (tray icon → Options, or type `settings`). OK and Apply take effect at once: the shortcut is re-registered, and if another program owns it the window says so and keeps the old one.
- `hotkey.pressAgainHides`, `hotkey.disableInFullScreen`, `hideWhenLosingFocus`, `openFolderWith` (`path`, `arguments` with `%1`) and `customCommands` (`title`, `target`, `arguments`) follow Listary's options of the same purpose. "Start Findr when Windows starts" is the `Findr` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- `showTrayIcon` (default `true`): click the icon to search, right-click for Options and Exit.
- `integration.explorerTypeToSearch` (default `true`): type in Explorer or a file dialog to search.
- `integration.quickSwitchHotkey` (default `Ctrl+G`) and
  `integration.enableQuickSwitch` control Quick Switch.
- `searchFilters` is a list of `{ "keyword", "name", "extensions", "foldersOnly",
  "filesOnly" }`; `webSearches` is a list of `{ "keyword", "name", "url" }` where
  the URL contains `{query}`. A file written before v0.6.0 gets the defaults; an
  empty list turns the feature off.

## Command line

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
