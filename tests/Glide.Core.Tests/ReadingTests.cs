using Glide.Core.Ui;
using Xunit;

namespace Glide.Core.Tests;

public sealed class ReadingTests
{
    [Theory]
    [InlineData("ab  c-d", 0, 0, 4)]
    [InlineData("ab  c-d", 3, 0, 4)]
    [InlineData("ab  c-d", 4, 4, 5)]
    [InlineData("ab  c-d", 5, 5, 6)]
    [InlineData("ab  c-d", 7, 7, 7)]
    [InlineData("  ab", 1, 0, 2)]
    [InlineData("", 0, 0, 0)]
    public void Around_AWordIsItsLettersAndTheSpacesAfterThem(string text, int at, int start, int end)
    {
        Assert.Equal((start, end), Reading.Around(text, at, TextUnit.Word));
    }

    [Fact]
    public void Around_ACharacterIsAWholePairAndNothingAtTheEnd()
    {
        Assert.Equal((1, 3), Reading.Around("a😀b", 1, TextUnit.Character));
        Assert.Equal((1, 3), Reading.Around("a😀b", 2, TextUnit.Character));
        Assert.Equal((4, 4), Reading.Around("a😀b", 4, TextUnit.Character));
        Assert.Equal((0, 4), Reading.Around("a😀b", 4, TextUnit.All));
    }

    [Theory]
    [InlineData(0, 1, 1, 1)]
    [InlineData(0, 2, 3, 2)]
    [InlineData(0, 9, 4, 3)]
    [InlineData(4, -2, 1, -2)]
    [InlineData(4, -9, 0, -3)]
    [InlineData(1, 0, 1, 0)]
    public void Step_CountsTheStepsItMade(int from, int count, int to, int made)
    {
        Assert.Equal((to, made), Reading.Step("a😀b", from, TextUnit.Character, count));
    }

    [Fact]
    public void Move_ARangeEndsOnTheLastUnitAndAnEmptyOneBehindIt()
    {
        const string Text = "one two three";
        Assert.Equal((4, 8, 1), Reading.Move(Text, 0, 4, TextUnit.Word, 1));
        Assert.Equal((8, 13, 2), Reading.Move(Text, 0, 4, TextUnit.Word, 5));
        Assert.Equal((8, 13, 0), Reading.Move(Text, 8, 13, TextUnit.Word, 1));
        Assert.Equal((0, 4, -2), Reading.Move(Text, 9, 12, TextUnit.Word, -5));
        Assert.Equal((13, 13, 3), Reading.Move(Text, 0, 0, TextUnit.Word, 5));
        Assert.Equal((2, 3, 0), Reading.Move(Text, 2, 3, TextUnit.Word, 0));
        Assert.Equal((0, 0, 0), Reading.Move(string.Empty, 0, 0, TextUnit.Character, 1));
    }
}
