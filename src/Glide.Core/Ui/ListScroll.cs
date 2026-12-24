namespace Glide.Core.Ui;

/// <summary>Which rows of a list are in view, for lists that are longer than the room they have.</summary>
public static class ListScroll
{
    /// <summary>The first row in view for the row <paramref name="at"/> to be there, moving as little as possible.</summary>
    public static int Reveal(int first, int at, int visible) => Math.Max(Math.Min(first, at), at + 1 - visible);

    /// <summary>The first row in view after moving by some rows. The last row does not leave the bottom.</summary>
    public static int Scroll(int first, int by, int visible, int count) =>
        Math.Clamp(first + by, 0, Math.Max(0, count - visible));

    /// <summary>
    /// The mark that shows which part of a list is in view: how far down the
    /// track it is, and its height. None when every row is in view.
    /// </summary>
    public static (int Offset, int Height)? Thumb(int track, int least, int first, int visible, int count)
    {
        if (count <= visible)
        {
            return null;
        }

        int height = Math.Max(least, (int)((long)track * visible / count));
        int last = count - visible;
        return ((int)((long)Math.Min(first, last) * (track - height) / last), height);
    }
}
