namespace Glide.Core.Ui;

/// <summary>What the pointer does with something.</summary>
public enum Touch
{
    None,
    Hovered,
    Pressed,
}

/// <summary>
/// The colors every Glide window is drawn in, as 0xRRGGBB: black, white and
/// grey only. What has a meaning is told by weight, shape, a sign or words,
/// never by a color.
/// </summary>
/// <param name="Background">The search window.</param>
/// <param name="Foot">The strip with the keys.</param>
/// <param name="Page">The page of Options.</param>
/// <param name="Side">The frame of Options with the list of pages.</param>
/// <param name="Card">A group of rows or a list.</param>
/// <param name="CardLine">The line around a card.</param>
/// <param name="Tab">The chosen tab.</param>
/// <param name="Track">What the tab moves in.</param>
/// <param name="Line">Around buttons, fields, key caps and the chosen tab.</param>
/// <param name="Selection">The chosen row.</param>
/// <param name="SideSelection">The chosen page.</param>
/// <param name="Lit">Selected text, the filter in use, a button that is on.</param>
/// <param name="Border">Divides, and says nothing: it is hard to see.</param>
/// <param name="Edge">The edge of the window.</param>
/// <param name="Ink">Text, signs, the focus and solid fills.</param>
/// <param name="OnInk">What stands on a solid fill.</param>
/// <param name="Placeholder">The foot of a field, the mark of a long list, and what cannot be used. Too faint for text.</param>
public sealed record Palette(
    bool IsDark,
    int Background,
    int Foot,
    int Page,
    int Side,
    int Card,
    int CardLine,
    int Button,
    int Field,
    int Key,
    int Tab,
    int Track,
    int Line,
    int Selection,
    int SideSelection,
    int Lit,
    int Border,
    int Edge,
    int Ink,
    int OnInk,
    int Dim,
    int Placeholder)
{
    private static readonly Palette Dark = new(
        IsDark: true,
        Background: Grey(0x0F),
        Foot: Grey(0x0B),
        Page: Grey(0x14),
        Side: Grey(0x0B),
        Card: Grey(0x1D),
        CardLine: Grey(0x2D),
        Button: Grey(0x27),
        Field: Grey(0x10),
        Key: Grey(0x1F),
        Tab: Grey(0x2C),
        Track: Grey(0x0B),
        Line: Grey(0x3B),
        Selection: Grey(0x27),
        SideSelection: Grey(0x25),
        Lit: Grey(0x48),
        Border: Grey(0x24),
        Edge: Grey(0x3C),
        Ink: Grey(0xFA),
        OnInk: Grey(0x0B),
        Dim: Grey(0xA8),
        Placeholder: Grey(0x80));

    private static readonly Palette Light = new(
        IsDark: false,
        Background: Grey(0xFF),
        Foot: Grey(0xFA),
        Page: Grey(0xFA),
        Side: Grey(0xF4),
        Card: Grey(0xFF),
        CardLine: Grey(0xE4),
        Button: Grey(0xFF),
        Field: Grey(0xFF),
        Key: Grey(0xFF),
        Tab: Grey(0xFF),
        Track: Grey(0xEE),
        Line: Grey(0xD4),
        Selection: Grey(0xF0),
        SideSelection: Grey(0xE6),
        Lit: Grey(0xDC),
        Border: Grey(0xEB),
        Edge: Grey(0xCC),
        Ink: Grey(0x11),
        OnInk: Grey(0xFF),
        Dim: Grey(0x5F),
        Placeholder: Grey(0x8A));

    public static Palette Of(bool dark) => dark ? Dark : Light;

    /// <summary>Every color, in the order above.</summary>
    public IReadOnlyList<int> All =>
        [Background, Foot, Page, Side, Card, CardLine, Button, Field, Key, Tab, Track,
         Line, Selection, SideSelection, Lit, Border, Edge, Ink, OnInk, Dim, Placeholder];

    /// <summary>
    /// A color with ink laid thinly over it while the pointer is there, and more
    /// of it while the button is down. A solid fill gets twice as much of what
    /// stands on it. Text on it is in ink: a fainter one would be too close to it.
    /// </summary>
    public int Shaded(int color, Touch touch)
    {
        if (touch == Touch.None)
        {
            return color;
        }

        double share = touch == Touch.Pressed ? 0.1 : 0.05;
        return color == Ink ? Mix(OnInk, color, 2 * share) : Mix(Ink, color, share);
    }

    /// <summary><paramref name="over"/> laid over <paramref name="under"/> at <paramref name="amount"/> opacity.</summary>
    public static int Mix(int over, int under, double amount)
    {
        int Channel(int shift)
        {
            int a = (over >> shift) & 0xFF;
            int b = (under >> shift) & 0xFF;
            return (int)Math.Round((a * amount) + (b * (1 - amount)));
        }

        return (Channel(16) << 16) | (Channel(8) << 8) | Channel(0);
    }

    /// <summary>The WCAG contrast ratio between two colors, from 1 to 21.</summary>
    public static double Contrast(int a, int b)
    {
        double la = Luminance(a);
        double lb = Luminance(b);
        return (Math.Max(la, lb) + 0.05) / (Math.Min(la, lb) + 0.05);
    }

    /// <summary>0xRRGGBB to a GDI COLORREF (0x00BBGGRR).</summary>
    public static int ToColorRef(int rgb) => ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF);

    private static int Grey(int light) => light * 0x010101;

    private static double Luminance(int rgb)
    {
        static double Linear(int channel)
        {
            double c = channel / 255.0;
            return c <= 0.04045 ? c / 12.92 : Math.Pow((c + 0.055) / 1.055, 2.4);
        }

        return (0.2126 * Linear((rgb >> 16) & 0xFF)) + (0.7152 * Linear((rgb >> 8) & 0xFF)) + (0.0722 * Linear(rgb & 0xFF));
    }
}
