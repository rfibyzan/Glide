using Glide.Core.Settings;
using Xunit;

namespace Glide.Core.Tests;

public sealed class WindowLayoutTests : IDisposable
{
    private static readonly Box Work = new(0, 0, 1920, 1040);

    private readonly string _directory = Path.Combine(Path.GetTempPath(), "GlideLayout_" + Guid.NewGuid().ToString("N"));
    private readonly string _file;

    public WindowLayoutTests()
    {
        Directory.CreateDirectory(_directory);
        _file = Path.Combine(_directory, "settings.json");
    }

    public void Dispose() => Directory.Delete(_directory, recursive: true);

    private static WindowPlacement At(double x, double y) => new() { Custom = true, X = x, Y = y };

    [Fact]
    public void Defaults_KeepGlidesOwnSpots()
    {
        WindowLayoutSettings layout = new AppSettings().Layout;

        Assert.False(layout.Launcher.Custom);
        Assert.False(layout.ExplorerBar.Custom);
        Assert.False(layout.DialogBar.Custom);
        Assert.False(layout.DialogBar.Inside);
        Assert.Equal(0, layout.Launcher.Width);
        Assert.Equal(0, layout.ExplorerBar.Rows);
    }

    [Fact]
    public void Launcher_Default_IsCenteredAFifthDown()
    {
        Box box = WindowGeometry.Launcher(Work, new WindowPlacement(), 680, 500);

        Assert.Equal((1920 - 680) / 2, box.Left);
        Assert.Equal(1040 / 5, box.Top);
    }

    [Theory]
    [InlineData(516, 501, 15)]
    [InlineData(516, 412, 103)]
    [InlineData(516, 700, 0)]
    public void Launcher_Default_StartsHigher_WhenItWouldEndBelowTheScreen(int screen, int height, int top)
    {
        Box box = WindowGeometry.Launcher(new Box(0, 0, 960, screen), new WindowPlacement(), 680, height);

        Assert.Equal(top, box.Top);
    }

    /// <summary>The Options window, 800 by 580 at 100%, on screens at 100% to 300%.</summary>
    [Theory]
    [InlineData(1920, 1032, 96, 96)]
    [InlineData(1920, 1032, 168, 168)]
    [InlineData(1920, 1032, 192, 170)]
    [InlineData(1920, 1032, 288, 170)]
    [InlineData(1200, 1872, 192, 144)]
    [InlineData(1024, 560, 96, 92)]
    public void FitDpi_IsTheLargestThatFits(int width, int height, int dpi, int expected)
    {
        var work = Box.At(-300, 40, width, height);

        int fitted = WindowGeometry.FitDpi(work, 800, 580, dpi);

        Assert.Equal(expected, fitted);
        Assert.InRange(Math.Round(800 * fitted / 96.0), 1, width);
        Assert.InRange(Math.Round(580 * fitted / 96.0), 1, height);
    }

    [Theory]
    [InlineData(0, 0, 0, 0)]
    [InlineData(0.5, 0.5, 620, 270)]
    [InlineData(1, 1, 1240, 540)]
    public void Place_SharesOfTheRoom(double x, double y, int left, int top)
    {
        Box box = WindowGeometry.Launcher(Work, At(x, y), 680, 500);

        Assert.Equal(left, box.Left);
        Assert.Equal(top, box.Top);
    }

    [Fact]
    public void Capture_IsTheInverseOfPlace()
    {
        Box window = Box.At(300, 120, 680, 500);
        (double x, double y) = WindowGeometry.Capture(Work, window);

        Box again = WindowGeometry.Place(Work, 680, 500, x, y);

        Assert.Equal(window, again);
    }

    [Fact]
    public void Custom_FollowsTheScreenWhenTheResolutionChanges()
    {
        // Against the right edge on a big screen stays against it on a small one.
        (double x, double y) = WindowGeometry.Capture(Work, Box.At(1920 - 680, 0, 680, 500));

        Box small = WindowGeometry.Place(new Box(0, 0, 1280, 680), 680, 500, x, y);

        Assert.Equal(1280 - 680, small.Left);
        Assert.Equal(0, small.Top);
    }

    [Fact]
    public void Capture_ClampsAWindowMovedPastTheRoom()
    {
        (double x, double y) = WindowGeometry.Capture(Work, Box.At(-200, 2000, 680, 500));

        Assert.Equal(0, x);
        Assert.Equal(1, y);
    }

    [Fact]
    public void Inside_Default_IsTheBottomRightCorner()
    {
        var room = new Box(214, 230, 1186, 868);
        Box bar = WindowGeometry.Inside(room, new WindowPlacement(), 440, 300);

        Assert.Equal(room.Right, bar.Right);
        Assert.Equal(room.Bottom, bar.Bottom);
        Assert.True(WindowGeometry.InputAtBottom(new WindowPlacement()));
    }

    [Fact]
    public void Inside_TopHalf_PutsTheSearchLineOnTop()
    {
        Assert.False(WindowGeometry.InputAtBottom(At(1, 0)));
        Assert.False(WindowGeometry.InputAtBottom(At(0, 0.49)));
        Assert.True(WindowGeometry.InputAtBottom(At(0, 0.5)));
    }

