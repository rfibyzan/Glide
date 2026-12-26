# Performance

The C# version was removed on 2026-12-25, after the measurements below. Its last state is commit
`c865c3a`; scripts named here that are gone, such as `compare-engines.ps1`, are there too.

## The Rust search engine against the C# one

Both engines over the same copy of the real C: and D: indexes (1.9 million paths,
219 MB), run in turn on 2026-12-23, Ryzen 7 4800H. Median of the runs; memory is
the peak working set of the benchmark process.

Right after an index rebuild, with no changes waiting:

| Query | C# p50 | Rust p50 | C# peak | Rust peak |
|---|---:|---:|---:|---:|
| `report` | 52.2 ms | 42.9 ms | 28.0 MB | 9.4 MB |
| `glide` | 46.3 ms | 38.7 ms | 28.5 MB | 9.5 MB |
| `r` | 41.1 ms | 34.9 ms | 27.6 MB | 9.4 MB |
| `users documents` | 58.0 ms | 47.1 ms | 28.6 MB | 9.4 MB |
| `zzzzzz` | 33.7 ms | 30.5 ms | 28.5 MB | 9.1 MB |

With the changes that were waiting that morning, about 2,700 deleted files and
400 deleted folders:

| Query | C# p50 | Rust p50 | C# peak | Rust peak |
|---|---:|---:|---:|---:|
| `report` | 183.3 ms | 42.7 ms | 105.3 MB | 10.5 MB |
| `glide` | 168.6 ms | 38.9 ms | 108.3 MB | 10.5 MB |
| `r` | 255.0 ms | 34.8 ms | 112.1 MB | 10.6 MB |
| `users documents` | 137.9 ms | 47.1 ms | 80.6 MB | 10.5 MB |
| `zzzzzz` | 98.0 ms | 30.6 ms | 68.0 MB | 10.3 MB |

The second table is not about the language. To stay full after deleted rows are
dropped, the C# engine asks each worker for up to 1,000 spare rows; the Rust
engine looks a row up among the deleted ones when it is about to enter the list,
and needs no spares.

`scripts\compare-engines.ps1` checks that both return the same first 100 rows,
scores and highlights: 48 queries, 4,219 rows, no difference.

## The Rust index service against the C# one

`scripts\verify-service.ps1` on 2026-12-23, Ryzen 7 4800H. Both builders got the
same saved records of the real volumes, and wrote the same file byte for byte:

| Volume | Entries | C# | Rust | C# peak | Rust peak |
|---|---:|---:|---:|---:|---:|
| C: | 1,345,686 | 1,050 ms | 690 ms | 60 MB | 27 MB |
| D: | 529,020 | 464 ms | 185 ms | 43 MB | 11 MB |

This is only the part between reading and writing, and C# ran on the JIT here, not
as the native service. A rebuild does not get faster by much: most of its time is
Windows reading the MFT. The Rust service took 2,419 ms for D:, and the installed C#
service 2,396 ms a few minutes earlier.

Reading both volumes itself, the Rust program peaked at 32 MB. The installed C#
service had peaked at 40 MB since it was started, and used 6 MB between rebuilds. The
Rust service that replaced it peaked at 33 MB and uses 1.4 MB between rebuilds.

The Rust service loop on D: found a new file, a renamed file, a file in a new folder
and a deleted folder tree after about 2 seconds each. A stop in the middle of a
rebuild left the old index in place and no unfinished file. On a CI runner such a stop
took 0.3 s, and 6.4 s with the C# service, which finishes the rebuild first.

## The Rust launcher against the C# one

Both launchers with the real C: and D: indexes (1.9 million paths) and the same
settings, side by side on 2026-12-23, Ryzen 7 4800H. Memory is the 95th percentile of
15 samples in 3 seconds; times are the median of 12, up to the moment the window has
painted.

| | C# | Rust |
|---|---:|---:|
| Working set, hidden after start | 3.3 MB | 3.2 MB |
| Private memory, hidden after start | 6.1 MB | 4.0 MB |
| Private memory, hidden after 12 searches | 12.9 MB | 10.7 MB |
| Shortcut to window | 8.9 ms | 9.5 ms |
| One letter to its list, no changes waiting | 48 ms | 41 ms |
| One letter to its list, changes waiting | 174 ms | 42 ms |

The working set is this small because both give their memory back when they hide, so
private memory says more.

The Options window costs memory only while it is open. Same machine and indexes, all ten
pages visited, 95th percentile of 15 samples:

