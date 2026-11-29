using Glide.Core.Settings;
using Xunit;

namespace Glide.Core.Tests;

public class AccentPresetTests
{
    // Neutral colors from src/Glide.App/Ui/Palette.cs, plus the text drawn on an accent fill.
    private const int DarkBackground = 0x0C0C0E;
    private const int DarkSelection = 0x1E1E23;
    private const int DarkOnAccent = 0x0C0C0E;
    private const int LightBackground = 0xFFFFFF;
    private const int LightSelection = 0xEDF1F5;
    private const int LightOnAccent = 0xFFFFFF;

    public static TheoryData<string> Names()
    {
        var data = new TheoryData<string>();
        foreach (AccentPreset preset in AccentPresets.All)
        {
            data.Add(preset.Name);
        }

        return data;
    }

    [Theory]
    [MemberData(nameof(Names))]
    public void EveryPresetMeetsAaInBothThemes(string name)
    {
        AccentPreset preset = AccentPresets.Find(name);

        AssertReadable(preset.Dark, DarkBackground, DarkSelection, DarkOnAccent, 0.2);
        AssertReadable(preset.Light, LightBackground, LightSelection, LightOnAccent, 0.1);
    }

    [Fact]
    public void FindIsCaseInsensitiveAndFallsBackToTeal()
    {
        Assert.Equal("blue", AccentPresets.Find("Blue").Name);
        Assert.Equal("teal", AccentPresets.Find(null).Name);
        Assert.Equal("teal", AccentPresets.Find("magenta").Name);
    }

    [Fact]
    public void ContrastMatchesKnownPairs()
    {
        Assert.Equal(21.0, AccentPresets.Contrast(0x000000, 0xFFFFFF), 2);
        Assert.Equal(3.74, AccentPresets.Contrast(0x0D9488, 0xFFFFFF), 2);
    }

    [Fact]
    public void ThereAreEightPresetsWithTealFirst()
    {
        Assert.Equal(8, AccentPresets.All.Count);
        Assert.Equal(AccentPresets.Default, AccentPresets.All[0].Name);
    }

    private static void AssertReadable(int accent, int background, int selection, int onAccent, double softAmount)
    {
        int soft = AccentPresets.Mix(accent, background, softAmount);

        Assert.True(AccentPresets.Contrast(accent, background) >= 4.5, $"accent {accent:X6} on background");
        Assert.True(AccentPresets.Contrast(accent, selection) >= 4.5, $"accent {accent:X6} on selection");
        Assert.True(AccentPresets.Contrast(onAccent, accent) >= 4.5, $"text on accent {accent:X6}");
        Assert.True(AccentPresets.Contrast(accent, soft) >= 4.5, $"accent {accent:X6} on its soft tone {soft:X6}");
    }
}
