# Building Findr

## Build and test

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

## Non-goals

- Loading or redistributing code, icons, or localization files from Listary.
- Bypassing licensing or integrity checks of any installed application.
- Plugin compatibility with Listary plugins. Findr will define its own surface.
