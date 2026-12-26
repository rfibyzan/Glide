# Findr: Progress Handoff

Snapshot taken 2026-10-30, after v0.5.0.

| | |
|---|---|
| Repository | `D:\Kodingan\GitHub\Glide` (moved here from `D:\Glide`) |
| Remote | `https://github.com/rfibyzan/Findr.git`, branch `main` |
| HEAD | `b95a321` plus the v0.5.0 working tree |
| Tests | 122/122 passing (`dotnet test Glide.sln -c Release`) |
| Build | .NET 10, NativeAOT, single 64-bit process, no WPF/WebView2 |

Goal: a Listary-shaped launcher that stays under **50 MB** idle. Reference point
on this machine: Listary 6.3.5.94 idles at 426 MB working set, 389 MB of it in a
WPF UI process.

---

## Icons, off the window

On 2026-12-26 Findr stopped responding while a text was typed. Windows can take seconds to hand
out one icon: a virus scanner reads the file first, or code that other programs added to the
shell waits for something. The window asked for icons while it painted, so it stood still.

- `icons.rs` in `findr-launcher` now asks on two threads, one for icons that files share by their
  extension and one for those a file carries, so that a slow file holds up only its own kind. They
  end after 5 seconds without work.
- A painting waits 30 ms for new icons, and then leaves their places empty. `WM_ICONS` has the
  window painted again when one is there.
- The two threads answer messages while they wait: other programs have windows on them.
- A window on a desktop that is not shown hides itself, because it never gets the keyboard. Tests
  there need `hideWhenLosingFocus` turned off, or nothing is painted and no icon is asked for.

## Findr, and no longer Glide

Design: `docs/superpowers/specs/2026-12-26-findr-design.md`. From v0.9.0 on the program is called
Findr, `findr.exe`, with the service `FindrIndex` and folders of its own. The notes below this
section were written before that and say Glide, `glide-rs` and `glide-core` for the same things.

- The old name is left in two places that nobody sees: the marks `GLIDX002` and `glide-delta 2` in
  the index files, and test data. `tests/name.rs` looks through the built program for it.
- There is no code for moving from Glide, because no version of it was ever published with a
  download. The README says which files to copy.
- The logo, an F of three slanted rows, is drawn by `scripts\draw-icon.ps1`, in greys only. The rows
  sit on whole pixels in small sizes.

## Glass

Design: `docs/superpowers/specs/2026-12-25-glass-design.md`. Since 2026-12-25 what is behind the
search window and the bars shows through them, blurred. It is on from the start; the switch is in
Options, Appearance. Options itself stays solid.

- `glass.rs` in `glide-launcher` has all of it. Windows only blurs behind an active window with a
  frame, so the window has a hidden one and always says that it is active, also a bar that leaves
  the keyboard to a dialog. Without that it is plain grey.
- Icons go on after the rest was made clear, with their own alpha. Drawn like text, what is white in
  them was as clear as the white window.
- Tried on the screen in both themes over white, black, text and a photo: the window, a bar with
  results and one at rest; hiding and showing it again; turning it off and on in `settings.json`
  while Glide runs. Size, clicks and what a screen reader finds are the same as without glass, and
  with the switch off no pixel of the search window differs from the version before.
- Not tried: moving the window with the mouse, a bar under a real file dialog, a contrast theme, and
  Windows 10, where the code never turns it on.

## One version, in Rust

Design: `docs/superpowers/specs/2026-12-25-rust-only-design.md`. Since 2026-12-25 there is no C#
version any more: the Rust one is faster or as fast and needs less memory, and nothing was in C#
only. The last commit with both is `c865c3a`.

- What the C# version answered stays in `rust/parity` as test data, and the Rust tests replay it.
  A change of a rule changes its cases by hand.
- `scripts\verify-service.ps1` has the service read the real volumes and runs its live tests;
  `scripts\service-smoke.ps1` installs it, crashes it and removes it again, on CI only.
- The program did not change with this: same size, and the same 211 tests pass.

The notes below were written while there were two versions, and the numbered sections at the end
describe the C# version up to v0.5.0. File names in them that begin with `src/` or `tests/` are
those of that time.

