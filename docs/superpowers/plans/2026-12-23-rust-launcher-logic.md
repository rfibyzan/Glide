# Rust launcher, part 1: the logic without a window (stage 3) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Everything the launcher works out without drawing exists in `glide-core` and gives the C# answers: settings, history, bookmarks, calculator, commands, folder listing, shortcuts, window placement, accent colors, and the text box.

**Architecture:** One module per subject in `glide-core`, as in `Glide.Core`. `tests/Glide.Parity` runs the C# versions over invented input and writes `rust/parity/launcher.json`; `tests/launcher_parity.rs` replays it. The windows, tray and hooks follow in a plan of their own and change nothing here.

**Tech Stack:** Rust 1.99, `serde_json`, `windows` 0.101; .NET 10 for the generator.

**Spec:** `docs/superpowers/specs/2026-12-23-rust-port-design.md`

## Global Constraints

- Same features, look and settings; no new features while a part is moved.
- The C# and the Rust launcher read each other's `settings.json`, `history.json` and `bookmarks.json`. A file saved by either has the same bytes.
- Lists hold at most 50 paths, most recent first, one per path ignoring case.
- No real path from the owner's machine is committed.
- `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.

## Differences from C#, on purpose

- `null` in place of any setting means its default. C# does this for texts and lists, and takes the whole file as broken when a number or a switch is `null`.
- A filter without a name is shown by its keyword, also when the name is empty rather than `null`.
- Start with Windows (`AutoStart`) moves with the Options window, its only user.

## Review Focus

1. `settings.json` has a typo: the launcher starts with the defaults, and the broken file is kept as `settings.json.bad` before anything is saved over it.
2. The disk is full or the file is read-only when a setting or a path is saved: the old file stays whole and the launcher goes on.
3. A folder that cannot be opened, or a network share that is gone, is listed: no rows, no panic.
4. Text pasted into the box holds emoji or half a surrogate pair: no position inside a pair, no panic, at most 200 units.
5. A shortcut edited by hand is nonsense: it is refused, never registered as another key.

## Tasks

### Task 1: Cases, and the modules that only compute

**Produces:** `calculator::answer(query: &str) -> Option<String>`; `commands::{Command { title, target, keywords, arguments }, built_in() -> Vec<Command>, matching<'a>(query: &str, commands: &'a [Command]) -> Vec<&'a Command>, SETTINGS, EXIT}`; `shortcut::{Shortcut { modifiers: u32, key: u32 }, Shortcut::new(modifiers, key) -> Option<Self>, Shortcut::from_spec(&str) -> Option<Self>, Display}`; `placement::{Rect, place, capture, launcher, inside, input_at_bottom, below, fit_rows, clamp_x, clamp_top, clamp_bottom}`; `accent::{Accent { name, label, dark, light }, ALL, find(&str) -> &'static Accent, mix(over: u32, under: u32, amount: f64) -> u32}`; `editor::LineEditor`.

- [x] `Glide.Parity generate` writes `launcher.json` with a section per module: inputs and C#'s answers, seeded random ones for placement and the text box.
- [x] `launcher_parity.rs` replays each section. Fails to compile; implement; passes.
- [x] Tests: `half_a_pair_is_never_split_or_kept_out_of_place`, `nonsense_is_no_shortcut`.

### Task 2: Files of the user's

**Produces:** `settings::Settings` with every field of `AppSettings`, `Settings::{load(&Path), load_or_create(&Path), parse(&str), save(&self, &Path) -> io::Result<()>, tidy(self) -> Self}`; `path_list::PathList::{load(&Path), items(), contains(&str), add(&str) -> io::Result<()>, remove(&str) -> io::Result<()>}` for history and bookmarks; `drives::{is_fixed(&str), is_known_missing(&str), is_known_directory(&str)}`.

- [x] Sections `settings` (file in, file out) and `lists` (steps, file out) in `launcher.json`; replayed byte for byte.
- [x] Tests: `a_broken_file_is_kept_beside_the_defaults`, `a_save_that_fails_leaves_the_old_file`.

### Task 3: Listing a folder

**Produces:** `browse::list(folder: &str, filter: &str, limit: usize, show_hidden: bool, cancel: &AtomicBool) -> Result<Vec<SearchResult>, SearchError>`.

- [x] Section `folder`: invented names, filters and limits, with C#'s rows from a real temporary folder. The Rust test makes the same folder.
- [x] Tests: hidden files, a folder that is missing, a cancelled listing.

### Task 4: Proof

- [x] Break each module on purpose; the tests notice.
- [ ] CI passes unchanged: it runs the generator and fails when `rust/` differs.
- [x] `PROGRESS.md`; commit.
