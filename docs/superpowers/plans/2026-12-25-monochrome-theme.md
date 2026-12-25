# Monochrome theme Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Glide draws itself in black, white and grey only, in light and dark mode, in the Rust and the C# version alike.

**Architecture:** The palette moves into the two cores, where tests measure every pair and the parity file compares the two. The windows take all colors from it. Round corners are blended from one cached picture, and a step in the list paints two rows.

**Tech Stack:** Rust with `windows` 0.101, .NET 10 NativeAOT. No new packages.

**Spec:** `docs/superpowers/specs/2026-12-25-monochrome-theme-design.md`

## Global Constraints

- Every color Glide draws has the same value for red, green and blue, and both versions have the same values.
- Text 4.5:1 or more; signs, lines of fields, the focus and solid fills beside what they lie on 3:1.
- Icons from Windows keep their colors.
- GDI and DWM only. Opening, typing and memory as before; measured before and after.
- Parts of the picture that are painted alone equal a full painting.
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` in `rust/`; `dotnet test Glide.sln -c Release`; regenerated parity files equal the committed ones.
- Commits carry no attribution lines.

## Review Focus

1. `settings.json` still has an accent, known or not: Glide starts with the theme that is set, and the next save leaves the accent out. Test in task 4.
2. The selection moves while the list scrolls, a notice is shown or a row says "Copied": nothing old stays on screen. Test in task 2.
3. Letters that match make a name wider than its place: it ends in "…" and never runs into the key beside it. Test in task 2.
4. An error in Options takes several lines: it is shown whole beside its sign. Test in task 3.
5. Shapes smaller than twice their radius, such as the mark of a row at 100%: they stay inside their area. Test in task 2.

## Tasks

### Task 1: The palette in both cores

**Files:** new `rust/crates/glide-core/src/palette.rs`, `src/Glide.Core/Ui/Palette.cs`, `tests/Glide.Core.Tests/PaletteTests.cs`; `LauncherCases.cs`, `launcher_parity.rs`, `rust/parity/launcher.json`.

**Produces:** `Palette` with `is_dark` and the roles of the spec as `u32`/`int` 0xRRGGBB; `Palette::new(is_dark)` / `Palette.Of(dark)`; `Touch::{None, Hovered, Pressed}`; `shaded(color, touch)`; `mix(over, under, amount)`; in C# also `Contrast(a, b)`.

- [x] Tests: every role is a grey; every pair of the spec reaches its contrast, also under the pointer and pressed; a solid fill changes under the pointer; black on white is 21:1. Run: does not compile. Implement. Run: passes.
- [x] Section `palettes` in the parity file, replayed in Rust. Commit.

### Task 2: The Rust search window

**Files:** `gdi.rs`, `theme.rs`, `icons.rs`, `paint.rs`, `input.rs`, `launcher.rs`, `spoken.rs`.

**Produces:** `Canvas::rounded` and `ring` with smooth corners; `Font::smooth`; `Icons::of(rows, is_large)`; `Launcher::draw_part(target, area)`; `Launcher::redraw_row(row)`.

- [x] Tests in `gdi.rs`: the middle and the straight edges have the full color, a corner has steps in between and is the same in all four, nothing is drawn outside the area, also when it is smaller than two radii.
- [x] Tests in `paint.rs`: after each of several steps the parts painted alone equal a full painting, in the launcher and a bar, with a notice, with "Copied" and while scrolling; a name whose matching letters make it too wide ends in "…"; no text is cut off; no pixel has a color where no icon is.
- [x] Run: fail. Implement. Run: pass. Commit.

### Task 3: The Rust Options window

**Files:** `options/{mod,controls,scene,form,pages,keyboard,spoken}.rs`.

- [x] Tests: no pixel of any page has a color in either theme, apart from the logo; an error is whole beside its sign at every scaling; the Appearance page has the three themes as its only stops.
- [x] Run: fail. Implement, without `Kind::Accents`. Run: pass. Commit.

### Task 4: C#, and the accent setting

**Files:** `Ui/{UiNative,IconCache,SearchWindow,SearchWindow.Access,SettingsWindow*,TrayIcon}.cs`; `AppSettings.cs`, `SettingsManager.cs`, `settings.rs`; delete `Ui/Palette.cs`, `AccentPresets.cs`, `accent.rs` and their tests.

- [x] Test: a file with an accent loads, and is saved without one. Run: fails. Remove the setting in both, regenerate the parity file. Run: passes.
- [x] The same drawing as in Rust; compare the pictures of both versions, pixel by pixel where the fonts allow. Commit.

### Task 5: Pictures, cost, words

- [x] Pictures of both versions in both themes, search window, a bar and every page of Options.
- [x] Memory, window, first letter and step before and after, both versions, each twice. `docs/performance.md`, `README.md`, `PROGRESS.md`. Commit.