## Moving to Rust

Design: `docs/superpowers/specs/2026-12-23-rust-port-design.md`. The plan then was to keep both
versions, sharing the index and the settings.

| Stage | State |
|---|---|
| 1. Search engine (`rust/`, program `glide-rs`) | Done: same results as C#, see `docs/performance.md` |
| 2. Index service (`rust/crates/glide-service`) | Done, and in daily use since 2026-12-23: `artifacts\service\glide-rs.exe`. The way back is `artifacts\publish\glide.exe --service-install`, elevated |
| 3. Launcher (`rust/crates/glide-launcher`) | Done, and in daily use since 2026-12-23: the same picture and behavior as C#, see below |
| 4. Options window, releases with both versions | Done on branch `rust/options`, see below. No release has been made with it yet |

- `tests/Glide.Parity` runs the C# engine and writes the cases the Rust tests
  replay. After changing a ranking or query rule in C#, run
  `dotnet run --project tests\Glide.Parity -c Release -- generate .` and port the
  change; CI fails until both agree.
- `scripts\compare-engines.ps1` compares both engines on the real index files.
- `scripts\verify-service.ps1` compares both index builders on the real volumes and
  runs the Rust service loop for a moment, beside the installed service. It asks for
  administrator rights once. `scripts\service-smoke.ps1` installs a build as the
  service, crashes it and removes it again; it is for CI and refuses to run where
  Glide is installed.
- Two things differ from the C# service on purpose. The folder scan for a volume whose
  journal reads as empty is not ported: such a volume has no files. And a stop during a
  rebuild ends the rebuild at once.
- The launcher was compared with C# on 2026-12-23, on copies of both versions with
  their own mutex, window class and settings folder. The pictures are the same pixel by
  pixel: 24 launcher and 10 bar scenes in each theme, 3 with the notice row, and 24 on
  the real indexes. Now and then Windows gives a process an icon that is off by one
  step of brightness; two runs of the C# version differ in the same way.
- The same script used both versions with real keys and a real mouse: shortcut, focus,
  moving, dragging a file out, the Explorer bar, the bar under file dialogs, Quick
  Switch, menus, tray icon, clipboard, Properties, Exit; a settings change in Rust only.
  `Open in Terminal` was only compared by reading the code. Nothing was tried on a
  second monitor or on a PC without the service. Other scalings: see the next section.
- The launcher differs from C# on purpose in three things. A sum shows only its own row.
  The tray icon has no drawn fallback. And `--no-index` and `--scan` are kept to: C# goes
  back to the installed index with its next search.
- The Options window was compared the same way: 78 pictures in each theme, of every page,
  the hover states, typing, lists, accents, and dragging, resizing and aligning on all
  three tabs of the Window page. All are the same but the About page, which shows the
  memory in use. After the same steps both wrote the same `settings.json`, byte for byte.
  A second script used both with real keys: recording a shortcut, one that is taken, the
  menus, OK, Cancel, the cross, starting with Windows, keeping a moved window's spot.
- Options differs from C# on purpose in two things. When `settings.json` cannot be
  written, it says so; C# says "saved". And a file edited by hand while Glide runs is read
  again before the window opens; C# undoes the edit with its next Apply.
- In both versions the "Middle" button on the Window page never lights up for the Explorer
  bar and the dialog bar: the spot is half a pixel off the middle of the picture.
- Until 2026-12-23 the first list could show without some icons when the window opened in
  the first moments after Glide started: the shell answers a second thread without an icon
  while it gets ready for the first. Both versions now wait for the first icon of the
  warm-up. Seen only in Rust; the C# version did the same, so it has the same fix.
- C# selects a word on a double click only in its code: the window class lacks
  `CS_DBLCLKS`, so Windows never reports one. The Rust version leaves it out.

### The interface, stage 1

Design: `docs/superpowers/specs/2026-12-24-ui-stage-1-design.md`. Done in both versions on
branch `ui/stage-1`, 2026-12-24. No release has been made with it yet.

