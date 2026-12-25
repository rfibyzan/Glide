# Options Motion Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A check mark that fills in and a focus line that slides, in the Options window of both versions.

**Architecture:** The sums go into the two cores, where parity files compare them. The windows keep what moved and when, as the markers do, and share their timer. Each picture repaints only what changed.

**Tech Stack:** Rust with the `windows` crate, C# on .NET 10 NativeAOT, GDI.

**Spec:** `docs/superpowers/specs/2026-12-25-options-motion-design.md`

## Global Constraints

- Box 150 ms, mark 350 ms, back 150 ms, line 150 ms; all `cubic-bezier(0.22, 1, 0.36, 1)`.
- GDI only. No timer while nothing moves. Nothing moves when Windows' "Animation effects" is off.
- The search window and the bars are not touched.
- Every fix goes to both versions.

## Review Focus

- Keys that come faster than 150 ms: the line goes on from where it is and does not jump back.
- A box clicked twice within 150 ms: it turns back from where it is.
- A mouse click while the line slides: the line is gone, and a text box has its frame at once.
- Another page, or another scaling, while something moves: no leftovers of the old place.
- A control that goes away under the keyboard, as "Remove" in a list does.

### Task 1: The sums, in both cores

**Files:** `src/Glide.Core/Ui/Motion.cs`, `rust/crates/glide-core/src/motion.rs`, `tests/Glide.Core.Tests/MotionTests.cs`, `tests/Glide.Parity/LauncherCases.cs`, `rust/crates/glide-core/tests/launcher_parity.rs`, `rust/parity/launcher.json`

**Produces:** Rust `LINE_MS: u32`, `follow(from: i32, to: i32, elapsed: u32) -> i32`, `Tick { fill: f64, mark: f64 }` with `Tick::at_rest(is_on: bool)`, `check(from: Tick, is_on: bool, elapsed: u32) -> Tick`, `check_ms(is_on: bool) -> u32`. C# `Motion.LineMs`, `Motion.Follow`, `Tick(double Fill, double Mark)` with `Tick.AtRest`, `Motion.Check`, `Motion.CheckMs`.

- [x] Tests in `MotionTests`: `Follow` starts at once, never turns back and is there after 150 ms; `Check` fills before the mark is drawn, ends exactly at rest, and turns back from where it is.
- [x] Parity sections `follows` and `checks`. Run them: they fail to build.
- [x] Write both. Run again: they pass. Commit.

### Task 2: The Rust window

**Files:** `rust/crates/glide-launcher/src/options/{moves,controls,keyboard,mod}.rs`

- [x] Tests in `moves.rs`: the line slides with Tab and turns from where it is; it is simply there on the first key, after a click and on another page; a text box gets its frame when the line arrives; a box fills and turns back; only what moves is painted; nothing moves without animation effects.
- [x] Run them: they fail. Write it. Run again: they pass. Commit.

### Task 3: The C# window

**Files:** `src/Glide.App/Ui/SettingsWindow{,.Moves,.Keyboard,.WindowPage}.cs`

- [ ] The same as task 2, compared with the Rust window picture by picture with a clock that is held: a check on and off, turned back on the way, Tab through a page, the arrow keys, a text box, another page. Commit.

### Task 4: Cost and documents

- [ ] Measure before and after. `docs/performance.md`, `PROGRESS.md`, all checks, real builds of both.
