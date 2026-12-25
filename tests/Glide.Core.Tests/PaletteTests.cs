using Glide.Core.Ui;
using Xunit;

namespace Glide.Core.Tests;

public class PaletteTests
{
    private static readonly Touch[] Touched = [Touch.Hovered, Touch.Pressed];

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void EverythingIsBlackWhiteOrGrey(bool dark)
    {
        Palette colors = Palette.Of(dark);

        foreach (int color in colors.All)
        {
            Assert.Equal((color & 0xFF) * 0x010101, color);
        }

        Assert.Equal(21, colors.All.Count);
        Assert.Equal(dark, colors.IsDark);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void EveryPairCanBeRead(bool dark)
    {
        Palette c = Palette.Of(dark);

        void Check(double least, string what, int color, params int[] grounds)
        {
            foreach (int ground in grounds)
            {
                double found = Palette.Contrast(color, ground);
                Assert.True(found >= least, $"{what}, dark {dark}: {color:X6} on {ground:X6} {found:F2}");
            }
        }

        Check(4.5, "text", c.Ink, c.Background, c.Foot, c.Page, c.Side, c.Card, c.Button, c.Field, c.Key, c.Tab, c.Track, c.Selection, c.SideSelection, c.Lit);
        Check(4.5, "faint text", c.Dim, c.Background, c.Foot, c.Page, c.Side, c.Card, c.Field, c.Key, c.Track, c.Selection, c.SideSelection);
        Check(4.5, "text on a solid fill", c.OnInk, c.Ink, c.Shaded(c.Ink, Touch.Hovered), c.Shaded(c.Ink, Touch.Pressed));
        Check(3, "the foot of a field or the mark of a list", c.Placeholder, c.Background, c.Page, c.Card, c.Field);

        foreach (Touch touch in Touched)
        {
            foreach (int ground in new[] { c.Background, c.Side, c.Card, c.Button, c.Field, c.Tab, c.Track, c.Selection, c.SideSelection, c.Lit })
            {
                Assert.NotEqual(ground, c.Shaded(ground, touch));
                Check(4.5, "text under the pointer", c.Ink, c.Shaded(ground, touch));
            }

            Assert.NotEqual(c.Ink, c.Shaded(c.Ink, touch));
            Check(3, "a solid fill under the pointer", c.Shaded(c.Ink, touch), c.Page, c.Card, c.Side);
        }
    }

    [Fact]
    public void ContrastAndMixesMatchKnownValues()
    {
        Assert.Equal(21.0, Palette.Contrast(0x000000, 0xFFFFFF), 2);
        Assert.Equal(3.74, Palette.Contrast(0x0D9488, 0xFFFFFF), 2);
        Assert.Equal(0x808080, Palette.Mix(0xFFFFFF, 0x000000, 0.5));
        Assert.Equal(0x123456, Palette.Mix(0x123456, 0xFFFFFF, 1));
    }
}