- Options works without a mouse, its lists follow the wheel and show where they are, and its
  fields and lists have a line one can see. Text has a contrast of 4.5:1 or more, lines and
  signs 3:1 or more, in both themes with every accent.
- Both windows fit the screen they open on and follow a change of its scaling. The Rust tests
  look at every text that is drawn, at scalings from 100% to 300%: none is cut off without a
  "..." that says so, and in Options only what the user wrote into a list is ever shortened.
- Three things move: the marker of the pages and tabs in Options, "Copied" at the end of a
  row, and a shortcut field that refuses a shortcut. Nothing moves when "Animation effects" is
  off in Windows. Opening, typing and moving between rows are as instant as before.
- Both versions were compared in both themes: 85 pictures of Options, 180 after keys, 68 of the
  movements step by step, 73 at other scalings, 24 of the search window, 10 of the bars. All are
  the same but the About page, which names the version and its memory, and one window that
  stands half outside the screen. The same keys saved the same `settings.json`.
- That was done with messages to renamed copies, on one screen at 100%. **Not tried by hand:**
  a real second monitor, a screen that really has another scaling, a high contrast theme.
- Known: the wheel moves the search window's list three rows for each message, also for the
  small ones a touchpad sends. The icons of file types are loaded for the scaling at the
  start and look soft on a screen with another one.

### The interface, stage 2: screen readers

Design: `docs/superpowers/specs/2026-12-24-ui-stage-2-design.md`. Done in both versions on
branch `ui/stage-2`, 2026-12-25. No release has been made with it yet.

- Both windows and the bars describe themselves through UI Automation: names, roles, states,
  places, the text with its caret, and what changes. A client can also press, switch, choose,
  write and scroll.
- Until a client asks, nothing of it runs and `uiautomationcore.dll` is not loaded.
- A test client went through renamed copies of both versions: all ten pages of Options, the
  three tabs, the search window with results, a sum, a filter, a web search, and the bar at a file
  dialog. Both gave the same parts and the same events. Of 70 pictures before and after, only
  the memory on the About page differs, and one icon that had not arrived yet.
- **Not tried:** a person who uses a screen reader, and Narrator or NVDA themselves. How it
  sounds, and whether it says too much or too little, is unknown.
- The bar did not get the keyboard on the desktop of the test, so what it says while someone
  types in it rests on the unit tests and on the launcher, which shares the code.
- Found on the way, in both versions: the keys of Options were told up to half a second late,
  because the message loop takes them before the window sees them; and a question that came
  before the first page was ready ended the program.

### The interface in black, white and grey

Design: `docs/superpowers/specs/2026-12-25-monochrome-theme-design.md`. Done in both versions on
branch `ui/monochrome`, 2026-12-25. No release has been made with it yet.

- Both themes have greys only, from one palette that the parity file compares. Icons of files,
  folders and programs keep the colors Windows gives them.
- The accent color of 2026-11-29 is gone from Options and from `settings.json`. A file that still
  has one loads as before, and the next save leaves it out. The older notes below and above that
  speak of an accent or of teal describe what there was then.
- What a color said before is said by weight or shape now: matching letters are semibold, an error
  has a sign beside it, a chosen row has a mark at its left.
- Corners are smooth. The search window shows file icons at 32 pixels.
- Signs such as the gear are smoothed in grey, as ClearType gave small ones an orange and a blue
  edge. Dark ones are drawn twice, or GDI makes them pale. Letters keep ClearType, so their edges
  have a color when enlarged.
- Moving through the list paints only the two rows that change. A test paints the whole window
  after every step and compares; for C# the same was done with a renamed copy.
- Both versions were compared pixel by pixel in both themes: 20 pictures of the search window and
  Options, 16 of the bar at a file dialog, 73 at scalings from 100% to 300%, and thousands of
  states such as hover, pressed and focus. They differ in the About page, which names the version,
  in a window that stands half outside the screen, and once in an icon from Windows, by one step
  of 255. A few pictures were taken while a text box of Windows was painting itself.
- **Not tried by hand:** the Explorer bar in the new look, which shares the code of the dialog bar,
  and a high contrast theme.