| | C# | Rust |
|---|---:|---:|
| Private memory, hidden, Options never opened | 6.2 MB | 4.1 MB |
| Private memory, Options open | 6.6 MB | 4.7 MB |
| Private memory, 4 seconds after closing it | 6.6 MB | 4.7 MB |
| Working set, 4 seconds after closing it | 1.2 MB | 3.2 MB |
| Private memory, opened and closed three times | 6.6 MB | 4.8 MB |

About half a megabyte stays after the first time and does not grow with the next ones, in
both versions. The number of GDI objects, 81, is the same after one and three openings.

The first list with a shortcut (`.lnk`) in it takes about 630 ms in both versions.
Nearly all of that is one call to Windows for the icon: it loads the icon extensions
installed on the PC, here one from Adobe among them. A shortcut in the history avoids
the wait, because the icons of recent files are loaded at the start.

Up to v0.9.0 the window stood still for that call, and some take far longer: with a program
file that opens only after 7 seconds in the list, it did not answer for 7,021 ms while a text
was typed. Since then other threads ask for icons, and the window waits 30 ms at most. The
same test now gives 35 ms, and the icon shows once it is there.

### Before and after the first stage of the UI improvements

Both versions, commit `7623504` against `825683b`, 2026-12-24, same machine, a copy of the
same indexes for all. Each number is the median of two runs, before, after, after, before. The
windows were on a desktop that is not shown, where a window is up sooner than on a visible
one, so these numbers compare with each other but not with those above.

| | C# before | C# after | Rust before | Rust after |
|---|---:|---:|---:|---:|
| Working set, hidden after start | 3.3 MB | 3.3 MB | 3.2 MB | 3.2 MB |
| Private memory, hidden after start | 6.1 MB | 6.1 MB | 4.1 MB | 4.0 MB |
| Private memory, Options open | 9.0 MB | 9.0 MB | 4.5 MB | 4.5 MB |
| Private memory, Options closed three times | 9.1 MB | 9.2 MB | 4.6 MB | 4.6 MB |
| Shortcut to window | 2.1 ms | 2.4 ms | 2.5 ms | 2.3 ms |
| One letter to its list, changes waiting | 180 ms | 178 ms | 44 ms | 44 ms |
| One step in the list, processor time | 2.16 ms | 2.21 ms | 2.13 ms | 2.17 ms |
| Program file | 4.14 MB | 4.21 MB | 1.28 MB | 1.32 MB |

The step in the list was measured apart, seven rounds of both in turn: the same program
measured twice differs by up to 0.15 ms.

What costs more is a change of page in Options, because its marker slides: about 30 ms of
processor time in both versions, spread over 250 ms, where it was 5 ms. At rest it is 0: no
timer runs while nothing moves.

### Before and after the second stage: screen readers

Both versions, commit `825683b` against `96dc620`, 2026-12-25, same machine, on the installed
index, on a desktop that is not shown. Each number is the mean of two runs, before, after,
after, before; the memory with Options open or closed is from one run each. "Listening" is one run
with a client that asked for every event and read each part that it was told of.

| | C# before | C# after | listening | Rust before | Rust after | listening |
|---|---:|---:|---:|---:|---:|---:|
| Working set, hidden after start | 3.3 MB | 3.4 MB | | 3.2 MB | 3.3 MB | |
| Private memory, hidden after start | 6.1 MB | 6.1 MB | | 4.0 MB | 4.0 MB | |
| Private memory, Options open | 9.0 MB | 9.0 MB | | 4.5 MB | 4.6 MB | |
| Private memory, Options closed three times | 9.1 MB | 9.1 MB | | 4.6 MB | 4.6 MB | |
| Shortcut to window | 2.2 ms | 2.1 ms | 2.9 ms | 2.4 ms | 2.1 ms | 2.7 ms |
| One letter to its list | 65.9 ms | 65.4 ms | 65.0 ms | 46.8 ms | 47.0 ms | 47.0 ms |
| One step in the list, processor time | 3.17 ms | 3.15 ms | 2.71 ms | 3.18 ms | 3.18 ms | 3.07 ms |
| Program file | 4.21 MB | 4.56 MB | | 1.32 MB | 1.41 MB | |

The program files are what it costs. The rest is within what the same program differs by
from run to run. A key in Options reaches a client after 3 to 5 ms.

### Before and after the theme in black, white and grey

