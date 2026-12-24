using Glide.Core.Settings;

namespace Glide.App.Ui;

/// <summary>What the pointer does with something.</summary>
internal enum Touch
{
    None,
    Hovered,
    Pressed,
}

/// <summary>
/// The two color sets every Glide window paints with, as 0xRRGGBB. Dark is
/// near-black rather than grey, the way Windows 11's own dark surfaces are;
/// elevation is shown by small steps in lightness, not by borders. The
/// accent comes from the preset picked in Options; <see cref="Dark"/> and
/// <see cref="Light"/> carry the default teal.
/// </summary>
/// <param name="Border">Divides, and says nothing: it is hard to see. The line around a field is <paramref name="Dim"/>.</param>
/// <param name="Placeholder">For signs, and for what cannot be used. Too faint for text.</param>
internal readonly record struct Palette(
    bool IsDark,
    int Background,
    int Surface,
    int Raised,
    int Selection,
    int Border,
    int Ink,
    int Dim,
    int Placeholder,
    int Warning,
    int Accent,
    int AccentSoft,
    int OnAccent)
{
    public static Palette Dark { get; } = new(
        IsDark: true,
        Background: 0x0C0C0E,
        Surface: 0x111114,
        Raised: 0x19191D,
        Selection: 0x1E1E23,
        Border: 0x26262C,
        Ink: 0xF2F2F4,
        Dim: 0x8C8C95,
        Placeholder: 0x6B6B73,
        Warning: 0xF87171,
        Accent: 0x2DD4BF,
        AccentSoft: 0x123A36,
        OnAccent: 0x0C0C0E);

    public static Palette Light { get; } = new(
        IsDark: false,
        Background: 0xFFFFFF,
        Surface: 0xF6F6F8,
        Raised: 0xEFEFF2,
        Selection: 0xEDF1F5,
        Border: 0xE2E2E6,
        Ink: 0x141416,
        Dim: 0x6B6B73,
        Placeholder: 0x8A8A92,
        Warning: 0xB91C1C,
        Accent: 0x0F766E,
        AccentSoft: 0xD5F2EE,
        OnAccent: 0xFFFFFF);

    /// <summary>
    /// The theme's palette with the preset's accent. The soft tone is the
    /// accent laid over the background (20% in dark, 10% in light), which the
    /// preset contrast test checks accent text against.
    /// </summary>
    public static Palette For(bool dark, string? accent)
    {
        Palette basis = dark ? Dark : Light;
        AccentPreset preset = AccentPresets.Find(accent);
        int value = dark ? preset.Dark : preset.Light;

        return basis with
        {
            Accent = value,
            AccentSoft = AccentPresets.Mix(value, basis.Background, dark ? 0.2 : 0.1),
        };
    }

    /// <summary>
    /// A color with ink laid thinly over it while the pointer is there, and more
    /// of it while the button is down. The accent takes more before it shows.
    /// Text on it is in ink: a fainter one would be too close to it.
    /// </summary>
    public int Shaded(int color, Touch touch)
    {
        if (touch == Touch.None)
        {
            return color;
        }

        double share = touch == Touch.Pressed ? 0.1 : 0.05;
        return AccentPresets.Mix(Ink, color, color == Accent ? 2 * share : share);
    }

    /// <summary>0xRRGGBB to a GDI COLORREF (0x00BBGGRR).</summary>
    public static int ToColorRef(int rgb) => ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF);
}
