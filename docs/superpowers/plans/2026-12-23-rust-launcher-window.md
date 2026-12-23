# Rust launcher, part 2: window, tray, hooks

**Goal:** `glide-rs.exe` started without arguments is the launcher: the same window, bars, shortcuts and tray icon as `glide.exe`, pixel for pixel.

**Architecture:** a library crate `rust/crates/glide-launcher`, started by `glide-rs` like `glide-service` is. One window thread owns a `Launcher`; all its methods take `&self` and its state is in cells, because Windows calls the window procedure again from inside menus, drags and moves. No borrow is held across a call into Windows. Searches run on threads of their own and hand their rows back through a channel and a posted message.

**Spec:** `docs/superpowers/specs/2026-12-23-rust-port-design.md`, stage 3.

## Constraints

- GDI and DWM only; no UI framework, no Direct2D, no GDI+.
- Idle at or below 8.3 MB p95.
- Same class name (`Glide.SearchWindow`), message numbers and mutex (`Local\Glide.Singleton`) as C#, so that starting either version finds the other one running.
- Same settings, history and bookmarks files.
- No attribution lines in commits.

## Differences from C# on purpose

- A sum shows only its own row, so nothing is searched behind it. C# searches anyway, and Ctrl+Enter, Tab and F2 then act on a row nobody can see.
- Until stage 4 there is no Options window: "Settings" opens `settings.json` in its editor, and Glide takes over the changes the next time it is shown.
- The tray icon has no drawn fallback: its pictures are inside the program and cannot be missing.
- `--no-index` and `--scan` are kept to. C# goes back to the installed index with its next search.

## Files

| File | Holds |
|---|---|
| `glide-core/src/store.rs` | Search over a scanned folder or a list of paths, for a PC without the service |
| `glide-launcher/src/lib.rs` | Options on the command line, one instance, start |
| `log.rs` | `%LOCALAPPDATA%\Glide\glide.log` |
| `gdi.rs`, `theme.rs`, `icons.rs` | Drawing, colors and brushes, shell icons |
| `rows.rs` | What the list shows for a query |
| `launcher.rs` | State, window procedure, showing and hiding, docking under a dialog |
| `search.rs`, `input.rs`, `layout.rs`, `paint.rs`, `actions.rs` | `Launcher`, by subject |
| `tray.rs`, `hooks.rs`, `dialog.rs`, `explorer.rs`, `shell.rs` | Windows around the launcher |
| `glide-rs/build.rs` | The program's icon |

## Tasks

- [x] 1. `store.rs`, with parity cases from `EntryStore`
- [x] 2. Drawing: `gdi.rs`, `theme.rs`, `icons.rs`
- [x] 3. Rows and searches: `rows.rs`, `search.rs`, with unit tests for the order of rows
- [x] 4. The window: `launcher.rs`, `input.rs`, `layout.rs`, `paint.rs`, `actions.rs`
- [x] 5. Tray, hooks, dialogs, Explorer, drag and drop
- [x] 6. `glide-rs` starts the launcher and carries the icon
- [x] 7. Proof, on scratch builds of both versions with their own mutex, window class and settings folder:
  - the same picture as C#, compared pixel by pixel, in both themes: empty, results, scrolled, sum, web search, filter pill, no match, selection, long query, commands, and the bars
  - the UI smoke test in both themes
  - Explorer typing, the dialog bar, Quick Switch and dragging out, against real windows
  - idle memory and time from key to picture, next to C#
- [x] 8. README, PROGRESS, docs/performance.md, CI