Both versions, commit `3705cda` against `fd3ccd6`, 2026-12-25, same machine, renamed copies on the
installed index, on a desktop that is not shown. All four ran side by side, twice, the second time
in the other order. Each number is the mean of the two runs.

| | C# before | C# after | Rust before | Rust after |
|---|---:|---:|---:|---:|
| Working set, hidden after start | 3.5 MB | 3.2 MB | 3.1 MB | 3.2 MB |
| Private memory, hidden after start | 6.1 MB | 6.1 MB | 3.9 MB | 4.0 MB |
| Private memory, after 13 searches and 400 steps | 13.2 MB | 13.6 MB | 10.6 MB | 10.7 MB |
| Private memory, Options open | 6.8 MB | 6.9 MB | 4.4 MB | 4.6 MB |
| Private memory, Options closed three times | 6.5 MB | 6.6 MB | 4.4 MB | 4.6 MB |
| Shortcut to window | 2.0 ms | 1.9 ms | 2.0 ms | 2.1 ms |
| One letter to its list | 227 ms | 231 ms | 51.9 ms | 51.5 ms |
| One step in the list, processor time | 3.12 ms | 1.09 ms | 3.09 ms | 1.10 ms |
| Program file | 4.56 MB | 4.56 MB | 1.41 MB | 1.41 MB |

A step in the list costs a third of what it did, because only the two rows that change are painted.
The rest is about the same: up to 0.4 MB more, and times within what the same program differs by.

Two things to know about these numbers. The copy that was used first in a run had about 2.5 MB more
private memory after use and with Options open, whichever copy it was, so those rows leave it out
and rest on one run for C# after and Rust before. And the C# letter took 277 and 283 ms in one run
and 177 and 179 ms in the other: it depends on how many changes wait for the next index, see above.

Measured once more after the signs were smoothed in grey: a step took 1.14 ms in C# and 1.10 ms in
Rust, and the rest did not change either.

### Solid and glass

2026-12-25, index of two volumes, dark. Two runs in opposite order for
all but the last two rows, which are two each on the real screen; the processor time was measured
again after the last change.

| | before | solid | glass |
|---|---:|---:|---:|
| Private memory, hidden after start | 4.0 MB | 4.0 MB | 4.0–4.2 MB |
| Shortcut to window | 2.0–2.4 ms | 2.5–2.9 ms | 2.4–3.2 ms |
| First letter to the list | 49.9–50.9 ms | 50.6–51.4 ms | 52.3–52.7 ms |
| One step in the list, processor time | 1.01–1.02 ms | 1.03–1.06 ms | 1.20–1.22 ms |
| Graphics card, all of DWM, still picture behind | | 0.5 % | 0.8 % |
| The same, moving picture behind | | 1.8–1.9 % | 3.2–3.4 % |

The last two are for a window that is open; a hidden one costs nothing there. The program grew from
1,418,752 to 1,429,504 bytes.

### Before and after the movement in Options

Both versions, commit `75a5fe0` against `c8cd792`, 2026-12-25, same machine, renamed copies on a
desktop that is not shown. All four ran side by side, twice, the second time in the other order.
Each time is the mean of the two runs, each of 24 keys or clicks 400 ms apart.

| Processor time in Options | C# before | C# after | Rust before | Rust after |
|---|---:|---:|---:|---:|
| Tab to the next control | 6.1 ms | 16.5 ms | 6.3 ms | 17.2 ms |
| A box checked or cleared | 5.6 ms | 24.9 ms | 5.7 ms | 26.3 ms |
| Another page | 43.8 ms | 43.9 ms | 44.7 ms | 44.8 ms |

The movements spread this over 150 to 350 ms, and a change of page still costs more. At rest it is
0, as no timer runs then.

Elsewhere nothing changed: private memory hidden after start 6.1 MB in C# and 4.0 MB in Rust, with
Options open 4.6 MB in Rust and about 7.4 MB in C#, a window 2 to 3 ms after the shortcut, a step in
the list 1.0 ms. The program files grew by 3 KB in C# (4.56 MB) and 6 KB in Rust (1.42 MB).

## The C# engine

The numbers below come from the published native-AOT binary on this machine,
measured by `scripts/bench-query.ps1` and `scripts/measure-memory.ps1`.

## Latency, 100k entries

Snapshot: `artifacts/bench-100k.txt` (synthetic paths, generated by
`scripts/generate-snapshot.ps1`), query `report`, 30 iterations after 5 warmups.

