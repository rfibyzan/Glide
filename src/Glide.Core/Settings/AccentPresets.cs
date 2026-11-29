namespace Glide.Core.Settings;

/// <summary>An accent color with one value per theme, as 0xRRGGBB.</summary>
public readonly record struct AccentPreset(string Name, string Label, int Dark, int Light);

/// <summary>
/// The accent colors Options offers. Each has a dark-theme and a light-theme
/// value chosen so accent text stays readable (WCAG AA, 4.5:1) on the
/// background, the selected row and its own soft tone, and so text drawn on
/// an accent fill stays readable too. A free color input was ruled out
/// because it cannot keep that promise.
/// </summary>
public static class AccentPresets
{
    public const string Default = "teal";

    public static IReadOnlyList<AccentPreset> All { get; } =
    [
        new("teal", "Teal", 0x2DD4BF, 0x0F766E),
        new("blue", "Blue", 0x60A5FA, 0x1D4ED8),
        new("violet", "Violet", 0xA78BFA, 0x6D28D9),
        new("rose", "Rose", 0xFB7185, 0xBE123C),
        new("orange", "Orange", 0xFB923C, 0x9A3412),
        new("green", "Green", 0x4ADE80, 0x166534),
        new("amber", "Amber", 0xFBBF24, 0x92400E),
        new("graphite", "Graphite", 0xD4D4D8, 0x3F3F46),
    ];

    /// <summary>The preset with this name, ignoring case; teal for anything unknown.</summary>
    public static AccentPreset Find(string? name)
    {
        foreach (AccentPreset preset in All)
        {
            if (string.Equals(preset.Name, name, StringComparison.OrdinalIgnoreCase))
            {
                return preset;
            }
        }

        return All[0];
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

    private static double Luminance(int rgb)
    {
        static double Linear(int channel)
        {
            double c = channel / 255.0;
            return c <= 0.03928 ? c / 12.92 : Math.Pow((c + 0.055) / 1.055, 2.4);
        }

        return (0.2126 * Linear((rgb >> 16) & 0xFF)) + (0.7152 * Linear((rgb >> 8) & 0xFF)) + (0.0722 * Linear(rgb & 0xFF));
    }
}
