namespace Glide.Core.Settings;

/// <summary>
/// Where Glide's three windows open and how big they are: the launcher from
/// the shortcut, the bar inside Explorer, and the bar at Open/Save dialogs.
/// Sizes are pixels at 100% scaling; the window scales them.
/// </summary>
public sealed class WindowLayoutSettings
{
    public const int DefaultLauncherWidth = 680;
    public const int MinLauncherWidth = 480;
    public const int MinBarWidth = 300;
    public const int MaxWidth = 1600;
    public const int MinRows = 3;
    public const int MaxRows = 9;

    public WindowPlacement Launcher { get; set; } = new();

    public WindowPlacement ExplorerBar { get; set; } = new();

    public WindowPlacement DialogBar { get; set; } = new();
}

public sealed class WindowPlacement
{
    /// <summary>
    /// False keeps Glide's own spot: the launcher a fifth of the way down the
    /// screen, the Explorer bar in the window's bottom-right corner, the
    /// dialog bar under the dialog a quarter of the way across.
    /// </summary>
    public bool Custom { get; set; }

    /// <summary>
    /// The custom spot as shares of the room around the window: 0 is against
    /// the left (top) edge, 0.5 centered, 1 against the right (bottom) edge.
    /// The room is the screen for the launcher and the owner window for the
    /// bars, so the spot survives another resolution or window size.
    /// </summary>
    public double X { get; set; } = 0.5;

    public double Y { get; set; } = 0.5;

    /// <summary>Width at 100% scaling; 0 is the default (the bars then size to their window).</summary>
    public int Width { get; set; }

    /// <summary>Most rows a bar lists at once; 0 fits them to the room. The launcher uses MaxResults.</summary>
    public int Rows { get; set; }

    /// <summary>Dialog bar only: inside the dialog over its file list, instead of under it.</summary>
    public bool Inside { get; set; }
}

/// <summary>A screen rectangle; Right and Bottom are exclusive.</summary>
public readonly record struct Box(int Left, int Top, int Right, int Bottom)
{
    public int Width => Right - Left;

    public int Height => Bottom - Top;

    public Box Inset(int left, int top, int right, int bottom) =>
        new(Left + left, Top + top, Right - right, Bottom - bottom);

    public static Box At(int left, int top, int width, int height) =>
        new(left, top, left + width, top + height);
}

/// <summary>
/// The placement arithmetic, shared by the windows and by the picture on the
/// Options page, and kept apart from both so it can be tested. Every box is
/// the window at its tallest (all its rows), so a spot does not change with
/// the number of results.
/// </summary>
public static class WindowGeometry
{
    /// <summary>A window of the given size at shares <paramref name="x"/>, <paramref name="y"/> of the room.</summary>
    public static Box Place(Box room, int width, int height, double x, double y)
    {
        int left = room.Left + (int)Math.Round(x * (room.Width - width));
        int top = room.Top + (int)Math.Round(y * (room.Height - height));
        return Box.At(left, top, width, height);
    }

    /// <summary>The shares of the room that put the window where it is: the inverse of <see cref="Place"/>.</summary>
    public static (double X, double Y) Capture(Box room, Box window)
    {
        double x = room.Width == window.Width ? 0.5 : (window.Left - room.Left) / (double)(room.Width - window.Width);
        double y = room.Height == window.Height ? 0.5 : (window.Top - room.Top) / (double)(room.Height - window.Height);
        return (Math.Clamp(x, 0, 1), Math.Clamp(y, 0, 1));
    }

    /// <summary>
    /// The launcher on the screen's work area: a fifth of the way down, or as
    /// high as it must be for its last row to be on screen.
    /// </summary>
    public static Box Launcher(Box work, WindowPlacement placement, int width, int height) =>
        placement.Custom
            ? Place(work, width, height, placement.X, placement.Y)
            : Box.At(work.Left + ((work.Width - width) / 2), ClampTop(work, work.Top + (work.Height / 5), height), width, height);

    /// <summary>
    /// The scaling, in dots per inch, for a window that must be seen whole:
    /// that of its screen, or the largest at which it fits.
    /// </summary>
    public static int FitDpi(Box work, int width, int height, int dpi) =>
        Math.Min(dpi, Math.Min(work.Width * 96 / width, work.Height * 96 / height));

    /// <summary>A bar inside its window's <paramref name="room"/>; bottom right unless placed.</summary>
    public static Box Inside(Box room, WindowPlacement placement, int width, int height) =>
        placement.Custom
            ? Place(room, width, height, placement.X, placement.Y)
            : Place(room, width, height, 1, 1);

    /// <summary>
    /// Whether a bar inside a window keeps its search line at the bottom, with
    /// the rows growing upward: in the lower half, as in the default corner.
    /// </summary>
    public static bool InputAtBottom(WindowPlacement placement) => !placement.Custom || placement.Y >= 0.5;

    /// <summary>The dialog bar under the dialog, <paramref name="gap"/> below its bottom edge.</summary>
    public static Box Below(Box owner, WindowPlacement placement, int width, int height, int gap)
    {
        int left = placement.Custom
            ? owner.Left + (int)Math.Round(placement.X * (owner.Width - width))
            : owner.Left + (owner.Width / 4);
        return Box.At(left, owner.Bottom + gap, width, height);
    }

    /// <summary>How many rows fit a room, after the window's fixed part, within the list's range.</summary>
    public static int FitRows(int roomHeight, int fixedHeight, int rowHeight, int min, int max) =>
        Math.Clamp((roomHeight - fixedHeight) / Math.Max(1, rowHeight), min, max);

    /// <summary>The whole width on screen.</summary>
    public static int ClampX(Box work, int x, int width) =>
        Math.Clamp(x, work.Left, Math.Max(work.Left, work.Right - width));

    /// <summary>A top edge low enough that <paramref name="visible"/> pixels below it stay on screen.</summary>
    public static int ClampTop(Box work, int top, int visible) =>
        Math.Clamp(top, work.Top, Math.Max(work.Top, work.Bottom - visible));

    /// <summary>A bottom edge high enough that <paramref name="visible"/> pixels above it stay on screen.</summary>
    public static int ClampBottom(Box work, int bottom, int visible) =>
        Math.Clamp(bottom, Math.Min(work.Bottom, work.Top + visible), work.Bottom);
}