| Version | p50 | p95 | p99 |
|---|---:|---:|---:|
| v0.2.0, first measurement | 31.4 ms | 31.9 ms | 32.8 ms |
| v0.2.0, after fixes | 3.1 ms | 5.2 ms | 6.4 ms |

Budget: p95 under 30 ms. The first measurement failed the gate, which is how the
regression was found.

### What changed

1. Match positions are computed only for rows that survive into the top list.
   Before, every matching entry allocated an `int[]`, so a query matching 100k
   entries allocated 100k arrays per keystroke.
2. The insertion path checks the worst row first and rejects immediately. Before,
   a candidate worse than the whole list still walked all 50 rows.
3. Scans above 16,384 entries are split across up to 8 workers. Each worker keeps
   its own top list, and the lists are merged with the same comparator, so the
   result order stays deterministic.

## Memory with a loaded snapshot

100k entries resident, idle, 25 samples:

| Metric | Value |
|---|---:|
| Average | 31.7 MB |
| p95 | 32.9 MB |
| Budget | 50 MB |

That is 1.9 MB of working set for runtime and strings per 10k entries, with the
whole `FileEntry[]` and its path strings held on the heap. The v0.4.0 index moves
that data into a file that is streamed during a query, so memory no longer
scales with the number of indexed entries.

## The window, v0.3.0

The same 100k snapshot, this time inside the launcher:

| Case | Working set |
|---|---:|
| Hidden after load | 33.8 MB |
| Visible, painting, results shown | 38.5 MB |
| Folder scan of a small tree (`D:\Glide`) | 14.3 MB |

`scripts/ui-smoke.ps1` drives the published binary: it presses the configured
shortcut, checks the window takes focus, posts keystrokes, screenshots the result,
revokes focus and checks the window hides, then reopens and closes it with Escape.

Two bugs that only a real desktop could show up:

1. `PlaceWindow` used `SWP_SHOWWINDOW`, so the window became active before
   `_visible` and `_shownAt` were set. Deactivation then looked like a spurious
   event and the launcher stopped hiding.
2. `AttachThreadInput` was used unconditionally to grab the foreground. The
   window looked focused to the window manager while the thread had no active
   window, so no `WM_ACTIVATE` arrived on deactivation. The plain
   `SetForegroundWindow` call works because `WM_HOTKEY` already grants foreground
   rights; attaching is now only the fallback.

Hiding is guarded by a 400 ms timer: after `Show()` the window verifies once that
it really owns the foreground and hides itself if it does not. That covers both a
refused foreground request and an immediate focus steal without leaving a topmost
window floating over other applications.

## Folder scan cap

Real profile paths average longer than the synthetic bench paths, and a string
per entry does not fit the budget at full scale:

| Entries | Working set |
|---:|---:|
| 60,000 | 37.4 MB |
| 75,000 | 43.8 MB |
| 100,000 | 53.2 MB |
| 200,000 | 88.2 MB |

The default cap is 75,000. Scanning 200,000 entries takes 7.6 s and 88 MB; the
cap is the honest v0.3 boundary until the compact store lands.

## The on-disk index, v0.4.0

`--index-build` turns a snapshot into a `.gidx` file. A record is a flags byte,
the UTF-8 path, and a NUL terminator, so an entry costs 50 bytes for the
synthetic 50-byte paths above. Building 1M entries takes 83 ms.

Queries stream the file with `RandomAccess`, one handle per worker: reads on a
single synchronous handle are serialized by the file object, and opening the
handle for overlapped I/O instead made `RandomAccess` fault under NativeAOT.
With one handle, 50 MB read in 16 ms; with one per worker, 9 ms. Each of up to 8
workers holds a 128 KB buffer and keeps its own top list, merged with the shared
comparator.

| Query, 1M entries | p50 | p95 | p99 |
|---|---:|---:|---:|
| `report` | 19.2 ms | 22.6 ms | 25.0 ms |
| `project1` | 21.5 ms | 24.1 ms | 26.2 ms |
| `users documents` | 22.7 ms | 25.8 ms | 27.4 ms |
| `zzzzzz` (no match) | 9.8 ms | 10.8 ms | 11.3 ms |
| `report`, 100k entries | 3.4 ms | 4.2 ms | — |

Budget: p95 under 30 ms at 1M entries, under 10 ms at 100k. Numbers are the
median p95 of five runs of 60 queries after 15 warmups.

