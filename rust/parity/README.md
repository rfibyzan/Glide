# Recorded answers

What Glide must answer, as files that the tests of `glide-core` replay:

| File | What is in it | Test |
|---|---|---|
| `cases.json`, `index-*` | queries over two small invented indexes, with the rows, scores and highlights they give | `parity.rs` |
| `launcher.json` | sums, commands, shortcuts, colors, places of windows, edits, settings, lists, movements | `launcher_parity.rs` |
| `service/` | records of an invented volume, with the index and the changes they make | `service_parity.rs` |

They were recorded in December 2026 from the version of Glide in C#, which this one replaced. That
version is in the history up to commit `c865c3a`, with the program that recorded them in
`tests/Glide.Parity`.

They are ordinary test data now. Whoever changes a rule on purpose changes its cases in the same
commit, and says why. No file here has a real path in it.
