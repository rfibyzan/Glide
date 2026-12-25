using Glide.Core.Ui;
using Xunit;

namespace Glide.Core.Tests;

public sealed class MotionTests
{
    [Fact]
    public void Slide_StartsFast_NeverTurnsBack_AndStaysThere()
    {
        int[] places = [.. Enumerable.Range(0, 300).Select(ms => Motion.Slide(100, 400, ms))];

        Assert.Equal(100, places[0]);
        Assert.InRange(places[Motion.SlideMs / 2], 370, 399);
        Assert.All(places[Motion.SlideMs..], place => Assert.Equal(400, place));
        Assert.Equal(places.Order(), places);
    }

    [Fact]
    public void Slide_GoesUpAsItGoesDown()
    {
        Assert.All(Enumerable.Range(0, 300), ms => Assert.Equal(400 - Motion.Slide(0, 300, ms), Motion.Slide(400, 100, ms)));
    }

    [Theory]
    [InlineData(100, 1)]
    [InlineData(110, 0.75)]
    [InlineData(80, 0.5)]
    [InlineData(60, 0)]
    [InlineData(900, 0)]
    public void Cover_IsTheShareOfAPlace_UnderTheMarker(int marker, double share)
    {
        Assert.Equal(share, Motion.Cover(marker, 100, 40), 6);
    }

    [Fact]
    public void Follow_StartsFast_NeverTurnsBack_AndStaysThere()
    {
        int[] places = [.. Enumerable.Range(0, 200).Select(ms => Motion.Follow(100, 400, ms))];

        Assert.Equal(100, places[0]);
        Assert.InRange(places[Motion.LineMs / 2], 370, 399);
        Assert.All(places[Motion.LineMs..], place => Assert.Equal(400, place));
        Assert.Equal(places.Order(), places);
    }

    [Fact]
    public void Check_FillsTheBox_BeforeItsMarkIsDrawn()
    {
        Assert.Equal(Tick.AtRest(false), Motion.Check(Tick.AtRest(false), isOn: true, 0));
        Tick halfway = Motion.Check(Tick.AtRest(false), isOn: true, 60);
        Assert.True(halfway.Fill > halfway.Mark && halfway.Mark > 0);
        Tick filled = Motion.Check(Tick.AtRest(false), isOn: true, 150);
        Assert.Equal(1, filled.Fill);
        Assert.InRange(filled.Mark, 0.8, 0.999);
        Assert.Equal(350, Motion.CheckMs(isOn: true));
        Assert.Equal(Tick.AtRest(true), Motion.Check(Tick.AtRest(false), isOn: true, 350));
    }

    [Fact]
    public void Check_ThatIsCleared_GoesBackFaster()
    {
        Tick halfway = Motion.Check(Tick.AtRest(true), isOn: false, 60);
        Assert.InRange(halfway.Fill, 0.01, 0.5);
        Assert.Equal(halfway.Fill, halfway.Mark);
        Assert.Equal(150, Motion.CheckMs(isOn: false));
        Assert.Equal(Tick.AtRest(false), Motion.Check(Tick.AtRest(true), isOn: false, 150));
    }

    [Fact]
    public void Check_TurnsBack_FromWhereItIs()
    {
        var here = new Tick(0.7, 0.3);

        Assert.All([true, false], isOn =>
        {
            Assert.Equal(here, Motion.Check(here, isOn, 0));
            Assert.Equal(Tick.AtRest(isOn), Motion.Check(here, isOn, Motion.CheckMs(isOn)));
        });
        Assert.InRange(Motion.Check(here, isOn: false, 50).Mark, 0.001, 0.299);
        Assert.InRange(Motion.Check(here, isOn: true, 50).Mark, 0.301, 0.999);
    }

    [Fact]
    public void Flash_ShowsTheNewText_ForAWhile()
    {
        Assert.Equal(new Swap(false, 0, 1), Motion.Flash(0, isMoving: true));
        Assert.Equal(new Swap(true, 0, 1), Motion.Flash(300, isMoving: true));
        Assert.Equal(new Swap(true, 0, 1), Motion.Flash(1499, isMoving: true));
        Assert.Null(Motion.Flash(1800, isMoving: true));
    }

