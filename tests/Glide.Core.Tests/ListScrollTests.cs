using Glide.Core.Ui;
using Xunit;

namespace Glide.Core.Tests;

public sealed class ListScrollTests
{
    [Theory]
    [InlineData(0, 8, 9, 0)]
    [InlineData(0, 9, 9, 1)]
    [InlineData(5, 9, 9, 5)]
    [InlineData(5, 2, 9, 2)]
    [InlineData(0, 99, 9, 91)]
    [InlineData(91, 0, 9, 0)]
    public void Reveal_MovesOnlyAsFarAsNeeded(int first, int at, int visible, int expected)
    {
        Assert.Equal(expected, ListScroll.Reveal(first, at, visible));
    }

    [Theory]
    [InlineData(0, 3, 4, 9, 3)]
    [InlineData(3, 3, 4, 9, 5)]
    [InlineData(2, -3, 4, 9, 0)]
    [InlineData(0, 3, 4, 4, 0)]
    [InlineData(0, 3, 4, 1, 0)]
    [InlineData(0, 3, 4, 0, 0)]
    [InlineData(7, 0, 4, 5, 1)]
    public void Scroll_StaysInTheList(int first, int by, int visible, int count, int expected)
    {
        Assert.Equal(expected, ListScroll.Scroll(first, by, visible, count));
    }

    [Fact]
    public void Thumb_GoesFromEndToEnd()
    {
        Assert.Equal((0, 44), ListScroll.Thumb(100, 24, 0, 4, 9));
        Assert.Equal((56, 44), ListScroll.Thumb(100, 24, 5, 4, 9));
        Assert.Equal((76, 24), ListScroll.Thumb(100, 24, 96, 4, 100));
    }

    [Fact]
    public void Thumb_IsOnlyThere_WhenRowsAreNot()
    {
        Assert.Null(ListScroll.Thumb(100, 24, 0, 4, 4));
        Assert.Null(ListScroll.Thumb(100, 24, 0, 4, 0));
    }
}
