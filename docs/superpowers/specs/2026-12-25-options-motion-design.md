# A check mark that fills in, and a focus line that slides

Approved 2026-12-25. Adds to stage 1 (`2026-12-24-ui-stage-1-design.md`), whose rules for movement stay.

## Intent

The Options window is to feel more modern and stay as light as it is. The search window stays instant.

## Goals

- A box that is checked fills, and its mark is drawn from left to right. One that is cleared goes back faster.
- The line around what has the keyboard slides to the next control instead of jumping.
- Both versions look the same at every moment.

## Non-goals and anti-goals

- The three themes do not get this: choosing one changes every color of the window at once, and a mark that lags behind would look like a fault.
- No movement in the search window or the bars.
- Anti-goals: a timer that runs while nothing moves, a key that waits for a movement, more memory at rest.

## Approaches

- **Chosen: uncover the mark of the icon font from the left.** A check mark goes from left to right, so this looks as if it were drawn. It needs only a clipping area.
- Not chosen: draw the mark as a line that grows. GDI draws no smooth slanted lines, so it would need a drawing of our own, and the mark at rest would no longer be that of Windows.
- Not chosen: only fade the box. Cheaper by a little, but not what was asked for.

## The check mark

| | Time | Curve |
|---|---|---|
| the box fills | 150 ms | smooth out |
| the mark is drawn | 350 ms, from the start | smooth out |
| both go back | 150 ms | smooth out |

"Smooth out" is `cubic-bezier(0.22, 1, 0.36, 1)`, as for the markers. Its outline and its inside go from the colors of an empty box to those of a full one. Clicked again on the way, it turns back from where it is. Another box that is clicked puts the first at its end. The value itself changes at once.

## The focus line

- 150 ms, smooth out. All four edges and the corners go from where the line is on the screen to the new control.
- It slides when a key moved the keyboard while the line was to be seen: with Tab, Shift+Tab, the arrow keys in a group, and when a control went away. The next key makes it turn from where it is.
- It is simply there on the first key, after a click, on a page that was opened just now, and when a screen reader moves the keyboard.
- On the page list it stays with the marker, which slides already.
- A text box has a frame of its own in the same color and width. The line slides to its place, and the frame appears when it arrives.

## Without movement

With "Animation effects" off in Windows both are at their end at once. The full box with its mark and the line around the control say everything without movement.

## Cost

Only the box, or the place the line leaves and the one it comes to, is painted for each picture. Measured before and after: processor time of a check and of a Tab, memory with Options open and at rest, size of the program files.
