# Moving Glide to Rust: design

Approved 2026-12-23.

## Intent

The owner has decided that Glide moves from C# to Rust, all of it, with the same features, look and settings. The Glide in daily use must keep working throughout, so the move happens in stages and each stage can be rolled back.

## Goals

- At the end, two complete versions of Glide, one in C# and one in Rust: launcher, Options window and index service. Changed on 2026-12-23: the owner wants to keep both. Before that the C# code was to be removed.
- Either version works with the other's service, index and settings, so changing over is starting the other program. One launcher runs at a time.
- Same results, same files, same settings. A user who swaps the executable notices nothing but numbers.
- Idle memory no higher than today (8.3 MB p95) and no slower search. Each stage records its measurements.

## Non-goals and anti-goals

- No new features while a part is being moved. Fixes to the C# version are allowed and are ported.
- No UI framework, no Direct2D, no GDI+. The UI stays on GDI and DWM.
- No glue code between C# and Rust in one process.
- Anti-goal: a long stretch in which neither version is fit for daily use.

## What makes stages possible

The service and the launcher are separate processes that share only files in `C:\ProgramData\Glide`: `index-*.gidx` and `index-*.delta`. There is no pipe and no shared memory, and the service does not read the settings. A Rust service can feed a C# launcher, and the other way round.

## Approaches

- **Chosen: part by part, in this repository.** Each stage ends with something that is compared against the C# version it replaces.
- Rejected: rewrite everything, then switch. Nothing usable for a long time, and every bug surfaces at once.
- Rejected: a Rust DLL inside the C# launcher. Quick to show, but the glue is thrown away when the UI moves, and over half of the code is UI.

## Stages

| Stage | Moves | Done when |
|---|---|---|
| 1 | Search engine, as a terminal program | Same rows, scores and highlights as C# on the shared cases and on the real indexes; speed and memory recorded |
| 2 | Index service | Index files byte for byte identical to C#; delta files equal; swapped in first, C# kept as a backup |
| 3 | Launcher: search window, shortcut, tray, Explorer and dialog bars, Quick Switch | UI smoke test passes in both themes; idle at or below 8.3 MB p95 |
| 4 | Options window; CI and releases build both versions | Every setting reachable; feature list checked off |

Each stage gets its own plan. The owner's daily executable is replaced only after a stage passes, and a backup is always kept.

## Stage 1 in detail

A cargo workspace in `rust/` with two crates:

- `glide-core`, a library: query parsing, filters and scopes, the matcher, priority rules, the index and delta readers, the parallel scan, the recently-opened boost, and reading the parts of `settings.json` and `history.json` those need.
- `glide-rs`, a console program with the same diagnostics as `glide.exe`: `--search`, `--index-bench`, `--index-info`. The name differs from `glide.exe` so that scripts and task lists never confuse the two while both exist.

Not in stage 1: writing index or delta files (stage 2); folder browsing, commands, calculator, bookmarks, and writing settings or history (stage 3).

### How sameness is proved

1. **Shared cases, checked in CI.** A small C# program, `tests/Glide.Parity`, runs the C# engine over an invented index and writes the index, the queries and the expected rows to `rust/parity/`. The Rust tests replay them. CI regenerates the files and fails if they changed, so neither side can drift alone. The files hold no real paths.
2. **Real indexes, on the owner's machine only.** A script runs both programs over `C:\ProgramData\Glide` and compares the output. Nothing from it is committed.

### Known trap: letters outside ASCII

Matching depends on what .NET calls a letter, an upper-case letter and a lower-case form, and Rust's standard library answers some of these differently. `glide.exe` also runs with invariant globalization, which has its own case rules. The tables are therefore exported from .NET, run in that mode, into Rust source. File names are compared in UTF-16 units, as today, because the ranking breaks ties by length and by code unit order.

## Decisions made by the builder

- Target `x86_64-pc-windows-msvc` with a static C runtime, so the executable needs no redistributable.
- Win32 calls go through Microsoft's `windows` crate. Other dependencies are kept to `memchr` (vectorized byte search), `serde` and `serde_json`.
- `Cargo.lock` is committed.
- Rust gets its own CI job from stage 1.

## Two versions

With both kept, a change to what Glide does has to be made twice, and `tests/Glide.Parity` fails until both agree. That is the price of having two; it is why fixes go to both and new features need a decision on where they go.

## Not now: glass background

Asked by the owner on 2026-12-23, who then chose to go on with the look of today. Windows 11 build 22621 and later can draw an acrylic backdrop behind a window (`DWMWA_SYSTEMBACKDROP_TYPE`). It comes from DWM, not from the language. GDI text drawing leaves no alpha, so the window would need a 32-bit back buffer and alpha-aware text. This changes the look, so it is separate from "same look". If it comes up again: a small prototype first, with measured memory and keystroke latency, and a fallback for older Windows and for transparency turned off.
