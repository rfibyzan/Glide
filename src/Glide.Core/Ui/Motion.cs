namespace Glide.Core.Ui;

/// <summary>
/// One moment of a text that takes the place of another: which of the two is
/// there, how many pixels (at 100% scaling) below its place, and how much of
/// its color it has, from 0 to 1.
/// </summary>
public readonly record struct Swap(bool IsNew, double Shift, double Strength);

/// <summary>
/// One moment of a field that refused its input: how many pixels (at 100%
/// scaling) it is to the right of its place, and how much of the error color
/// its line has, from 0 to 1.
/// </summary>
public readonly record struct Refusal(double Shift, double Color);

/// <summary>
/// One moment of a check box: how much of the box is filled, and how much of
/// its mark is drawn from the left, both from 0 to 1.
/// </summary>
public readonly record struct Tick(double Fill, double Mark)
{
    public static Tick AtRest(bool isOn) => isOn ? new Tick(1, 1) : default;
}

/// <summary>
/// The few movements of the windows. Each is worked out from the time that has
/// passed, so a slow painting skips steps and does not make the movement
/// longer.
/// </summary>
public static class Motion
{
    public const int SlideMs = 250;

    /// <summary>How long the line around what has the keyboard takes to another control.</summary>
    public const int LineMs = 150;

    /// <summary>From one picture of a movement to the next. Windows' timers do about 64 a second.</summary>
    public const int FrameMs = 15;

    private const int FillMs = 150;
    private const int DrawMs = 350;
    private const int HalfSwapMs = 150;
    private const double SwapDistance = 4;

    /// <summary>When a text that was there for a while makes way again.</summary>
    private const int FlashMs = 1500;

    private const int RefusalMs = 3000;

    /// <summary>The swings of a shake: where each ends, and how long it takes.</summary>
    private static readonly (double To, int Ms)[] Swings = [(6, 80), (-6, 80), (4, 60), (0, 60)];

    private static readonly int ShakeMs = Swings.Sum(swing => swing.Ms);

    /// <summary>Where something is that slides from one place to another.</summary>
    public static int Slide(int from, int to, int elapsed) => On(from, to, elapsed, SlideMs);

    /// <summary>Where an edge is of the line that follows the keyboard from one control to another.</summary>
    public static int Follow(int from, int to, int elapsed) => On(from, to, elapsed, LineMs);

    private static int On(int from, int to, int elapsed, int all) =>
        from + (int)Math.Round((to - from) * SmoothOut(elapsed / (double)all));

    /// <summary>A box that was checked or cleared when it looked like <paramref name="from"/>.</summary>
    public static Tick Check(Tick from, bool isOn, int elapsed)
    {
        double On(double from, int all)
        {
            double part = SmoothOut(elapsed / (double)all);
            return (from * (1 - part)) + (isOn ? part : 0);
        }

        return new Tick(On(from.Fill, FillMs), On(from.Mark, CheckMs(isOn)));
    }

    /// <summary>How long <see cref="Check"/> takes until it is at rest.</summary>
    public static int CheckMs(bool isOn) => isOn ? DrawMs : FillMs;

    /// <summary>
    /// How much of a place is under a marker that slides over it, from 0 to 1.
    /// Both have the same size.
    /// </summary>
    public static double Cover(int marker, int place, int size) =>
        Math.Max(0, 1 - (Math.Abs(marker - place) / (double)size));

    /// <summary>A text shown for a while in the place of another, as "Copied" is; null when it is over.</summary>
    public static Swap? Flash(int elapsed, bool isMoving)
    {
        if (!isMoving)
        {
            return elapsed < FlashMs ? new Swap(true, 0, 1) : null;
        }

        bool isLeaving = elapsed >= FlashMs;
        int since = isLeaving ? elapsed - FlashMs : elapsed;

        if (since < HalfSwapMs)
        {
            double gone = InOut(since / (double)HalfSwapMs);
            return new Swap(isLeaving, -SwapDistance * gone, 1 - gone);
        }

        if (isLeaving && since >= 2 * HalfSwapMs)
        {
            return null;
        }

        double come = InOut((since - HalfSwapMs) / (double)HalfSwapMs);
        return new Swap(!isLeaving, SwapDistance * (1 - come), come);
    }

    /// <summary>A field that refused its input: it shakes, and its line has the error color for a while.</summary>
    public static Refusal? Refuse(int elapsed, bool isMoving)
    {
        if (elapsed < RefusalMs)
        {
            return new Refusal(isMoving ? Shake(elapsed) : 0, 1);
        }

        return isMoving && elapsed < RefusalMs + ShakeMs
            ? new Refusal(0, 1 - SmoothOut((elapsed - RefusalMs) / (double)ShakeMs))
            : null;
    }

    /// <summary>How long a text of <see cref="Flash"/> stays as it is, in milliseconds.</summary>
    public static int FlashWait(int elapsed, bool isMoving) =>
        Wait(elapsed, isMoving ? 2 * HalfSwapMs : 0, FlashMs);

    /// <summary>
    /// From when a text of <see cref="Flash"/> goes on that is to be shown once
    /// more: it stays where it is, and its time starts anew.
    /// </summary>
    public static int FlashAgain(int elapsed, bool isMoving) => isMoving ? Math.Min(elapsed, 2 * HalfSwapMs) : 0;

    /// <summary>How long a field of <see cref="Refuse"/> stays as it is, in milliseconds.</summary>
    public static int RefusalWait(int elapsed, bool isMoving) => Wait(elapsed, isMoving ? ShakeMs : 0, RefusalMs);

    private static int Wait(int elapsed, int from, int to) => elapsed >= from && elapsed < to ? to - elapsed : FrameMs;

    private static double Shake(int elapsed)
    {
        double from = 0;

        foreach ((double to, int ms) in Swings)
        {
            if (elapsed < ms)
            {
                return from + ((to - from) * SmoothOut(elapsed / (double)ms));
            }

            elapsed -= ms;
            from = to;
        }

        return 0;
    }

    /// <summary>Fast at first and then ever slower: cubic-bezier(0.22, 1, 0.36, 1).</summary>
    private static double SmoothOut(double part) => Bezier(0.22, 1, 0.36, 1, part);

    /// <summary>Slow at both ends: cubic-bezier(0.42, 0, 0.58, 1).</summary>
    private static double InOut(double part) => Bezier(0.42, 0, 0.58, 1, part);

    private static double Bezier(double x1, double y1, double x2, double y2, double part)
    {
        if (part <= 0 || part >= 1)
        {
            return part <= 0 ? 0 : 1;
        }

        static double At(double a, double b, double t)
        {
            double rest = 1 - t;
            return (3 * rest * rest * t * a) + (3 * rest * t * t * b) + (t * t * t);
        }

        // Both curves only ever go right, so halving finds the one place where
        // the curve is this far along.
        double low = 0;
        double high = 1;

        for (int i = 0; i < 40; i++)
        {
            double middle = (low + high) / 2;

            if (At(x1, x2, middle) < part)
            {
                low = middle;
            }
            else
            {
                high = middle;
            }
        }

        return At(y1, y2, (low + high) / 2);
    }
}
