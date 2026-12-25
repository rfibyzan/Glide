# Glass: design

The user asked on 2026-12-25 whether the theme can look like glass, "tetapi tetap ringan" (but still
light), and said yes to building it in Rust after seeing pictures and numbers of a prototype.

## What it is

What is behind the search window, and behind the bars in Explorer and in file dialogs, shows through
them, blurred. Text, signs and icons stay solid. Options stays solid: its text boxes are Windows'
own, which cannot be seen through.

## Goals

- On from the start, with a switch in Options, Appearance. `settings.json` gets `"glass"`.
- Everything stays readable over any background: at least 4.5:1 for small text over a white, a black
  and a busy one.
- Icons look as they do on a solid window, in light and in dark.
- Memory stays the same within 0.2 MB, opening the window takes as long as before, and a step in the
  list takes less than half a millisecond more.
- Where Windows has no glass, the window is as solid as it was, to the pixel: before Windows 11 22H2,
  with "Transparency effects" off, or in a high contrast theme.

Not goals: glass in Options, a slider for how clear it is, effects of our own such as shine or
refraction. The theme stays black, white and grey, but the color of what is behind does show
through; the user knows that and agreed.

## Approaches

1. **Windows blurs, Glide only says how clear each pixel is.** Chosen. DWM has the blur anyway, and
   everything goes on being painted with GDI.
2. `UpdateLayeredWindow` with a blur of our own: a copy of the screen, a blur per picture, and
   nothing moves behind it. More work for the processor and a worse look.
3. Direct2D and DirectComposition: 10 MB or more for a window that is hidden most of the time.

## How

- `DWMWA_SYSTEMBACKDROP_TYPE` asks for the acrylic of menus, and the frame of the window is extended
  over all of it. Windows only blurs behind an active window with a frame, so the window gets
  `WS_CAPTION`, hides that frame (`WM_NCCALCSIZE`), and always calls itself active
  (`WM_NCACTIVATE`). Opening and closing stay without the movement Windows has for such windows.
- The window is painted out of sight as before. On its way to the screen, 32 rows at a time, each
  pixel gets an alpha: the further it is from the color of the surface, the more solid it is. The
  surface itself keeps 65% of its color in dark and 50% in light, and small text is a little
  further from it than on a solid window. With 60% and the usual greys, small text on the chosen
  row had 3.8:1 in dark over white, and 4.4:1 in light over black.
- Icons are drawn on these rows afterwards, with their own alpha. Otherwise what is white in them
  would be as clear as the white surface.
- Settings, Windows' own switch and a change of theme are all looked at in `apply_theme`.

## Tests

- Laid over the color of the surface, a glass window is the solid one, for every state the present
  tests go through.
- An icon is as solid as its own alpha says, with and without an alpha channel.
- A bar one line high keeps its height with the frame.
- On the screen, by hand and with pictures: both themes, the window and the bars, over white, black,
  text and a photo; then speed, memory and the use of the graphics card, solid and glass.