### Movement in Options: check marks and the focus line

Design: `docs/superpowers/specs/2026-12-25-options-motion-design.md`. Done in both versions on
branch `ui/options-motion`, 2026-12-25. No release has been made with it yet.

- A box that is checked fills in 150 ms while its mark is drawn from the left; cleared, it goes
  back in 150 ms, also from halfway. The three themes do not do this, as they change every color.
- The line around what has the keyboard slides to the next control in 150 ms, and turns from where
  it is when the next key comes sooner. It is simply there on the first key, after a click and on
  a page that was opened just now. The frame of a text box appears when the line arrives.
- The search window and the bars are as instant as before, and nothing moves when "Animation
  effects" is off in Windows.
- A test paints the whole window after every picture of a movement and compares. It found that the
  label of a text box was left out when only its surroundings were painted, which is mended.
- Both versions were compared in both themes at 100% and 150%: 1,335 moments of the movements, with
  fast keys, clicks and other pages in between, and 2,002 states at rest, which also look as they did
  before. They differ in the About page only. Some pictures were taken while a text box of Windows
  was painting itself; a second one of the same moment was the same in both.

---

## 1. What is done

| Version | Scope | Evidence |
|---|---|---|
| v0.1.0 | Query parser, fuzzy matcher, ranking | 30 tests |
| v0.1.1 | Native-AOT shell, memory gate | 8.3 MB p95 idle |
| v0.2.0 | Snapshot store, parallel scan, latency gate | 5.2 ms p95 on 100k, 32.9 MB |
| v0.3.0 | Popup window, global hotkey, folder scan | 38.5 MB with 100k shown, UI smoke 6/6 |
| v0.4.0 | Whole-drive NTFS USN index + LocalSystem service | 19.2 ms p50 at 1M, 18.4 MB with index loaded |
| v0.5.0 | Settings, dark mode, configurable hotkey, result actions, calculator, bookmarks, history | 19.5 MB with 100k index, UI smoke 6/6 in both themes |

### 1.1 Search core (v0.1.0)

- Query is split into terms; every term must match the file name or the full path.
- Scoring is a pure function shared by both backends, documented in
  `docs/ranking.md`: name match beats path-only, consecutive beats scattered,
  word starts beat mid-word, shorter names win ties.
- `EntryScorer` holds tier bonuses and the compare order; char and byte overloads
  are asserted to produce identical output.

### 1.2 Launcher window (v0.3.0)

- One topmost popup, custom-drawn with Win32 + GDI, one UI thread, no child
  controls, no XAML.
- Global hotkey via `RegisterHotKey`, no keyboard hook.
- Type to filter, arrows move selection, Enter opens, Escape hides, focus loss
  hides.
- Two real-desktop bugs found and fixed via `scripts/ui-smoke.ps1`:
  `SWP_SHOWWINDOW` activating before state was set (broke auto-hide), and
  unconditional `AttachThreadInput` suppressing `WM_ACTIVATE` (broke deactivate).
  Hiding is additionally guarded by a 400 ms foreground-recheck timer.

### 1.3 Folder scan (v0.3.0, stopgap)

Enumeration works, but every entry is a managed string at ~390 bytes on real
profile paths, so the default cap is 75,000 entries (43.8 MB). 200k reaches
88 MB. This is the reason v0.4.0 exists.

### 1.4 On-disk index (v0.4.0)

Format v2, magic `GLIDX002`:

```
header  40 bytes
record  [flags:1][UTF-8 path][NUL]
flags   0x01 = directory, 0x02 = ASCII-only path
```

- 50 bytes per entry for 50-byte paths; a 1M-entry index is 49,967,481 bytes and
  builds in 83 ms.
- `IndexSearchSource` streams the file with `RandomAccess`, one handle per worker,
  up to 8 workers, 128 KB buffer each, per-worker top list merged with the shared
  comparator. `SearchMany` merges several volumes.
- Memory does not scale with index size: the launcher holds only the winning rows.
  600 queries over a 1M index: 36.8 MB average, 39.2 MB peak.
