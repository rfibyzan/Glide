# A theme in black, white and grey

Approved 2026-12-25. Takes the place of `2026-11-29-accent-color-design.md`.

## Intent

The user does not like the colors of Glide: no accent, only black and white, with grey allowed, in light and dark mode. The look is to be more modern and stay as light as it is. The icons of files, folders and programs come from Windows and keep their own colors.

## Goals

- Everything Glide draws itself is black, white or grey. Both versions have the same values.
- What only a color said is said by weight, shape, a sign or words.
- Text has a contrast of 4.5:1 or more, signs, lines of fields and the focus 3:1.
- Opening, typing and memory cost what they cost now; a step in the list costs less.

## Non-goals and anti-goals

- No other movement than there is. The search window stays instant.
- No accent to choose, and no second set of greys.
- Not grey icons, not a glass effect, no Direct2D, GDI+ or gradients.
- Anti-goal: a grey blur in which the selected row, the main button or an error cannot be told apart.

## Approaches

- **Chosen: the selected row in light grey, with a short black (white) mark at its left.** Calm, colored icons stay clear on it, and nothing flashes when the arrow keys are held down.
- Not chosen: the selected row inverted, white on black. Stronger, but a black bar jumps through the list with every step.
- Rejected earlier: blue as in Windows 11, violet, and warm orange. The user wants no color.

## Colors

One byte per color, used for red, green and blue alike.

| Role | Light | Dark | For |
|---|---|---|---|
| background | FF | 0F | the search window |
| foot | FA | 0B | the strip with the keys |
| page | FA | 14 | the page of Options |
| side | F4 | 0B | the frame and page list of Options |
| card, card_line | FF, E4 | 1D, 2D | groups of rows, lists |
| button | FF | 27 | buttons |
| field | FF | 10 | text boxes, choices, check boxes |
| key | FF | 1F | key caps |
| tab, track | FF, EE | 2C, 0B | the chosen tab, what it moves in |
| line | D4 | 3B | around buttons, fields, key caps, the tab |
| selection | F0 | 27 | the chosen row |
| side_selection | E6 | 25 | the chosen page |
| lit | DC | 48 | selected text, the filter, a button that is on |
| border | EB | 24 | lines between things; says nothing |
| edge | CC | 3C | the edge of the window |
| ink, on_ink | 11, FF | FA, 0B | text, signs, focus, solid fills; what stands on a solid fill |
| dim | 5F | A8 | faint text |
| placeholder | 8A | 80 | the foot of a field, scroll marks, what cannot be used; too faint for text |

Under the pointer a color gets 5% ink, pressed 10%. A solid fill gets 10% and 20% of `on_ink` instead.

## What takes the place of color

| Before | Now |
|---|---|
| matching letters in the accent | semibold, in names of normal weight |
| signs of commands, web and sums in the accent | white (black) on a solid black (white) tile; in the bars in ink |
| red text of an error | a circle with an exclamation mark, and semibold text |
| red line around a refused shortcut | the line turns to ink; it shakes as before |
| red close button | solid ink |
| accent of buttons, check marks, focus, caret | ink |
| pink guides and blue, yellow and red shapes in the picture on the Window page | greys |

## Shape

- Round corners with smooth edges: the middle filled as before, the four corners blended with `GdiAlphaBlend` from one small cached picture.
- File icons at 32 px without a tile in the search window; the bars keep 16 px.
- The strip shows keys as key caps, as the chosen row does.
- White cards on a light grey page. Buttons with a thin line, fields with a stronger one at the foot.
- Letters keep ClearType, without which they turn pale in light mode. Signs are smoothed in grey: ClearType gives small ones a color that can be seen. Dark ones are drawn twice, or they would be pale.

## Settings

`accent` goes away in both versions. One that is in `settings.json` is ignored, and gone after the next save.

## What stays in color

Icons from Windows; the edges of letters, enlarged, because of ClearType; text selected in a text box of Options, which Windows draws.

## Left to the builder

Only the rows that change are painted when the selection moves. A test has to show that this gives the same picture as painting everything.
