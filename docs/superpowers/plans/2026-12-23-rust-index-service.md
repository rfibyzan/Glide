# Rust index service (stage 2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `glide-rs --service` does what `glide.exe --service` does: it keeps `index-*.gidx` and `index-*.delta` current, writing the same bytes the C# service writes.

**Architecture:** What turns journal records into files goes into `glide-core` and takes its records from the caller, so it is tested without a volume or administrator rights. A new crate, `glide-service`, reads the volume, runs the polling loop, and talks to the service control manager. `tests/Glide.Parity` writes invented records with the index and deltas C# makes of them; the Rust tests must make the same.

**Tech Stack:** Rust 1.99, `windows` 0.101, `memchr` 2.8; .NET 10 for the generator.

**Spec:** `docs/superpowers/specs/2026-12-23-rust-port-design.md`

## Global Constraints

- Index files byte for byte identical to C#; delta files equal.
- Service name `GlideIndex`, display name `Glide Index`, flags `--service`, `--service-install`, `--service-uninstall`, `--service-build`, `--service-console`, all as today. Same log file and line format.
- Timings as in `IndexWorker.cs`: poll 1 s, quiet 3 s, at most 15 s, retry 30 s, save every 2 s, 60 s to 10 min between rebuilds, 6 times the last rebuild's length, 5,000 delta entries, 200 deleted folders.
- Nothing is installed, stopped or replaced on the owner's machine by a test or script. The service smoke script refuses to run where `GlideIndex` already exists.
- No real path from the owner's machine is committed.
- `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.

## Differences from C#, on purpose

- The fallback that scanned folders when the journal gave no entries is not ported. The MFT always holds entries on a volume that has files, and the fallback has never run in the owner's log.
- A stop during a rebuild ends the rebuild at the next block of records, instead of waiting up to 30 seconds for it. The old index stays.

## Review Focus

1. The service is stopped, or the disk fills up, in the middle of a rebuild: the old index stays whole, and no `.tmp` file is left.
2. A launcher holds the index or the delta open while the service replaces it: the replacement succeeds or is tried again, and no change is lost.
3. A folder tree is made, filled and deleted between two polls: no endless rebuilds, and nothing below it is shown.
4. The journal is deleted, recreated or overrun: a rebuild follows after the retry delay, and the loop goes on.
5. Names with half a surrogate pair, names outside ASCII, paths past 1,024 characters: same bytes as C#, no panic.

## Files

| Path | Holds |
|---|---|
| `rust/crates/glide-core/src/index/usn.rs` | one journal record read in place, record numbers, reasons |
| `.../index/replace.rs`, `writer.rs` | writing a file beside its target and moving it into place; the index format |
| `.../index/directories.rs`, `builder.rs` | the packed folder table; the two passes over the MFT |
| `.../index/quiet.rs` | which folders are skipped or quiet; `ChangeFilter` |
| `.../index/changes.rs` | the delta being recorded and saved; `Recorder` |
| `rust/crates/glide-core/tests/service_parity.rs` | replay of the shared records and changes |
| `rust/crates/glide-core/examples/build.rs` | index from a file of records, and records from an index, for real data |
| `rust/crates/glide-service/src/` | `volume.rs`, `schedule.rs`, `worker.rs`, `log.rs`, `host.rs`, `installer.rs`, `lib.rs` (the commands) |
| `rust/crates/glide-service/tests/live.rs` | the loop on a real volume; needs an elevated prompt |
| `tests/Glide.Parity/` | `RecordFile.cs`, `ServiceCases.cs`; commands `capture`, `build`, `diff` |
| `scripts/verify-service.ps1`, `scripts/service-smoke.ps1` | both builders over one real MFT; install, change a file, search, uninstall |

## Tasks

### Task 1: Records, writer, builder

**Produces:** `usn::{Record { id, parent, attributes, reason, .. }, records(&[u8]) -> impl Iterator<Item = Record>, number(u64) -> u64, ROOT}`; `replace::Replacement::{create(&Path) -> io::Result<Self>, commit(self) -> io::Result<()>}`; `writer::IndexWriter::{create(&Path), write(&str, bool), finish(self) -> io::Result<u32>}`; `builder::build(index: &Path, root: &str, quiet_folder: Option<&str>, read: &mut dyn FnMut(&mut dyn FnMut(&[u8]) -> io::Result<()>) -> io::Result<()>) -> io::Result<Built { entries, records, directories, quiet }>`.

- [x] `Glide.Parity generate` also writes `records.bin` (blocks of records, each after its length as u32), `records.gidx` and `records.json` (counts and quiet ids): the awkward cases and a random tree from `IndexBuilderTests`.
- [x] `service_parity.rs::the_same_records_make_the_same_index` compares bytes, counts and quiet ids. Fails to compile; implement; passes.
- [x] Tests: a read that fails in either pass leaves the old index and no `.tmp`; an index held open by a reader is replaced; a name of 40,000 bytes and a path of 20,000 characters.
- [x] `examples/build.rs from-index` makes records from a real index and `build` turns them back: the same file. Record time and peak memory of both builders.
- [x] Commit.

### Task 2: Change filter, delta writing, recorder

**Produces:** `quiet::ChangeFilter::{new(HashSet<u64>), is_relevant(&mut self, &Record) -> bool, len()}`; `changes::Changes::{add, remove, remove_tree, len, trees, save(&mut self, &Path) -> io::Result<()>}`; `changes::Recorder::{apply(&mut self, &Record, impl FnOnce(u64) -> Option<String>) -> bool, end_batch, reset, needs_rebuild}`.

- [x] `generate` also writes `changes.json`: seeded batches of records with the folders that can be found during each, and after them what C# says: relevant or not, delta changed or not, rebuild needed or not, and the delta file's text.
- [x] `service_parity.rs::the_same_changes_make_the_same_delta` replays them. Fails; implement; passes.
- [x] Port the recorder and tree tests of `IndexDeltaTests` and the filter tests of `QueryIntentTests` that the replay does not cover: 3,000 folders deleted bottom up stay linear; a saved delta read back by `IndexDelta::parse`; an empty delta deletes the file; saving over a file a reader holds.
- [x] Commit.

### Task 3: Volume, schedule, worker, log

**Produces:** `volume::Volume::{open(char), root(), journal() -> io::Result<Position>, read_all(&mut [u8], &Stop, visit), read_changes(&mut Position, &mut [u8], visit), path_of(u64) -> Option<String>}`; `volume::fixed_ntfs() -> Vec<char>`; `schedule::Schedule::{changed(now), due(now) -> bool, rebuilt(started, now)}`; `worker::run(folder: &Path, &Log, &Stop)`; `Stop::{request, is_requested, wait(Duration) -> bool}`.

- [x] Schedule tests with invented times: 3 quiet seconds; 15 seconds of constant change; not within a minute of the last rebuild; 6 times a slow rebuild; doubling to at most 10 minutes while rebuilds follow back to back, and back to the floor after a pause.
- [x] `path_of` test without elevation, with a folder's own handle as the volume hint: a deep path past 1,024 characters, a deleted folder.
- [x] `tests/live.rs`, ignored unless elevated: index a volume into a temporary folder; a new file, a rename, a deleted tree show up in the delta; stop ends the loop and leaves no `.tmp`.
- [x] Commit.

### Task 4: Service host, installer, commands

**Produces:** `glide_service::{run(args: &[String]) -> Option<ExitCode>, USAGE}`, called by `glide-rs`.

- [x] Port `ServiceHost`, `ServiceInstaller`, `TokenPrivilege`, `ServiceCommands`. A panic is logged before the process ends, so the control manager restarts the service.
- [x] `--service-build [folder]` writes to another folder when given one, for comparisons.
- [x] `scripts/service-smoke.ps1`; refuses to run where the service exists.
- [x] Commit.

### Task 5: Proof on real volumes, CI, documents

- [x] `scripts/verify-service.ps1`: one capture of a real MFT, both builders, same bytes; then a live Rust build against it, reporting paths only one has. Run it on the owner's machine and record the time and memory.
- [ ] CI: the runner is elevated, so the job `service` runs `verify-service.ps1` on its own volumes and the smoke script with the C# and the Rust service. Written; not yet run.
- [ ] Update `docs/index.md`, `docs/performance.md`, `PROGRESS.md`, `README.md`.
- [ ] Commit. The swap on the owner's machine is a separate step that they approve and run.