    [Theory]
    [InlineData(75, false, -2)]
    [InlineData(225, true, 2)]
    [InlineData(1575, true, -2)]
    [InlineData(1725, false, 2)]
    public void Flash_TextLeavesUpward_AndComesFromBelow(int elapsed, bool isNew, double shift)
    {
        Swap swap = Motion.Flash(elapsed, isMoving: true)!.Value;

        Assert.Equal(isNew, swap.IsNew);
        Assert.Equal(shift, swap.Shift, 6);
        Assert.Equal(0.5, swap.Strength, 6);
    }

    /// <summary>A row that is copied twice goes on saying so: the word does not leave and come back.</summary>
    [Theory]
    [InlineData(100, 100)]
    [InlineData(299, 299)]
    [InlineData(900, 300)]
    [InlineData(1700, 300)]
    public void Flash_ShownOnceMore_GoesOnFromWhereItIs(int elapsed, int from)
    {
        Assert.Equal(from, Motion.FlashAgain(elapsed, isMoving: true));
        Assert.Equal(0, Motion.FlashAgain(elapsed, isMoving: false));
    }

    [Theory]
    [InlineData(80, 6)]
    [InlineData(160, -6)]
    [InlineData(220, 4)]
    [InlineData(280, 0)]
    [InlineData(2999, 0)]
    public void Refusal_Shakes_WithTheErrorColor(int elapsed, double shift)
    {
        Assert.Equal(new Refusal(shift, 1), Motion.Refuse(elapsed, isMoving: true));
    }

    [Fact]
    public void Refusal_LosesItsColor_AfterThreeSeconds()
    {
        double[] colors = [.. Enumerable.Range(3000, 280).Select(ms => Motion.Refuse(ms, isMoving: true)!.Value.Color)];

        Assert.Equal(1, colors[0]);
        Assert.Equal(colors.OrderDescending(), colors);
        Assert.InRange(colors[^1], 0, 0.01);
        Assert.Null(Motion.Refuse(3280, isMoving: true));
    }

    [Fact]
    public void WithoutMovement_BothAreSimplyThere_AndGo()
    {
        Assert.All(Enumerable.Range(0, 1500), ms => Assert.Equal(new Swap(true, 0, 1), Motion.Flash(ms, isMoving: false)));
        Assert.Null(Motion.Flash(1500, isMoving: false));
        Assert.All(Enumerable.Range(0, 3000), ms => Assert.Equal(new Refusal(0, 1), Motion.Refuse(ms, isMoving: false)));
        Assert.Null(Motion.Refuse(3000, isMoving: false));
    }

    /// <summary>Between two pictures that differ, nothing may wake the window; a wait never skips a change.</summary>
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void Waits_EndWhereThePictureChanges(bool isMoving)
    {
        for (int elapsed = 0; elapsed < 3300; elapsed++)
        {
            int wait = Motion.FlashWait(elapsed, isMoving);
            Assert.True(wait == Motion.FrameMs || Same(Motion.Flash, elapsed, wait, isMoving), $"flash at {elapsed}");

            wait = Motion.RefusalWait(elapsed, isMoving);
            Assert.True(wait == Motion.FrameMs || Same(Motion.Refuse, elapsed, wait, isMoving), $"refusal at {elapsed}");
        }

        Assert.Equal(1200, Motion.FlashWait(300, isMoving: true));
        Assert.Equal(1500, Motion.FlashWait(0, isMoving: false));
        Assert.Equal(2720, Motion.RefusalWait(280, isMoving: true));
        Assert.Equal(3000, Motion.RefusalWait(0, isMoving: false));
    }

    private static bool Same<T>(Func<int, bool, T?> picture, int elapsed, int wait, bool isMoving)
        where T : struct => wait > 0 && Equals(picture(elapsed, isMoving), picture(elapsed + wait - 1, isMoving));
}
