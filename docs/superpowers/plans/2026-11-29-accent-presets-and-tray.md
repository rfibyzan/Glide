# Accent presets, readable hints, monochrome tray: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the user pick one of eight accent presets in Options, Appearance; draw the `Ctrl+N` hints in the readable Dim color; show a monochrome tray icon that follows the taskbar theme.

**Architecture:** The preset table and the contrast math live in Glide.Core (`AccentPresets`) so a unit test can check every preset. `Palette.For(dark, accent)` in Glide.App builds a palette from the preset, deriving AccentSoft. The tray icon loads embedded PNGs and swaps them when Windows reports a settings change.

**Tech Stack:** C# 12, .NET 8 Native AOT, raw Win32 GDI, xUnit.

**Spec:** `docs/superpowers/specs/2026-11-29-accent-color-design.md`

## Global Constraints

- Presets, exact values (dark / light): teal #2DD4BF / #0F766E, blue #60A5FA / #1D4ED8, violet #A78BFA / #6D28D9, rose #FB7185 / #BE123C, orange #FB923C / #9A3412, green #4ADE80 / #166534, amber #FBBF24 / #92400E, graphite #D4D4D8 / #3F3F46.
- Default and fallback preset: `teal`. Setting key: `accent`, a lower-case preset name.
- AccentSoft = accent mixed over Background: 20% in dark, 10% in light.
- WCAG AA 4.5:1 for: accent on Background, accent on Selection, accent on AccentSoft, on-accent text on accent. On-accent text is Background (#0C0C0E) in dark and #FFFFFF in light.
- Plain GDI only; no Direct2D, GDI+, gradients or blur. No new work on the keystroke path.
- No em dash in any user-visible text.

## Review Focus

1. A hand-edited `"accent": "Blue"` or `"accent": null` in settings.json: expect blue for the first, teal for the second, never a crash. Test in Task 1.
2. Light theme with any preset: the OK button text and the checkbox tick must stay readable (they are hard-coded to the dark background color today). Covered by Task 2's on-accent change and Task 1's contrast test.
3. Switching Windows between light and dark taskbar while Glide runs: the tray glyph must flip without a restart. Checked by hand in Task 4.
4. Cancel in Options after previewing another accent: the search window keeps the saved accent. Checked by hand in Task 3.
5. Display scale 125% or 150%: the tray icon must use a 20 or 24 px image, not a blurred 16. Task 4 ships those sizes.

## Out of scope, flagged to the owner

The spec asks for keyboard-operable swatches. Options has no keyboard focus model for any control today (only hotkey recording reads keys). Swatches follow the existing controls (mouse); keyboard support for Options is separate work.

---

### Task 1: Preset table, setting, contrast test (Glide.Core)

**Files:**
- Create: `src/Glide.Core/Settings/AccentPresets.cs`
- Modify: `src/Glide.Core/Settings/AppSettings.cs` (add `Accent`), `src/Glide.Core/Settings/SettingsManager.cs` (`Normalize`, next to the `Theme` switch)
- Test: `tests/Glide.Core.Tests/AccentPresetTests.cs`, `tests/Glide.Core.Tests/SettingsTests.cs`

**Interfaces:**
- Produces:
  - `public readonly record struct AccentPreset(string Name, string Label, int Dark, int Light)` (colors as 0xRRGGBB)
  - `public static class AccentPresets` with `const string Default = "teal"`, `IReadOnlyList<AccentPreset> All` (spec order), `AccentPreset Find(string? name)` (case-insensitive, unknown or null gives teal), `int Mix(int over, int under, double amount)`, `double Contrast(int a, int b)` (WCAG relative-luminance ratio)
  - `AppSettings.Accent` (string, default `"teal"`), normalized to a known lower-case name

- [ ] **Step 1: Write failing tests**

`AccentPresetTests`:
- `EveryPresetMeetsAaInBothThemes`: for each preset, with dark Background 0x0C0C0E, Selection 0x1E1E23, OnAccent 0x0C0C0E and light Background 0xFFFFFF, Selection 0xEDF1F5, OnAccent 0xFFFFFF (values from `src/Glide.App/Ui/Palette.cs`), assert `Contrast >= 4.5` for accent/Background, accent/Selection, OnAccent/accent, accent/`Mix(accent, Background, dark ? 0.2 : 0.1)`.
- `FindIsCaseInsensitiveAndFallsBackToTeal`: `Find("Blue").Name == "blue"`, `Find(null).Name == "teal"`, `Find("magenta").Name == "teal"`.
- `ContrastMatchesKnownPairs`: `Contrast(0x000000, 0xFFFFFF)` is 21 within 0.01; `Contrast(0x0D9488, 0xFFFFFF)` is 3.74 within 0.01.

`SettingsTests`:
- `AccentDefaultsToTealAndNormalizes`: new `AppSettings().Accent == "teal"`; loading `{"accent":"Blue"}` gives `"blue"`; loading `{"accent":null}` and `{"accent":"magenta"}` give `"teal"`; save then load keeps `"violet"`.

- [ ] **Step 2: Run, expect compile failure**

Run: `dotnet test tests/Glide.Core.Tests -c Release --filter "FullyQualifiedName~Accent"`
Expected: build error, `AccentPresets` does not exist.

- [ ] **Step 3: Implement `AccentPresets`, `AppSettings.Accent`, and normalization**

`Normalize` sets `settings.Accent = AccentPresets.Find(settings.Accent).Name`.

- [ ] **Step 4: Run tests, expect all pass**

Run: `dotnet test tests/Glide.Core.Tests -c Release`
Expected: all pass, including the four new tests.

- [ ] **Step 5: Commit** `git commit -m "Add accent presets with a contrast test"`

### Task 2: Palette built from the preset; hints in Dim (Glide.App)

**Files:**
- Modify: `src/Glide.App/Ui/Palette.cs`, `src/Glide.App/Ui/SearchWindow.cs` (`ApplyTheme` at line 154 and its three callers; hint colors at the two `SetColor(dc, _palette.Placeholder)` calls before `DrawTextW(dc, hint, ...)`), `src/Glide.App/Ui/SettingsWindow.cs` (palette at lines 126 and 281; `Palette.Dark.Background` at lines 1293 and 1327), `src/Glide.App/Ui/TrayIcon.cs` (`Palette.Dark.Background` at line 125)

**Interfaces:**
- Consumes: `AccentPresets.Find`, `AccentPresets.Mix` (Task 1)
- Produces: `Palette.For(bool dark, string accent)`; new `Palette.OnAccent` (int); `Palette.Dark` and `Palette.Light` stay as the teal palettes; `SearchWindow.ApplyTheme(string theme, string accent)`

- [ ] **Step 1: Implement**

`For(dark, accent)` starts from `Dark` or `Light`, sets Accent to the preset's dark or light value, AccentSoft to `Mix(accent, Background, dark ? 0.2 : 0.1)`, OnAccent to 0x0C0C0E (dark) or 0xFFFFFF (light). `Light`'s Accent becomes 0x0F766E. Replace the three `Palette.Dark.Background` uses with the palette's `OnAccent`. Hints draw in `_palette.Dim`. Every `ApplyTheme` caller passes `_settings.Accent` (or the new settings' accent).

