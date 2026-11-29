# UI redesign (Page 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bring the search window and Options in line with the approved redesign on Page 1 of `docs/design/glide-redesign.figcraft`.

**Architecture:** Paint-only changes in the two GDI windows. The search window gets icon tiles, an Enter label on the selected row, a key-hint footer and two-line state messages. Options gets a darker sidebar with a Surface content panel, check and text rows grouped into bordered panels, and a focus ring on the text field that has the keyboard.

**Tech Stack:** C# 12, .NET 8 Native AOT, raw Win32 GDI.

**Spec:** `docs/design/redesign-rationale.md` (with the Page 1 frames in `docs/design/glide-redesign.figcraft`)

## Global Constraints

- Plain GDI and DWM only: `Fill`, `UiNative.FillRounded`, `DrawTextW`, `DrawIconEx`. No Direct2D, GDI+, gradients, blur, animation.
- No new work per keystroke beyond painting; no allocations added to the row loop beyond what exists.
- Colors from `Palette` only (Background, Surface, Raised, Selection, Border, Ink, Dim, Accent, OnAccent). Small text uses Dim, never Placeholder.
- Radii: rows and panels 8, tiles 8, fields and buttons 6 (scaled).
- No em dash in any user-visible text.
- Working set within 1 MB of the 66.8 MB smoke baseline (100k snapshot).

## Review Focus

1. Clicking in the footer must not open or select a row.
2. The Explorer and dialog bars (compact mode) must look and size exactly as before: every change is gated on `!IsCompact`.
3. A list shorter than the visible rows: the footer sits right under the last row, no gap.
4. Light theme: the footer, panels and focus ring stay visible (Surface vs Background, Border lines).
5. Options pages other than General (Appearance radios, Web Search, Commands, Integration): grouped rows keep their click targets and the native edit boxes stay aligned with their frames.

## Deliberately unchanged

The compact bar already matches the design (single-line rows, accent stripe on the selected row); it is not touched.

---

### Task 1: Search window rows: icon tiles and the Enter label

**Files:** Modify `src/Glide.App/Ui/SearchWindow.cs` (`PaintRowBackground` ~3379, `PaintFileIcon` ~3400, `IconSize` ~3398, the hint in `PaintList` ~3353, `PaintTwoLines` ~3429).

- [ ] **Step 1:** In the launcher (not compact): `IconSize` is 32; `PaintFileIcon` fills a Raised rounded tile (radius 8) of that size and draws the shell's small icon (`small: true`) centred in it at `Scale(16)`. `PaintRowBackground` drops the accent pill when not compact (the bar keeps it). The selected row's hint is `"Enter"`, drawn inside a Raised chip (radius 5, 1 px Border edge) instead of `Ctrl+N`; other rows keep `Ctrl+N` in Dim.
- [ ] **Step 2:** Build: `dotnet build Glide.sln -c Release`, expect 0 warnings, 0 errors. Run the snapshot instance, type `report`, capture the window; expect tiles, no pill, `Enter` chip on row 1.
- [ ] **Step 3:** Commit `Draw result icons on tiles and label the selected row with Enter`.

### Task 2: Search window footer

**Files:** Modify `src/Glide.App/Ui/SearchWindow.cs` (`UpdateWindowSize` ~3044, `Paint` ~3067, the brush set ~779 and `DeleteBrushes` ~3579, row hit-testing ~1582).

**Interfaces:** Produces `FooterHeight` (`Scale(34)` when the launcher shows result rows, else 0) and `_brushSurface`.

- [ ] **Step 1:** `FooterHeight` is non-zero only when not compact and `_results.Length > 0` (calculator and messages get no footer). `UpdateWindowSize` adds it. `Paint` fills the bottom `FooterHeight` with Surface, a 1 px Border line on top, and draws `Enter  Open      Ctrl+Enter  Open folder      Tab  Browse      F2  Actions` in `_fontPath`, Dim, left aligned at `SidePadding`. Row hit-testing ignores y at or below the footer top.
- [ ] **Step 2:** Build, run, type `report`; expect the footer under row 9 and a click on the footer to change nothing (Review Focus 1); type `report-0031` (one match) and expect the footer right under the single row (Review Focus 3).
- [ ] **Step 3:** Commit `Show the main keys in a footer under the results`.

### Task 3: Two-line state messages

**Files:** Modify `src/Glide.App/Ui/SearchWindow.cs` (`PaintList` ~3273-3307, `SetNotice` callers ~290-296).

- [ ] **Step 1:** Add `PaintMessage(IntPtr dc, int width, int top, string title, string detail)`: title in `_fontName`, Ink; detail in `_fontPath`, Dim, ellipsis; both from `SidePadding`, inside one row. In the launcher use it for: indexing (`Indexing <root>` or `Indexing`, detail `Results show up here when the scan finishes.`), no matches (`No matches`, detail `Check the spelling, or type a folder path such as D:\Projects\ to look inside it.`), and the notice (split at the first `". "`: title before, detail after). The compact bar keeps its one-line texts. The notice texts at ~291 and ~296 end with `Pick another shortcut in Options, Hotkey.` instead of the settings.json instruction.
- [ ] **Step 2:** Build, run with the snapshot, type `qzxv`; expect the two-line No matches.
- [ ] **Step 3:** Commit `Explain the empty and indexing states in two lines`.

### Task 4: Options: content panel, grouped rows, focus ring

**Files:** Modify `src/Glide.App/Ui/SettingsWindow.cs` (`Paint` ~1010, `CreateBrushes` ~225, `HandleMessage` WM_COMMAND ~355 and WM_CTLCOLOREDIT ~362, `CreateEdit` ~1214, `TextFrame` ~1555, `Layout` ~1577).

**Interfaces:** `CreateEdit` returns the edit's `IntPtr`; new field `IntPtr _focusedEdit`; new control `Group` (rounded Border fill with a Raised interior and 1 px Border dividers between member rows); `Layout` collects consecutive `Check`, `Radio` and `Text` rows into one `Group`, indenting them by `Scale(16)`; any other `Layout` call closes the group.

- [ ] **Step 1:** Sidebar fills with Background; the content area (right of the sidebar, below the title bar, above the footer rule) fills with Surface, rounded top-left (radius 10), with a 1 px Border edge on its top and left. Field boxes and edit controls use Background (TextFrame fill and the WM_CTLCOLOREDIT brush and `SetBkColor`). `EN_SETFOCUS` (0x0100) and `EN_KILLFOCUS` (0x0200) set or clear `_focusedEdit` and invalidate; a `TextFrame` whose edit is `_focusedEdit` draws a 2 px Accent ring around its box.
- [ ] **Step 2:** Build, run, open Options; check General, Appearance, Web Search, Commands, Integration in dark and light (Review Focus 4 and 5): panels drawn, checkboxes and radios still toggle, edit boxes sit inside their frames, clicking Program shows the ring.
- [ ] **Step 3:** Commit `Group Options rows into panels and show which field has focus`.

### Task 5: Verify, measure, publish

- [ ] **Step 1:** `dotnet test tests/Glide.Core.Tests -c Release`; expect all pass.
- [ ] **Step 2:** Publish, UI smoke test on the published exe; expect 6/6 and working set within 1 MB of 66.8 MB.
- [ ] **Step 3:** Capture the new search window and Options next to the Page 1 frames for the owner; relaunch the owner's launcher; report the exe path and build time.
