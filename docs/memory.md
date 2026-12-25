# Memory

Memory is the constraint that shapes the architecture, so it is measured, not
estimated.

The numbers of Glide on this page are those of the C# version, which was removed on 2026-12-25.
Those of the Rust version are in `docs/performance.md`; it needs about 4 MB of private memory
while hidden.

## Baseline: Listary 6.3.5.94

Measured 2026-10-29 on this machine while Listary was running normally.

| Process | Working set | Private | Threads |
|---|---:|---:|---:|
| Listary.exe (WPF, 32-bit) | 389.9 MB | 344.7 MB | 92 |
| Listary.Service.exe | 20.2 MB | 16.1 MB | 5 |
| ListaryHookHost64.exe | 7.9 MB | 1.3 MB | 1 |
| ListaryHookHost32.exe | 8.5 MB | 1.3 MB | 1 |
| **Total** | **426.5 MB** | **363.4 MB** | |

`listary-core.exe` and `listary_engine.dll` were not resident at the time, so
indexing memory is not part of that number.

## Glide floor: v0.1.1

Native-AOT publish of `src/Glide.App`, no UI, idle for 5 seconds, 25 samples of
working set every 200 ms:

| Metric | Value |
|---|---:|
| Average | 8.0 MB |
| p95 | 8.3 MB |
| Max | 8.3 MB |

This is the runtime floor: GC, thread pool, and the loaded image. It is not yet
comparable to the baseline table above because no UI or index exists. It does
show that the chosen stack costs a fraction of the replaced UI process.

## Gate

```
cd rust; cargo build --release; cd ..
powershell -File scripts\measure-memory.ps1 -AppArgs "--snapshot artifacts\bench-100k.txt" -Duration 8
powershell -File scripts\ui-smoke.ps1
```

The script samples `WorkingSet64` and exits non-zero when p95 exceeds the budget.
`-Duration` stops sampling after N seconds, which is how the resident launcher is
measured. Budget for v0.2.0 and later: 50 MB idle. Raise it only with a recorded reason.

## UI, v0.3.0

| Case | Working set |
|---|---:|
| Hidden, 100k snapshot entries | 33.8 MB |
| Window shown, 100k snapshot entries | 38.5 MB |
| Folder scan, 75k profile entries | 43.8 MB |
| Folder scan, 200k profile entries | 88.2 MB, rejected |

The 200k case is why the scan is capped. A path string on the managed heap costs
about 390 bytes per real entry, so the cap is a budget decision, not a product
decision.

## Index, v0.4.0

The same 100k entries, now behind an index file in `%ProgramData%\Glide`:

| Case | Working set |
|---|---:|
| Window shown, 100k index, typing `report` | 18.4 MB |
| Whole process, 1M index, 600 queries | 36.8 MB average, 39.2 MB peak |

The launcher keeps no entries of its own. The 18.4 MB is the window, the fonts
and brushes, and one 128 KB read buffer per worker; the strings are the 50 rows
on screen. The 1M row is the same benchmark loop the latency numbers come from,
which is the worst case: it never lets the process settle between queries.

`scripts/ui-smoke.ps1 -AppArgs "--index artifacts\bench-100k.gidx"` is the run
behind the first row, and it also asserts the window still shows, focuses, hides,
and reopens with an index behind it.

## Settings, themes, v0.5.0

Same 100k index, dark theme, published binary, after the settings load, the
hotkey registration, and the cached bookmark/history stores were added:

| Case | Working set |
|---|---:|
| Window shown, 100k index, dark theme | 19.5 MB |
| Window shown, 100k index, light theme | 19.5 MB |
| Hidden with the hotkey notice painted | 19.6 MB |

That is +1.1 MB over v0.4.0: two color sets' brushes and fonts, the parsed
settings object, and at most 100 cached path strings from the two stores. Both
themes stay 30 MB under the budget.


## Listary parity, v0.6.0

Same 100k index, published binary, with the keyboard hook thread, the
foreground watcher for Quick Switch, and COM initialized on the window thread:

| Case | Working set | Private |
|---|---:|---:|
| Hidden, idle (`measure-memory.ps1`, 8 s) | 13.3 MB p95 | |
| After six queries, including `C:\` browsing and Explorer folder lookup | 28.1 MB | 14.7 MB |

The idle figure is lower than v0.5.0 because the GC no longer runs a background
thread (`ConcurrentGarbageCollection=false`) and compacts more eagerly
(`System.GC.ConserveMemory=5`). The hook thread reserves a 128 KB stack. After
use, most of the working set is shared pages from `shell32`/`combase` that the
first `ShellExecute` or COM call maps; private memory stays under 15 MB.

The service gets the same GC settings. Its idle cost was dominated by
rebuilding the C: index every ten to fifteen seconds, which v0.6.0 stops; see
`docs/index.md`, "Which records count". Its working set could not be measured
here without an elevated shell.

For comparison, Listary on the same machine: 222.9 MB working set and 362.8 MB
private in `Listary.exe` alone (`docs/listary-analysis.md`).

## .NET 10

| Case | .NET 8 | .NET 10 |
|---|---:|---:|
| Idle, no window (`measure-memory.ps1`, 5 s), p95 | 9.8 MB | 8.3 MB |
| After the UI smoke run, 100k index | 24.0 MB | 23.8 MB |
