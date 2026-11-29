# Accent color presets: design

Approved 2026-11-29.

## Intent

Glide's accent is fixed to teal. The owner wants to pick another accent in Options, Appearance, without giving up readability or performance.

## Goals

- Eight accent presets, chosen in Options, Appearance, applied to the search window, Options, the Explorer and dialog bar, and the fallback tray icon.
- Every preset meets WCAG AA (4.5:1) in both themes for accent text on the background, on the selected row, on AccentSoft, and for text on an accent button.

## Non-goals and anti-goals

- No free color input (hex or picker): it allows unreadable combinations.
- No following the Windows accent color in this change.
- Anti-goal: any cost on the keystroke path, or memory growth beyond a few brushes.

## Approaches

- **Chosen: named presets.** `settings.json` stores `"accent": "teal"`; a table maps each name to a dark and a light value. Unknown names fall back to teal.
- Rejected: storing a hex value. It is a step toward free colors, which were declined.
- Rejected: a dropdown of names. Choosing a color needs the color on screen.

## Presets

| Name | Dark | Light |
|---|---|---|
| teal (default) | #2DD4BF | #0F766E |
| blue | #60A5FA | #1D4ED8 |
| violet | #A78BFA | #6D28D9 |
| rose | #FB7185 | #BE123C |
| orange | #FB923C | #9A3412 |
| green | #4ADE80 | #166534 |
| amber | #FBBF24 | #92400E |
| graphite | #D4D4D8 | #3F3F46 |

Light teal changes from #0D9488 to #0F766E, which failed AA (3.3 to 3.7).

AccentSoft is derived, not tabled: 20% accent over Background in dark, 10% in light.

## UI

Options, Appearance gets an "Accent color" row: eight 24 px swatches, the current one ringed, each with an accessible name, operable by keyboard. Picking one previews immediately, as the theme radio does, and is saved on Apply or OK.

## Testing

- A unit test computes the contrast of every preset in both themes against the pairs above.
- Settings tests: default is teal, unknown names normalize to teal, the value round-trips.
- Before and after: `scripts\measure-memory.ps1` and the UI smoke test.

## Left to the builder

Where the preset table lives (Core, so the contrast test can reach it, is the builder's call), swatch spacing, and the focus ring style, following the existing Options controls.

## Related

The monochrome app logo is a separate piece of work, designed next.