    [Fact]
    public void Below_Default_StartsAQuarterAcross()
    {
        var owner = new Box(400, 100, 1300, 700);
        Box bar = WindowGeometry.Below(owner, new WindowPlacement(), 480, 300, 2);

        Assert.Equal(400 + (900 / 4), bar.Left);
        Assert.Equal(702, bar.Top);
    }

    [Fact]
    public void Below_Custom_AlignsWithTheDialog()
    {
        var owner = new Box(400, 100, 1300, 700);

        Assert.Equal(400, WindowGeometry.Below(owner, At(0, 0), 480, 300, 2).Left);
        Assert.Equal(1300 - 480, WindowGeometry.Below(owner, At(1, 0), 480, 300, 2).Left);
        Assert.Equal(400 + 210, WindowGeometry.Below(owner, At(0.5, 0), 480, 300, 2).Left);
    }

    [Fact]
    public void FitRows_StaysInTheListRange()
    {
        Assert.Equal(9, WindowGeometry.FitRows(2000, 50, 30, 3, 9));
        Assert.Equal(5, WindowGeometry.FitRows(200, 50, 30, 3, 9));
        Assert.Equal(3, WindowGeometry.FitRows(20, 50, 30, 3, 9));
    }

    [Fact]
    public void Clamp_KeepsTheWholeWidthAndTheAnchoredLineVisible()
    {
        Assert.Equal(1920 - 400, WindowGeometry.ClampX(Work, 1800, 400));
        Assert.Equal(0, WindowGeometry.ClampX(Work, -50, 400));
        Assert.Equal(1040 - 38, WindowGeometry.ClampTop(Work, 2000, 38));
        Assert.Equal(38, WindowGeometry.ClampBottom(Work, 0, 38));
    }

    [Fact]
    public void Load_RepairsBadValues()
    {
        File.WriteAllText(_file, """
            {
              "layout": {
                "launcher": { "custom": true, "x": 7, "y": -3, "width": 99999 },
                "explorerBar": { "width": 10, "rows": 40 },
                "dialogBar": null
              }
            }
            """);

        WindowLayoutSettings layout = SettingsManager.Load(_file).Layout;

        Assert.True(layout.Launcher.Custom);
        Assert.Equal(1, layout.Launcher.X);
        Assert.Equal(0, layout.Launcher.Y);
        Assert.Equal(WindowLayoutSettings.MaxWidth, layout.Launcher.Width);
        Assert.Equal(WindowLayoutSettings.MinBarWidth, layout.ExplorerBar.Width);
        Assert.Equal(9, layout.ExplorerBar.Rows);
        Assert.False(layout.DialogBar.Custom);
    }

    [Fact]
    public void Load_RaisesTooSmallValuesToTheLeast()
    {
        File.WriteAllText(_file, """
            {
              "layout": {
                "launcher": { "width": 100 },
                "explorerBar": { "width": -5, "rows": 1 },
                "dialogBar": { "rows": -1 }
              }
            }
            """);

        WindowLayoutSettings layout = SettingsManager.Load(_file).Layout;

        Assert.Equal(WindowLayoutSettings.MinLauncherWidth, layout.Launcher.Width);
        Assert.Equal(WindowLayoutSettings.MinBarWidth, layout.ExplorerBar.Width);
        Assert.Equal(WindowLayoutSettings.MinRows, layout.ExplorerBar.Rows);
        Assert.Equal(WindowLayoutSettings.MinRows, layout.DialogBar.Rows);
    }

    [Theory]
    [InlineData("""{ "maxResults": 5 }""")]
    [InlineData("""{ "layout": null }""")]
    [InlineData("""{ "layout": { "launcher": null } }""")]
    public void Load_OlderOrEmptyLayout_GivesGlidesOwnSpots(string json)
    {
        File.WriteAllText(_file, json);

        WindowLayoutSettings layout = SettingsManager.Load(_file).Layout;

        foreach (WindowPlacement placement in new[] { layout.Launcher, layout.ExplorerBar, layout.DialogBar })
        {
            Assert.False(placement.Custom);
            Assert.Equal(0, placement.Width);
            Assert.Equal(0, placement.Rows);
            Assert.False(placement.Inside);
        }
    }

    [Fact]
    public void Save_KeepsTheLayout()
    {
        var settings = new AppSettings();
        settings.Layout.Launcher.Custom = true;
        settings.Layout.Launcher.X = 0.25;
        settings.Layout.Launcher.Y = 0.75;
        settings.Layout.DialogBar.Width = 400;
        settings.Layout.DialogBar.Inside = true;

        SettingsManager.Save(settings, _file);
        WindowLayoutSettings loaded = SettingsManager.Load(_file).Layout;

        Assert.True(loaded.Launcher.Custom);
        Assert.Equal(0.25, loaded.Launcher.X);
        Assert.Equal(0.75, loaded.Launcher.Y);
        Assert.Equal(400, loaded.DialogBar.Width);
        Assert.True(loaded.DialogBar.Inside);
    }
}