Three things took the 1M case from 38 ms to 22 ms:

1. ASCII paths are scored as bytes, so a query never decodes a million strings;
   only the 50 winners become strings.
2. The index stores an ASCII bit per record. Before, every query ran an
   `Ascii.IsValid` pass over every path just to choose a decoder.
3. Scoring searches with vectorized `IndexOfAny` on the folded byte and its
   uppercase twin instead of folding each byte in a scalar loop. The no-match
   query fell from 22 ms to 10 ms, which is close to the 9 ms the file read alone
   costs.

The same rules rank both backends: `EntryScorer` holds the tier bonuses and the
compare order, and the index tests assert that byte scoring, character scoring,
and the in-memory engine produce identical results.

## Memory while querying the index

Streaming a 1M-entry index 600 times in one process: 36.8 MB average, 39.2 MB
peak. The read buffers are pooled and reused; the top list holds at most 50
paths.

## The window, v0.5.0

`scripts/ui-smoke.ps1` now presses the shortcut from `-Hotkey` instead of a
hardcoded `Ctrl+Alt+Space`, waits 800 ms after the window appears so the first
press cannot race `RegisterHotKey`, and captures stderr when a check fails. Runs:

| Case | Result |
|---|---|
| 100k index, `--theme dark`, `Ctrl+Shift+Alt+F9` | 6/6, 19.5 MB, `artifacts/ui-dark.png` |
| 100k index, `--theme light`, `Ctrl+Shift+Alt+F9` | 6/6, 19.5 MB, `artifacts/ui-light.png` |

A third run starts with the default shortcut and no `--hotkey`. On this machine
`Ctrl+Shift+Alt+/` is already owned by Listary (probe: `RegisterHotKey` returns
Win32 1409), so Glide falls back to `Ctrl+Alt+Space` and paints a teal notice row
above the results instead of opening a modal dialog that blocks its message
loop. `artifacts/ui-notice.png` is that state.

Three real-desktop bugs came out of this round:

1. The window exists before `RegisterHotKey` runs, so the smoke script's first
   synthetic press could land before the registration and do nothing. The script
   now waits 800 ms after it finds the window.
2. With the fallback notice painted, the 400 ms foreground recheck could hide the
   window before the user read it. The recheck is skipped while a notice is set,
   so the fallback stays on screen until the user dismisses it.
3. The notice was painted at the same offset as the first result row, so it
   covered a row. It has its own row now, and mouse hit-testing subtracts it.


## .NET 10

The same source built for .NET 8 and .NET 10, measured on a copy of the real C:
index (1,392,258 entries, 162 MB) with `--index-bench`. Each figure is the median
p50 of three alternating rounds:

| Query | .NET 8 | .NET 10 |
|---|---:|---:|
| `report` | 78.8 ms | 71.0 ms |
| `glide` | 63.2 ms | 55.7 ms |
| `r` | 109.3 ms | 96.1 ms |
| `zzzzzz` (no match) | 23.2 ms | 22.3 ms |

Real paths average 116 bytes against 50 in the synthetic index above, so these
are well over the 1M figures in the v0.4.0 table. Eight test queries printed the
same rows and scores in the same order from both builds.

The project file used to set `IlcOptimizationPreference`, a name the compiler
ignores. The working name is `OptimizationPreference`, and on .NET 10 neither
value is worth setting: `Speed` was no faster than the default and made the
executable 0.23 MB larger, `Size` saved 0.55 MB and cost about 4% on `r`.

### All volumes at once

C: and D: together (1.9 million entries, 219 MB), as the window searches them:
`--index-bench` on a folder of index files, median p50 of three alternating
rounds. "Shared chunks" scans both volumes from one queue; "early drop" also
skips the exclusion and priority checks for rows that cannot reach the list.

| Query | Before | Shared chunks | With early drop |
|---|---:|---:|---:|
| `report` | 96.6 ms | 78.5 ms | 55.7 ms |
| `glide` | 84.6 ms | 68.8 ms | 49.2 ms |
| `r` | 126.4 ms | 107.4 ms | 45.3 ms |
| `users documents` | 78.5 ms | 67.0 ms | 59.9 ms |
| `zzzzzz` (almost no match) | 34.4 ms | 33.8 ms | 33.4 ms |

CPU time per `report` query fell from 624 to 423 ms. Peak working set over 63
queries was 34.4 MB, against 30.7 MB before. Thirty queries on the real indexes
returned the same rows and scores as the previous build.
