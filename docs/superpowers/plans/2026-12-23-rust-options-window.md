# Rust launcher, part 3: the Options window

**Goal:** "Settings" in the Rust launcher opens the same Options window as in C#, pixel for pixel, and saves the same `settings.json`, byte for byte. Releases carry both versions.

**Architecture:** a module `options` in `rust/crates/glide-launcher`. The window exists only while it is open, on the launcher's thread. It edits a copy of the settings; Apply hands the copy to the launcher, which takes it over and saves it. A page is a list of controls, each a small type that draws itself and answers a click; pages are functions that fill a form from top to bottom. The picture on the Window page is split in two: `preview.rs` computes and has no window, `scene.rs` draws.

**Spec:** `docs/superpowers/specs/2026-12-23-rust-port-design.md`, stage 4.

## Constraints

- GDI and DWM only; text boxes are Windows' own EDIT controls.
- Nothing of the window is made before it opens, and nothing stays after it closes: idle memory must not change.
- Class name `Glide.Options`, as in C#.
- A panic ends the launcher, so every page is built and drawn in a test, at four scalings, with full and with empty lists.
- No attribution lines in commits.

## Differences from C# on purpose

- When `settings.json` cannot be written, the window says so. C# says "saved".
- A `settings.json` edited by hand is read again before the window opens, so that Apply does not undo the edit.

## Files

| File | Holds |
|---|---|
| `glide-launcher/src/options/mod.rs` | The window: state, messages, frame, applying |
| `options/controls.rs` | Label, check, button, swatches, choice, shortcut field, table, text frame, tabs |
| `options/form.rs` | Places controls down the page, in panels |
| `options/pages.rs` | The ten pages |
| `options/preview.rs` | Where the window on the picture is, and what dragging it does |
| `options/scene.rs` | Draws the picture |
| `options/auto_start.rs` | "Start Glide when Windows starts", in the registry |
| `launcher.rs`, `layout.rs` | Applying and saving; the spot a window was last moved to |

## Tasks

- [ ] 1. The launcher remembers where each window was last moved, and saves settings it is given
- [ ] 2. `preview.rs`, with unit tests for the grips, snapping, resizing and aligning
- [ ] 3. `controls.rs`, `form.rs`, `pages.rs`, `scene.rs`, and the window
- [ ] 4. A test that builds and draws every page
- [ ] 5. Proof, on renamed copies of both versions:
  - the ten pages pixel by pixel, in both themes, and the states a click makes
  - the same clicks, drags and texts in both, then the same `settings.json`
  - idle memory before and after opening the window
- [ ] 6. A release workflow that builds both versions; README, PROGRESS, docs/performance.md