- The ASCII bit removes a per-query `Ascii.IsValid` pass over every path.

Three changes took the 1M query from 38 ms to 22 ms: byte-level scoring for ASCII
paths, the stored ASCII bit, and vectorized `IndexOfAny` against the folded byte
plus its uppercase twin instead of a scalar fold loop.

### 1.5 USN indexer and service (v0.4.0)

Runtime layout (`src/Glide.Core/Index/Usn`):

| File | Role |
|---|---|
| `UsnVolume.cs` | opens `\\.\X:`, `FSCTL_ENUM_USN_DATA` / `QUERY_USN_JOURNAL` / `READ_USN_JOURNAL` |
| `UsnRecordParser.cs` | parses `USN_RECORD_V2`, skips v3/v4 |
| `UsnPathResolver.cs` | FRN → path by walking parent records, memoized directories, cycle/orphan handling, metadata skip, `RootFileId = 5` |
| `IndexBuilder.cs` | enumerate → resolve → write, returns `IndexBuildResult` |

`src/Glide.Service` (`glide-service.exe`, NativeAOT, LocalSystem):

- `ServiceHost.cs`: SCM dispatcher through P/Invoke with `[Stdcall]` function
  pointers, so the service runs without the hosting package.
- `IndexWorker.cs`: polls every 3 s, waits for 5 s of journal quiet, rebuilds the
  volume's index, retries after 30 s on failure. Full rebuild, not incremental
  replay, in this version.
- `ServiceInstaller.cs`: `sc.exe` create/delete; `--build` for a one-shot index;
  `--console` for foreground debugging.
- Output: `%ProgramData%\Glide\index-<letter>.gidx`, which already inherits
  `BUILTIN\Users` read/execute, so the launcher reads it without elevation.

The launcher auto-discovers `index-*.gidx` in `%ProgramData%\Glide`
(`Search/IndexLocator.cs`) and falls back to a folder scan when none exists.
`--index <path>` and `--no-index` override.

### 1.6 Settings, theme, hotkey (v0.5.0)

`%APPDATA%\Glide\settings.json`, written with defaults on first run by
`SettingsManager.LoadOrCreate()`:

```json
{
  "hotkey": { "modifiers": ["Ctrl", "Shift", "Alt"], "key": "/" },
  "theme": "system",
  "maxResults": 8
}
```

- `SettingsManager.Load` clamps unknown themes to `system`, restores missing
  hotkey fields, and turns `maxResults <= 0` back into 8. A malformed file logs
  to stderr and falls back to defaults; it never blocks startup. Saves go to a
  temp file and are moved over the target.
- `HotkeyParser` (in `Glide.Core.Settings`, so tests no longer reference the App)
  converts the spec to `RegisterHotKey` modifiers and a virtual key. It rejects
  unknown modifiers and unknown keys, and rejects an unmodified letter so a
  stray `"g"` cannot swallow typing desktop-wide. Bare function keys are allowed.
- The key is stored as the character the user types, so `/` maps to `VK_OEM_2`
  and a user on another layout can pick that layout's key instead.
- Failure path: if the combo is taken, Glide registers `Ctrl+Alt+Space` instead,
  logs one line to stderr, and paints a teal notice row above the results. The
  first attempt used a modal `MessageBox`, which blocked the message loop and
  made the launcher look frozen during the smoke run.
- `--hotkey <spec>` and `--theme <system|dark|light>` override the file for one
  run. `--max-entries` is back as the scan cap; `maxResults` is only the number
  of rows drawn, clamped 1..8.

Theme: light and dark are two color sets consumed by the same paint code.
`theme: "system"` reads `AppsUseLightTheme` under
`HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize` and re-reads
it on `WM_SETTINGCHANGE`, so a live switch repaints. Placeholder contrast was
corrected in both themes after inspecting the screenshots
(light `0x8A8A8A` → `0x767676`, dark `0x757575` → `0x8A8A8A`).

### 1.7 Actions, calculator, bookmarks, history (v0.5.0)

