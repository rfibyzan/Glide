# History

## From Glide to Findr

Up to v0.8.0 the name was Glide. Findr has folders and a service of its own and leaves those of
Glide alone. To go on with the settings, history and bookmarks from then, copy the files in
`%APPDATA%\Glide` to `%APPDATA%\Findr` before the first start. An index service of Glide goes away
with `sc.exe stop GlideIndex` and `sc.exe delete GlideIndex`, both elevated.

## Why it exists

Findr is a clean reimplementation focused on one measurable goal: stay far below
the memory footprint of the launcher it replaces. On this machine Listary 6.3.5.94
idles at 426 MB working set, 389 MB of it in the WPF UI process. Findr targets
under 50 MB idle as a single native process, and needs about 4.

Up to v0.7.0 it was written in C#. The Rust version took over because it searches faster and needs
less memory; the comparison is in [performance.md](performance.md).

## Versions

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
| v0.9.1 | The window keeps responding while Windows takes its time over an icon | done, as fast and as small as v0.9.0, 223 tests |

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