- [ ] **Step 2: Build**

Run: `dotnet build Glide.sln -c Release`
Expected: 0 warnings, 0 errors.

- [ ] **Step 3: Commit** `git commit -m "Build the palette from the accent preset; draw shortcut hints in Dim"`

### Task 3: Accent swatches in Options, Appearance

**Files:**
- Modify: `src/Glide.App/Ui/SettingsWindow.cs` (`BuildAppearance` at line 523, `Layout`, a new `Swatches` control beside `Choice`)

**Interfaces:**
- Consumes: `AccentPresets.All`, `Palette.For(dark, accent)`, `_draft.Accent`
- Produces: `Layout.Swatches(Func<string> get, Action<string> set)`

- [ ] **Step 1: Implement**

In `BuildAppearance`, after the theme radios: `layout.Section("Accent color")` then `layout.Swatches(() => _draft.Accent, name => { _draft.Accent = name; Retheme(); })`. `Retheme` and the constructor build the palette with `Palette.For(IsDark(_draft.Theme), _draft.Accent)`. The swatch row draws each preset as a 24 px circle (`UiNative.FillRounded`, radius 12) in the current theme's value, 12 px apart; the selected one gets a 2 px Ink ring 3 px outside it; the selected preset's `Label` is drawn to the right of the row in Dim. `Click(x, y)` picks the swatch under the point.

- [ ] **Step 2: Build and check by hand**

Run: `dotnet build Glide.sln -c Release`, run the app, open Options, Appearance.
Expected: picking Blue recolors Options at once; OK saves and the search window turns blue; reopening Options and picking Rose then Cancel leaves the search window blue (Review Focus 4).

- [ ] **Step 3: Commit** `git commit -m "Pick the accent color in Options, Appearance"`

### Task 4: Monochrome tray icon that follows the taskbar

**Files:**
- Create: `src/Glide.App/Ui/Tray/tray-on-light-{16,20,24,32}.png`, `src/Glide.App/Ui/Tray/tray-on-dark-{16,20,24,32}.png` (exported from `docs/design/glide-redesign.figcraft`, Logo page: B glyph, ink #141416 for light taskbars, #F2F2F4 for dark)
- Modify: `src/Glide.App/Glide.App.csproj` (`EmbeddedResource` for `Ui/Tray/*.png`), `src/Glide.App/Ui/TrayIcon.cs`, `src/Glide.App/Ui/SearchWindow.cs` (the `WmSettingChange` case at line 1110)

**Interfaces:**
- Produces: `TrayIcon.RefreshTheme()` (reloads the glyph for the current taskbar theme and sends `NIM_MODIFY` when the icon is shown)

- [ ] **Step 1: Implement**

The taskbar is light when `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize` value `SystemUsesLightTheme` is 1. Pick the smallest shipped size at least `GetSystemMetrics(SM_CXSMICON)`, read the embedded PNG, and make the HICON with `CreateIconFromResourceEx(bytes, size, fIcon: true, 0x00030000, cx, cy, 0)`. If loading fails, keep the existing `CreateGlyphIcon(accent)` fallback. Destroy the old HICON after the swap. `WmSettingChange` calls `_tray?.RefreshTheme()` after `ApplyTheme`.

- [ ] **Step 2: Build and check by hand**

Run: `dotnet build Glide.sln -c Release`, run the app, then switch Windows, Personalization, Colors, "Choose your default Windows mode" between Light and Dark.
Expected: the tray glyph is dark on a light taskbar, white on a dark one, and flips without a restart.

- [ ] **Step 3: Commit** `git commit -m "Show a monochrome tray icon that follows the taskbar theme"`

### Task 5: Verify, measure, publish

- [ ] **Step 1:** `dotnet test tests/Glide.Core.Tests -c Release`; expected all pass.
- [ ] **Step 2:** Publish (`dotnet publish src/Glide.App -c Release -r win-x64`, vswhere on PATH, running launcher stopped first), run the UI smoke test against the published exe; expected 6/6 and a working set within 1 MB of the 66.7 MB baseline.
- [ ] **Step 3:** Relaunch the user's launcher from the published exe and report its path and build time.
