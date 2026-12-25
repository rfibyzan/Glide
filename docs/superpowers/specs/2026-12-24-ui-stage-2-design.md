# UI stage 2: screen readers

Approved 2026-12-24.

## Intent

Glide paints its windows itself, so a screen reader finds an empty window in them: no search line, no results, no names on the buttons of Options. This stage tells Narrator, NVDA and other readers what is there, through UI Automation, in both versions of Glide alike. Stage 1 made everything reachable with the keyboard; this one makes it heard.

## Goals

- Someone who cannot see the screen can open Glide, type, hear the best result, go through the others, open one, and change every setting.
- Everything on screen that means something has a name, a role and its state. What only an icon or a color says is said in words too.
- While nobody asks, it costs nothing: no library loaded, no work on a keystroke, no memory at rest.

## Non-goals and anti-goals

- Nothing on screen changes, and no key gets another meaning.
- No setting to turn it on. A reader asks, and Glide answers.
- No speech, sounds or braille of our own.
- The high contrast themes of Windows are a matter of their own.
- Anti-goals: a reader that hears everything twice; a resting bar under a dialog that talks while the user is in the dialog.

## Approaches

- **Chosen: UI Automation providers written by hand, over one plain description of each window.** The description is a list of parts with name, role, state and place, worked out from the same state the painting uses. The COM objects hold only a window and the number of a part, and look the rest up. What changed is found by comparing two descriptions, so no code that changes something has to remember to say so.
- Rejected: Microsoft Active Accessibility (`IAccessible`). Smaller, but it has no notifications and no text with a caret, so results and typing could not be heard properly.
- Rejected: Windows' own controls in place of ours. See stage 1.
- Rejected: AccessKit for Rust. It fits, but is a dependency of some size and has no counterpart for C#.

## The search window and the bars

| Part | Role | Name and state |
|---|---|---|
| Window | window | Glide |
| Search line | edit | "Search files and apps"; its text, caret and selection, readable by character and word |
| Settings button, in the launcher only | button | Options |
| The filter in use | text | "Filter: Documents" |
| Message, progress, "No matches" | text | The words on screen |
| List, when there are results | list | Results |
| Each result, also those outside the view | list item | The name, "folder" if it is one, then the second line: "work, folder, Recent, C:\". Its place, such as 3 of 12, and whether it is chosen |
| The answer to a sum | list item | The answer, "Enter to copy" |
| The strip with the keys | text | The keys |

What a reader hears:

- When the window opens: the search line, then the first result.
- While typing: the first result and how many there are, once the search is done. The keyboard stays in the search line.
- Up, Down, Page Up, Page Down, Ctrl+Home, Ctrl+End: the row, as in any list. For the reader the focus is on that row until the next change of the text or its caret, which is how web browsers treat a search field with suggestions.
- "Copied" with the name of the row, a new filter, a message, "No matches".
- A resting bar says nothing. It can be found and read, no more.

## Options

| Part | Role | Name and state |
|---|---|---|
| Window | window | Glide Options |
| The pages | tab with tab items | Pages |
| A page | group | Its title. Notes that belong to all of it are its description |
| A section | group in the page | Its heading. Its notes are its description, and also text in it |
| Check box | check box | On or off |
| Themes, accents | radio buttons | "Dark"; "Blue". Which one is chosen, 2 of 8 |
| Choice | combo box | Its label and what is chosen |
| Shortcut | button | "Show Glide, Alt+Space" |
| Text box | Windows' own | Its label |
| List | list with items | The cells of a row with commas between them |
| Align buttons, "Under the dialog" | buttons that are on or off | "Align left" |
| The picture of the window | image | "Search window, 50% across, 20% down, width auto, 9 rows" |
| Tabs on the Window page | tab with tab items | Windows |
| Buttons, minimize and close | button | What is on them; "Minimize", "Close" |
| What happened after Apply | text | The words on screen |

What a reader hears besides the control with the keyboard: a check box that switches, a choice that changes, the shortcut that was recorded, "Press the new shortcut", what Apply did, the new place in the picture after a key or an align button, and the row that is chosen after Add, Remove, Move up and Move down.

A reader can press buttons, switch, choose and open choices itself, and move the keyboard to a control.

## What it may cost

- Windows asks a window for its provider with `WM_GETOBJECT`. Until that happens there is one test of a flag per message and nothing else. `uiautomationcore.dll` is loaded with the first question; the Rust version links it with delay loading, because it would take 1.1 MB otherwise.
- After that, changes are looked for once per batch of messages, from a message Glide posts to itself, so that typing goes on first.
- Memory at rest, the time to open and the time for a letter are measured without a client and with one.

## Testing

- What a description looks like, what counts as a change, and the steps through a text are plain data and functions. The two latter are in `Glide.Core` and `glide-core` with unit tests, and the steps through a text are replayed from C# answers.
- Rust tests read the description of every page and of the search window in all its states: every control that can have the keyboard is a part with a name, and no two parts have the same number.
- A Rust test asks a real window through UI Automation, as a reader would.
- A client prints the tree of the renamed copies of both versions on every page and in every state of the search window, and the events after the same keys. Both must be the same.
- Not part of it: a person who uses a screen reader every day. That is said in `PROGRESS.md` until it has happened.

## Left to the builder

The numbers of the parts, the exact words where the table gives an example, which kind of notification each message is, and how the description is kept between two questions.
