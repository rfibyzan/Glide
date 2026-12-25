# UI stage 1: keyboard, contrast, scaling and three transitions

Approved 2026-12-24.

## Intent

A review of the search window, the bars and the Options window found that Options cannot be used without a mouse, that lists hide rows without a sign, that some text and lines are too faint, and that the window can be larger than the screen. This stage fixes every finding of that review except screen reader support, and adds three small movements. Both versions of Glide get the same.

## Goals

- Everything in Options can be done with the keyboard, and one can see where the keyboard is.
- Text has a contrast of 4.5:1 or more, lines and signs that mean something 3:1 or more, in both themes and with all eight accents.
- Nothing is cut off at 100% to 300% scaling, and both windows follow a change of scaling or screen.
- Copying says that it copied.

## Non-goals and anti-goals

- No names and roles for screen readers. That is stage 2.
- No Direct2D, blur, shadows of our own or 3D, and so no scaling or blurring of anything that moves.
- Opening the search window, typing and moving between rows stay instant.
- Anti-goals: work added to a keystroke in the search line, a timer that runs while nothing moves, more memory at rest.

## Approaches

- **Chosen: draw the states ourselves in the existing painting code.** Each control already draws itself; focus, hover and press are three more states of it.
- Rejected: Windows' own buttons, lists and tabs. They bring keyboard and screen reader support for free, but their dark theme is not documented, they do not take the accent color, and every page would have to be built again.
- Rejected: `IsDialogMessage` for Tab, Enter and Esc. It only knows child windows, and only the text boxes are any.

## Colors

| What | Now | New | Contrast, dark / light |
|---|---|---|---|
| Errors in Options, light theme | F87171, 2.56 | B91C1C | 6.81 / 5.99 on the page |
| "Search files and apps", "Nothing yet. Add one below." | `placeholder`, 2.98 to 3.70 | `dim` | 5.86 / 5.28 |
| Line around text boxes, choices, shortcuts and lists | `border` or none, 1.00 to 1.17 | `dim`, as around check boxes | 5.26 / 4.60 on a panel |
| Line around the control with the keyboard | only text boxes | accent, 2 px | 5.38 / 4.76 at worst |

One rule for a control under the pointer: 5% of the ink color over its own, and 10% while it is held down. A primary button takes 10% and 20%. A list becomes a box like the text boxes, on the background color: on the panel color its chosen row had a contrast of 1.01 in the light theme, and its position mark 2.98.

## Keyboard in Options

| Key | Does |
|---|---|
| Tab, Shift+Tab | Next and previous stop: the pages, the controls from top to bottom, OK, Cancel, Apply, and around |
| Up, Down, Home, End on the pages | Another page. Enter, Space or Right goes into it |
| Ctrl+Tab, Ctrl+Shift+Tab | Next and previous page from anywhere |
| Space | Presses a button, switches a check box, opens a choice, waits for a shortcut |
| Enter | The same on a button, a choice or a shortcut. Elsewhere it is OK; in a box of several lines it is a new line |
| Esc | Stops waiting for a shortcut, otherwise Cancel |
| Arrows | Among the themes, accents, tabs and align buttons, each group being one stop. In a choice they change it |
| Up, Down, Page Up, Page Down, Home, End in a list | Another row |
| Arrows on the picture | Move the window 10 px; with Shift they set its width and rows |

The line that shows the keyboard appears with the first of these keys and goes with a click. Text boxes always show it, as now. Changing a page keeps the keyboard where it was; a button that turns gray keeps it too, so that a second press of Space does not land on the button next to it.

## Lists

The mouse wheel moves a list, and the chosen row comes into view when it changes. A list with more rows than it shows has the same position mark as the search window.

## Size and scaling

- Options uses the scaling of its screen, or the largest at which 800 × 580 fits in the work area.
- The launcher opens as high as it must for its last row to be on screen, and shows fewer rows where not all fit.
- Both take the scaling of the screen they open on, and follow `WM_DPICHANGED`.

## Movement

| What | How |
|---|---|
| The marker of the pages and of the tabs on the Window page | Slides to the new place in 250 ms, `cubic-bezier(0.22, 1, 0.36, 1)`; the page itself changes at once |
| "Copied" | "Enter" at the end of the row goes up 4 px and fades in 150 ms, "Copied" comes from 4 px below in 150 ms, both ease-in-out. Back after 1.5 s |
| A refused shortcut | The field goes 6 px right, 6 px left, 4 px right and back in 80, 80, 60 and 60 ms. Its line has the error color for 3 s and returns in 280 ms |

With "Animation effects" off in Windows nothing slides, fades or shakes. The marker is at its new place, "Copied" is there and goes, and the line of the refused shortcut has the error color.

## Words

- The window is called "Options" everywhere: in the three menus, and as the command "Glide Options", which "settings" still finds.
- The hotkey page says "Ctrl+1…9", which is what works.
- A long path is cut in the middle, so that its last folder stays readable, in the search window as in the bars.

## Testing

- The curves, the fitting of the scaling and the scrolling of a list are in `Glide.Core` and `glide-core`, with unit tests and with the C# answers replayed by the Rust tests.
- Unit tests in Rust press every key on every page, at four scalings.
- The same keys and clicks go to renamed copies of both versions; the pictures and the saved settings must be the same.
- Memory at rest, the time to open and the time for a letter are measured before and after.

## Left to the builder

The steps of the arrow keys on the picture, the texts that name them, where the focus line runs around each control, and the look of a pressed title button.