- `Enter` opens, `Ctrl+Enter` opens the containing folder, `Shift+Enter` and
  `Ctrl+C` copy the full path, `F2` / the context-menu key / right click opens the
  actions menu (open, open folder, copy path, add/remove bookmark, properties).
- Calculator: `src/Glide.Core/Calculator.cs`, recursive descent over `+ - * /`,
  parentheses, unary minus, decimals. Triggered when the query starts with a
  digit, `-`, `(` or `=`; the result is the first row and Enter copies it.
  Division by zero reports `Cannot divide by zero` rather than failing.
- `BookmarkStore` and `HistoryStore` replaced `BookmarkManager` / `HistoryManager`.
  Both cache their JSON array in memory (the query path reads them on every
  keystroke), dedupe case-insensitively, and cap at 50 entries. `BookmarkStore`
  writes; `HistoryStore` records every opened path.
- Bookmarks merge ahead of file results and are labelled from
  `SearchResultKind.Bookmark`, not from score. The old code inferred the label
  from `Score >= 2000`, which mislabelled high-scoring index rows. History items
  are `SearchResultKind.History`.
- Bookmark add/remove lives in the actions menu. There is no `Ctrl+B` binding.

---

## 2. Measured numbers

Published native-AOT binary, this machine.

### Latency

| Case | p50 | p95 | p99 | Budget |
|---|---:|---:|---:|---|
| 1M entries, `report` | 19.2 ms | 22.6 ms | 25.0 ms | p95 < 30 ms |
| 1M entries, `project1` | 21.5 ms | 24.1 ms | 26.2 ms | |
| 1M entries, `users documents` | 22.7 ms | 25.8 ms | 27.4 ms | |
| 1M entries, `zzzzzz` (no match) | 9.8 ms | 10.8 ms | 11.3 ms | |
| 100k entries, `report` | 3.4 ms | 4.2 ms | — | p95 < 10 ms |

Median p95 of five runs of 60 queries after 15 warmups.

### Memory

| Case | Working set |
|---|---:|
| Idle, hidden, no index | 8.3 MB p95 |
| 100k index loaded, hidden | 18.4 MB (v0.4.0) |
| 100k index shown, dark theme | 19.5 MB (v0.5.0) |
| 100k index shown, light theme | 19.5 MB (v0.5.0) |
| Querying a 1M index, 600 queries | 36.8 MB avg / 39.2 MB peak |
| v0.3 folder scan, 100k entries | 53.2 MB (over budget, hence the cap) |

### Speed

- 50 MB index read: 16 ms with one handle, 9 ms with one handle per worker.
- Index build: 1M entries in 83 ms.

Everything is reproducible with `scripts/bench-query.ps1`,
`scripts/measure-memory.ps1`, and `glide --index-bench`.

---

## 3. Verified on a real desktop

`scripts/ui-smoke.ps1` drives the published binary end to end: it presses the
shortcut given in `-Hotkey`, checks the window takes foreground, posts
keystrokes, screenshots the result, revokes focus and checks the window hides,
reopens, and closes with Escape.

| Run | Result |
|---|---|
| `--index artifacts\bench-100k.gidx --hotkey Ctrl+Shift+Alt+F9 --theme dark` | 6/6, 19.5 MB, `artifacts/ui-dark.png` |
| same with `--theme light` | 6/6, 19.5 MB, `artifacts/ui-light.png` |
| no `--hotkey`, default taken by Listary | notice row, `artifacts/ui-notice.png` |

Both theme screenshots show real painted result rows and highlighted matches,
not a blank window.

---

## 4. Not verified yet

1. **The default shortcut on a machine where it is free.** `Ctrl+Shift+Alt+/`
   returns Win32 1409 on this machine while Listary (`Listary.exe`,
   `Listary.Service.exe`, `ListaryHookHost32/64.exe`) is running. Close or rebind
   Listary, then run `glide` with no `--hotkey` and confirm the hotkey works.
2. **Real-drive index size and latency.** Benchmarks use synthetic 50-byte paths,
   but real paths average ~70 bytes, so a 1M-entry index is realistically
   70–90 MB, and 1M-path latency may rise to 30–40 ms. Re-measure with
   `glide --index-bench "%ProgramData%\Glide\index-C.gidx"` on real data.
