# Rust search engine (stage 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** A Rust library and terminal program that search Glide's index files and return exactly what the C# engine returns.

**Architecture:** `rust/` is a cargo workspace: `glide-core` (library) and `glide-rs` (console program). `tests/Glide.Parity` is a C# program that runs the C# engine over an invented index and writes the inputs and expected answers to `rust/parity/`; the Rust tests replay them, and CI regenerates them to catch drift.

**Tech Stack:** Rust 1.99, `memchr` 2.8, `serde` 1, `serde_json` 1, `windows` 0.101 (known folders only); .NET 10 for the generator.

**Spec:** `docs/superpowers/specs/2026-12-23-rust-port-design.md`

## Global Constraints

- Target `x86_64-pc-windows-msvc`, static C runtime (`+crt-static`), set in `rust/.cargo/config.toml`.
- The executable is named `glide-rs`, never `glide`, until stage 3 replaces the launcher.
- Stage 1 only reads: it never writes to `C:\ProgramData\Glide` or `%APPDATA%\Glide`.
- No real path from the owner's machine is committed.
- Letter classes and case mapping come from tables exported from .NET with invariant globalization.
- Lengths, positions and ordering are in UTF-16 units.
- `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.

## Review Focus

1. An index file replaced by the service while a search reads it: the search finishes or returns an error, never garbage rows. Files are opened with read, write and delete sharing, so the service's rename succeeds.
2. A truncated index or a foreign file: an error, not a panic.
3. File names outside ASCII, including letters outside the basic plane: same score, order and highlight as C#.
4. `settings.json` with a byte order mark, `null` lists, unknown keys or broken JSON: defaults, no crash, and the file is left alone.
5. A delta that hides most of the top rows: the list is still filled from the index.

## Files

| Path | Holds |
|---|---|
| `rust/Cargo.toml`, `rust/.cargo/config.toml` | workspace, release profile, target |
| `rust/crates/glide-core/src/text.rs`, `text_tables.rs` | case folding, letter classes, UTF-16 helpers; the generated tables |
| `.../matcher.rs`, `priority.rs`, `scorer.rs`, `query.rs` | the matcher, folder priorities, row scoring and order, term splitting |
| `.../constraints.rs`, `intent.rs`, `settings.rs`, `history.rs`, `folders.rs` | filters and scopes, reading a query, the stored files, known folders |
| `.../index/file.rs`, `reader.rs`, `delta.rs`, `search.rs` | header, record splitting, delta overlay, parallel scan and merge |
| `.../recent.rs` | the recently-opened boost |
| `rust/crates/glide-core/tests/parity.rs`, `index.rs` | replay of the shared cases; index behaviour |
| `rust/crates/glide-core/examples/dump.rs` | prints rows for comparison on real indexes |
| `rust/crates/glide-rs/src/main.rs` | `--search`, `--index-bench`, `--index-info` |
| `tests/Glide.Parity/` | the generator and the C# side of the real-index comparison |
| `scripts/compare-engines.ps1` | runs both over a frozen copy of the real indexes |

## Tasks

### Task 1: Workspace, generator, letter tables

**Produces:** `text::{to_lower(u16) -> u16, to_upper(u16) -> u16, is_letter_or_digit(u16) -> bool, is_upper(u16) -> bool, is_lower(u16) -> bool, lower(&str) -> String, eq_ignore_case(&str, &str) -> bool, starts_with_ignore_case(&[u16], &[u16]) -> bool, compare(&str, &str) -> Ordering, utf16_len(&str) -> usize}`

- [x] Create `tests/Glide.Parity` (console, `InvariantGlobalization`, not in the test run, in `Glide.sln`), with commands `generate <repo root>` and `dump <index folder> <query file>`; add it to `InternalsVisibleTo`.
- [x] `generate` writes `text_tables.rs` and `rust/parity/{index-c.gidx,index-d.gidx,index-d.delta,cases.json}`. Two runs give identical bytes.
- [x] Rust tests: `to_lower('É') == 'é'`; `½` is not a letter or digit; `ⅷ` is neither upper nor lower; `compare` orders U+1F600 before U+FF01, as UTF-16 does.
- [x] Commit.

### Task 2: Matcher, priorities, scoring, terms

**Produces:** `matcher::{score(&[u16], &[u16]) -> Option<i32>, score_bytes(&[u8], &[u8]) -> Option<i32>, positions(&[u16], &[u16]) -> Vec<i32>}`, `priority::Priorities::new(&FileSearch) -> Priorities` with `excludes*` and `adjustment*`, `query::parse(&str) -> Vec<String>`, `scorer::Terms::new(&str)`, `scorer::try_score*(.., floor: i32) -> Option<i32>`.

- [x] `parity.rs::matcher_cases` replays pattern, candidate, score and positions, through both the byte and the UTF-16 path when both are ASCII. Run: fails to compile. Implement. Run: passes.
- [x] Port the assertions of `PriorityTests` and `QueryParserTests`.
- [x] Commit.

### Task 3: Settings, constraints, intent

**Produces:** `settings::Settings { file_search, search_filters, web_searches }` with `load(&Path) -> Settings`, `constraints::Constraints` with `accepts_bytes` and `accepts`, `intent::parse(&str, &[SearchFilter], &[WebSearch], &dyn Fn(&str) -> bool) -> Intent`.

- [x] `parity.rs::intent_cases` replays kind, text, constraints, filter name, web URL and folder.
- [x] Settings tests for Review Focus 4, and that a file from before a list existed gets the defaults while an empty list stays empty.
- [x] Commit.

### Task 4: Index and delta reading, search

**Produces:** `index::search::{search(&[PathBuf], &str, usize, Option<&Constraints>, &Priorities, &Cancel) -> Result<Vec<SearchResult>, SearchError>, count(&Path) -> io::Result<u32>}`, `index::delta::load_for(&Path) -> Arc<IndexDelta>`.

- [x] `parity.rs::search_cases` replays rows, scores, kinds and highlights over one volume, two volumes, and with the delta.
- [x] `index.rs`: chunk boundaries with 64-byte records in ASCII and non-ASCII; two volumes over 2 MB each, compared with a plain scan of every row; Review Focus 1, 2 and 5; a cancelled search returns `Cancelled`.
- [x] Commit.

### Task 5: Recently opened entries

**Produces:** `history::load(&Path) -> Vec<String>`, `recent::apply(Vec<SearchResult>, &[String], &str, usize, Option<&Constraints>, &Priorities) -> Vec<SearchResult>`.

- [x] `parity.rs::recent_cases` replays the boosted and added rows.
- [x] Commit.

### Task 6: Terminal program, real-index comparison, measurements

- [x] `glide-rs --search <query>`, `--index-bench <path> [--query --iterations --warmup --repeats --budget-ms]`, `--index-info <path>`, printing what `glide.exe` prints.
- [x] `scripts/compare-engines.ps1` freezes a copy of the index folder, runs both dumps over at least 30 queries, reports differing queries and exits 1 if there are any. It deletes only the copy it made.
- [x] Benchmark C# and Rust one after the other on the frozen copy: `report`, `glide`, `r`, `users documents`, `zzzzzz`; p50, p95, CPU time and peak working set.
- [x] CI: a `rust` job (fmt, clippy, tests, release build) and a step in `build` that regenerates the shared cases and fails on a difference.
- [x] Record the numbers in `docs/performance.md` and the stage in `PROGRESS.md`. Commit.
