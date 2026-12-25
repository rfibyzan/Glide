# Glide in Rust only: design

2026-12-25. The owner: "if Rust is proven faster than the C# version in most respects, better remove the C# version". This takes back the decision of 2026-12-23 to keep two versions.

## Is it proven

From `docs/performance.md`, both versions side by side on the same PC and indexes:

| | C# | Rust |
|---|---:|---:|
| Search over 1.9 million files, no changes waiting | 34–58 ms | 31–47 ms |
| The same with changes waiting | 98–255 ms | 31–47 ms |
| Memory of a search at most | 28–112 MB | 9–11 MB |
| One letter to its list, 2026-12-25 | 278 ms | 52 ms |
| Private memory, hidden after start | 6.1 MB | 4.0 MB |
| Making an index from the records of C: | 1,050 ms | 690 ms |
| Program file | 4.56 MB | 1.42 MB |

About the same: shortcut to window, a step in the list, a change of page in Options, and a whole rebuild of an index, which mostly waits for Windows. C# is ahead by 1 ms or less in the movements of Options. Nothing that a user can do is in C# only, and the owner has used the Rust launcher and service every day since 2026-12-23.

## Goals

- One version. A change is made once.
- Nothing that Glide does changes, and the program that comes out is the same.
- No behavior loses its test.

## Non-goals

- Not a new name for `glide-rs.exe`: the entry that starts it with Windows, the shortcut and the service name it.
- Not another format for settings, history or index files. Who comes from v0.7.0 keeps them.

## Approaches

- **Chosen: remove the C# sources, keep what was recorded of them.** `rust/parity` holds over 2,000 cases with the answers of the C# version, and the Rust tests replay them without .NET. From now on they are ordinary test data: whoever changes a rule on purpose changes its cases.
- Rejected: keep the C# engine only to make those cases. It would need the whole of `Glide.Core` and .NET in CI, and new features would have to be written twice after all.
- Rejected: keep the C# version on a branch that is looked after. Nobody would. Its last state is commit `c865c3a` in the history of `main`.

## What goes and what moves

- Goes: `src/`, `tests/`, `Glide.sln`, `Directory.Build.props`, `global.json`, `scripts/bench-query.ps1`, `scripts/compare-engines.ps1`, the two examples of `glide-core` that only served the comparison, and the .NET parts of CI and the release.
- Moves: the icon of the program and the pictures of the tray icon, into the crates that use them.
- Changes: `scripts/verify-service.ps1` has the Rust service read the real volumes and runs its live tests; it no longer compares two builders. CI still lets the service take over from one that is installed elsewhere, now another copy of the Rust program. No release was ever published on GitHub, so nobody else has the C# service.