3. **No autostart story yet.** The service is installable but nothing creates a
   Start-menu shortcut, starts the launcher at logon, or restarts the service
   automatically.
4. **The actions menu and calculator were not driven by the smoke script.**
   They are covered by unit tests (`CalculatorTests`, `BookmarkStoreTests`) and
   by reading the code, but no synthetic right-click or `2+3` query was posted to
   the real window.

---

## 5. Known limits

- Full index rebuild on any journal change. A million-entry volume gets re-read
  every time the journal moves; incremental USN replay is future work.
- Hard links map to one path only. Mount points and junctions are not followed;
  the index covers what the volume's own journal reports.
- The index is per volume and per machine state; it can lag the journal by up to
  ~8 s (3 s poll + 5 s quiet window).
- Folder-scan fallback is capped at 75,000 entries to stay inside the budget.
- At most 8 result rows are drawn; `maxResults` is clamped, and the window height
  is fixed.
- No settings UI: the JSON file is the interface, and changes need a restart.
- No theme preview outside the two built-in palettes.
- No quick switch in file dialogs yet (v0.6.0).

---

## 6. v0.5.0 fix list, as executed

These were found by reading the half-finished v0.5.0 tree and by running the
binary:

1. `--max-entries` had disappeared; `settings.MaxResults` was being used as the
   scan cap. Split into `maxEntries` (scan, default 75,000) and `maxResults`
   (rows, default 8).
2. `SettingsManager` could not be tested and did not create the file. Added
   optional paths, `LoadOrCreate`, `Normalize`, and an atomic save.
3. `HotkeyParser` lived in `Glide.App`, so the test project had to reference the
   whole app. Moved to `Glide.Core.Settings` and hardened.
4. Bookmark and history stores re-read and re-parsed their JSON on every
   keystroke. Rewritten as cached `BookmarkStore` / `HistoryStore`.
5. Broken hotkey was silent, then modal. Now: fallback, stderr, notice row.
6. Bookmark and history rows were labelled by score, which mislabelled index
   rows. Replaced with `SearchResultKind`.
7. Bookmarks could appear twice (bookmark + index hit). Merge now skips paths
   already in the result list.
8. `DeviceIoControl` and `CreateFile` `LibraryImport` declarations lacked
   `EntryPoint`, so they bound to the wrong export. Fixed.
9. `ui-smoke.ps1` hardcoded `Ctrl+Alt+Space`, pressed before `RegisterHotKey` ran,
   and hid the app's stderr. It now takes `-Hotkey <spec>`, waits 800 ms, settles
   1.2 s between runs, and prints stderr on failure.
10. Placeholder contrast in both themes.

---

## 7. Working notes

```
dotnet build Glide.sln -c Release
dotnet test Glide.sln -c Release
dotnet publish src\Glide.App\Glide.App.csproj -c Release -r win-x64 -o artifacts\publish
powershell -File scripts\ui-smoke.ps1 -AppArgs "--index artifacts\bench-100k.gidx --hotkey Ctrl+Shift+Alt+F9 --theme dark" -Hotkey "Ctrl+Shift+Alt+F9"
```

- Kill `glide.exe` (`taskkill /IM glide.exe /F`) before publishing; publish can
  race and emit only PDBs, so re-run it.
- `git push` writes progress to stderr, so PowerShell reports exit 1 on success.
  The `main -> main` line is the signal.
- `RegisterHotKey` + `/` = `VK_OEM_2` (0xBF). A free combo for tests is
  `Ctrl+Shift+Alt+F9` (`0x78`).
- Back-to-back smoke runs need at least 1.2 s between killing and restarting
  glide, otherwise `RegisterHotKey` sees the dying instance as the owner.
- A stale WerFault dialog titled `glide.exe` can steal focus during UI smoke runs;
  close it with `WM_CLOSE` first.
- Index format changes must bump `IndexFile.Version` and the `GLIDX` magic.
- `%APPDATA%\Glide\settings.json` is created on first run; delete it to reset.
