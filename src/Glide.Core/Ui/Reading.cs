using Glide.Core.Text;

namespace Glide.Core.Ui;

/// <summary>What a screen reader reads a line of text by.</summary>
public enum TextUnit
{
    Character,

    /// <summary>A run of letters or of signs, with the spaces after it.</summary>
    Word,

    All,
}

/// <summary>Steps through a line of text, the way UI Automation wants them. Never inside a surrogate pair.</summary>
public static class Reading
{
    /// <summary>The unit at a position. At the end of the text there is no character or word.</summary>
    public static (int Start, int End) Around(string text, int at, TextUnit unit)
    {
        if (at >= text.Length)
        {
            return (unit == TextUnit.All ? 0 : text.Length, text.Length);
        }

        int start = at;
        while (!IsEdge(text, start, unit))
        {
            start--;
        }

        return (start, Next(text, start, unit));
    }

    /// <summary>Goes some units on, or back when there are less than none. Returns where that is and how many it were.</summary>
    public static (int At, int Made) Step(string text, int from, TextUnit unit, int count)
    {
        int at = from;
        int made = 0;

        while (made < count && at < text.Length)
        {
            at = Next(text, at, unit);
            made++;
        }

        while (made > count && at > 0)
        {
            at = Previous(text, at, unit);
            made--;
        }

        return (at, made);
    }

    /// <summary>
    /// Moves a range. One with text in it becomes the unit it gets to, and stops
    /// at the last one. An empty one stays empty.
    /// </summary>
    public static (int Start, int End, int Made) Move(string text, int start, int end, TextUnit unit, int count)
    {
        if (count == 0)
        {
            return (start, end, 0);
        }

        if (start == end)
        {
            (int to, int steps) = Step(text, start, unit, count);
            return (to, to, steps);
        }

        (int at, int made) = Step(text, Around(text, start, unit).Start, unit, count);

        if (at == text.Length)
        {
            at = Previous(text, at, unit);
            made--;
        }

        return (at, Next(text, at, unit), made);
    }

    private static int Next(string text, int from, TextUnit unit)
    {
        int at = from + 1;
        while (!IsEdge(text, at, unit))
        {
            at++;
        }

        return at;
    }

    private static int Previous(string text, int from, TextUnit unit)
    {
        int at = from - 1;
        while (!IsEdge(text, at, unit))
        {
            at--;
        }

        return at;
    }

    /// <summary>Whether a unit starts here, or the text ends.</summary>
    private static bool IsEdge(string text, int at, TextUnit unit)
    {
        if (at <= 0 || at >= text.Length)
        {
            return true;
        }

        LineEditor.CharClass kind = LineEditor.Classify(text[at]);

        return unit switch
        {
            TextUnit.Character => !(char.IsLowSurrogate(text[at]) && char.IsHighSurrogate(text[at - 1])),
            TextUnit.Word => kind != LineEditor.CharClass.Space && kind != LineEditor.Classify(text[at - 1]),
            _ => false,
        };
    }
}
