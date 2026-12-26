# Findr: a new name and logo

On 2026-12-26 the user asked for another logo and for another name than Glide, and chose **Findr**.
They rename the repository themselves. For the logo they first thought of a four-pointed star, then
chose the words find, instant and lightweight, and from the pictures drawn for these the slanted F.

## Goals

- Everything a person can see says Findr: windows, menus, texts, the program file, the service, the
  folders, the repository's texts.
- The user's settings, history and bookmarks come along, and there is a way back.
- The logo is black, white and grey like the theme, and can be told apart at 16 pixels.
- Speed and memory stay as they are.

Not goals: other behavior, another look of the windows, a new icon for file types.

## The logo

Three slanted rows, each shorter than the one above, make the letter F. They are also a list of
results that is moving fast. White on a dark plate with rounded corners and a thin grey edge, so that
it shows on a dark taskbar too.

- The rows sit on whole pixels in small sizes, each size with its own heights, so they stay sharp.
- The program: 16, 20, 24, 32, 40, 48, 64 and 256. The tray: 16, 20, 24 and 32 without the plate,
  dark on a light taskbar and white on a dark one.
- Greys only: plate `#1C1C1C`, edge `#3A3A3A`, letter `#F2F2F2`; `#141414` on a light taskbar. The
  old plate had a touch of blue, which the tests had to allow.
- The script that draws them goes into `scripts/`, so that the files can be made again.

## The name

| What | Now | Then |
|---|---|---|
| Program | `glide-rs.exe` | `findr.exe` |
| Texts, window titles, tray, file properties | Glide | Findr |
| Service | `GlideIndex`, "Glide Index" | `FindrIndex`, "Findr Index" |
| Folders in AppData, LocalAppData, ProgramData | `Glide` | `Findr` |
| Start with Windows, single instance, window classes | `Glide…` | `Findr…` |
| Crates | `glide-rs`, `glide-core`, `glide-launcher`, `glide-service` | `findr`, `findr-core`, … |

Stays as it is: the marks inside index files (`GLIDX002`, `glide-delta 2`), which nobody sees and
which the comparison files in `rust/parity` contain; and what was written about the past in
`PROGRESS.md`, in older designs and plans, and in the README's list of versions up to 0.8.0.

## Approaches to the old data

1. **Copy it once, by hand, on the user's PC.** Chosen. No release was ever published, only a draft,
   so no one else is known to have data under the old name.
2. The program looks for the old folders itself. It would carry code for one machine for good.
3. Change only the texts and keep the folders and the service. Less work, but two names forever.

## The change on the PC

In this order, so that Glide works until Findr does:

1. Copy `settings.json`, `history.json` and `bookmarks.json` to `%APPDATA%\Findr`.
2. Install `FindrIndex` from `artifacts\service\findr.exe` (elevated) and wait for both volumes.
3. Close Glide, start Findr, check the shortcut, a search, the settings and the tray.
4. Have Findr start with Windows instead of Glide; the Start Menu gets Findr instead of Glide.
5. Stop and remove the service `GlideIndex` (elevated).

The old folders and programs stay until the user says that they can go. The folder of the repository
on the disk keeps its name: the service and the start with Windows point into it.

## The release

The number becomes 0.9.0. The draft of 0.8.0 has the old name and logo, so it is not published. The
tag `v0.8.0` stays, as `v0.7.0` did.

## Tests

- No text of any page, menu, command or window says Glide.
- No pixel of Options has a color, the logo now included.
- The program carries the icon in all eight sizes, and its properties say Findr.
- The present tests, the smoke test of the service and the comparison files pass.
- Speed and memory before and after, with the same index.
