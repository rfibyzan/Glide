using System.Diagnostics;
using Glide.App.Win32;
using Glide.Core.Settings;
using Glide.Core.Ui;

namespace Glide.App.Ui;

/// <summary>
/// What moves in the Options window: the markers of the chosen page and of the
/// chosen tab, which slide to another one, as the line around what has the
/// keyboard does; a box that is checked; and the field of a shortcut that was
/// refused.
/// </summary>
internal sealed unsafe partial class SettingsWindow
{
    // The timer for the next picture.
    private const int MovingTimerId = 1;

    // The moment that is on the screen. All of a picture is of the same one.
    private long _now;

    // Where a marker was when another place was chosen, and when that was.
    private (int From, long Since)? _pageSlide;
    private (int From, long Since)? _tabSlide;

    // Where the line around what has the keyboard was when it left, and when
    // that was.
    private (NativeMethods.Rect Area, int Radius, long Since)? _line;

    // The box that was checked or cleared last, and how it looked then.
    private (Control Box, Tick From, bool IsOn, long Since)? _ticked;

    // The field that did not take a shortcut.
    private (HotkeyField Field, long Since, bool IsMoving)? _refused;

    private int Elapsed(long since) => (int)Stopwatch.GetElapsedTime(since, _now).TotalMilliseconds;

    /// <summary>Where a marker is on the way to its place.</summary>
    private int MarkerAt((int From, long Since)? slide, int place) =>
        slide is (int from, long since) ? Motion.Slide(from, place, Elapsed(since)) : place;

    /// <summary>What marks the chosen page.</summary>
    private NativeMethods.Rect PageMarker()
    {
        NativeMethods.Rect place = PageArea(PageNumber);
        int top = MarkerAt(_pageSlide, place.Top);
        return Rect(place.Left, top, place.Right, top + place.Height);
    }

    /// <summary>
    /// Another page is open: its marker comes from where it was. The tabs of
    /// that page are new, and theirs does not move.
    /// </summary>
    private void SlidePage(NativeMethods.Rect before)
    {
        _tabSlide = null;
        Slide(out _pageSlide, before.Top);
    }

    private void SlideTab(NativeMethods.Rect before) => Slide(out _tabSlide, before.Left);

    private void Slide(out (int From, long Since)? slide, int from)
    {
        long now = Stopwatch.GetTimestamp();
        slide = NativeMethods.MayMove() ? (from, now) : null;
        MoveOn(now);
        NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
    }

    /// <summary>Where the line around what has the keyboard is at this moment.</summary>
    private (NativeMethods.Rect Area, int Radius) LineNow()
    {
        (NativeMethods.Rect Area, int Radius) to = FocusPlace();

        if (_line is not (NativeMethods.Rect from, int radius, long since))
        {
            return to;
        }

        int At(int from, int to) => Motion.Follow(from, to, Elapsed(since));
        NativeMethods.Rect area = Rect(At(from.Left, to.Area.Left), At(from.Top, to.Area.Top), At(from.Right, to.Area.Right), At(from.Bottom, to.Area.Bottom));
        return (area, At(radius, to.Radius));
    }

    private bool IsLineOnItsWay => _line is (_, _, long since) && Elapsed(since) < Motion.LineMs;

    /// <summary>
    /// Shows the line after a key, which may have moved the keyboard. If it was
    /// to be seen <paramref name="before"/>, it comes from there, unless its page
    /// is gone.
    /// </summary>
    private void ShowLine((Page Page, NativeMethods.Rect Area, int Radius)? before)
    {
        _showsFocus = true;

        if (before is not (Page page, NativeMethods.Rect area, int radius) || (page != _page && _focus != OnPages))
        {
            _line = null;
        }
        else if ((BoxOf(area), radius) != (BoxOf(LineNow().Area), LineNow().Radius))
        {
            long now = Stopwatch.GetTimestamp();
            _line = NativeMethods.MayMove() ? (area, radius, now) : null;
            MoveOn(now);
        }

        NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
    }

    /// <summary>The line is for those who use the keys, and this was the mouse.</summary>
    private void HideLine()
    {
        _showsFocus = false;
        _line = null;
    }

    /// <summary>A box was checked or cleared, and looks like it from now on.</summary>
    private void SlideTick(Control box, bool isOn)
    {
        Tick from = TickOf(box, !isOn);
        long now = Stopwatch.GetTimestamp();
        _ticked = NativeMethods.MayMove() ? (box, from, isOn, now) : null;
        MoveOn(now);
        NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
    }

    /// <summary>How a box looks that is on or off.</summary>
    private Tick TickOf(Control box, bool isOn) =>
        _ticked is (Control ticked, Tick from, _, long since) && ticked == box ? Motion.Check(from, isOn, Elapsed(since)) : Tick.AtRest(isOn);

    /// <summary>The controls are other ones now, and nothing of the old ones moves on.</summary>
    private void ForgetControls()
    {
        _ticked = null;
        ForgetRefusal();
    }

    /// <summary>A field says that it cannot take the shortcut it was given.</summary>
    private void Refuse(HotkeyField field)
    {
        long now = Stopwatch.GetTimestamp();
        _refused = (field, now, NativeMethods.MayMove());
        MoveOn(now);
        NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
    }

    /// <summary>The next key or click is another try.</summary>
    private void ForgetRefusal()
    {
        if (_refused is not null)
        {
            _refused = null;
            NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
        }
    }

    /// <summary>How a control looks that refused a shortcut.</summary>
    private Refusal? RefusalOf(Control? control) =>
        _refused is (HotkeyField field, long since, bool isMoving) && field == control ? Motion.Refuse(Elapsed(since), isMoving) : null;

    /// <summary>The line around a control: that of an error while it refuses something.</summary>
    private int LineColor(Control? control, int color) =>
        RefusalOf(control) is Refusal refusal ? Palette.Mix(_palette.Ink, color, refusal.Color) : color;

    /// <summary>Draws what moves as it is at this moment, until all of it is at rest.</summary>
    private void GoOnMoving(long now)
    {
        List<NativeMethods.Rect> parts = Moving();
        bool isLineSet = _line is not null;

        if (isLineSet)
        {
            parts.Add(LineNow().Area);
        }

        MoveOn(now);

        if (isLineSet)
        {
            parts.Add(LineNow().Area);
        }

        foreach (NativeMethods.Rect part in parts)
        {
            NativeMethods.InvalidateRect(_hwnd, (IntPtr)(&part), false);
        }
    }

    /// <summary>
    /// The parts of the window in which something moves, but for the line around
    /// what has the keyboard.
    /// </summary>
    private List<NativeMethods.Rect> Moving()
    {
        var parts = new List<NativeMethods.Rect>();
        // A field shakes to both sides of its place.
        int around = Scale(8);

        if (_tabSlide is not null && _controls.Find(control => control is Segments) is Control tabs)
        {
            parts.Add(Around(tabs.Bounds, around, around));
        }

        if (_refused is (HotkeyField field, _, _))
        {
            parts.Add(Around(field.Bounds, around, around));
        }

        if (_ticked is (Control box, _, _, _))
        {
            parts.Add(Around(box.Bounds, around, around));
        }

        if (_pageSlide is not null)
        {
            NativeMethods.GetClientRect(_hwnd, out NativeMethods.Rect client);
            parts.Add(Rect(0, Scale(TitleHeight), Scale(SidebarWidth), client.Height));
        }

        return parts;
    }

    /// <summary>Another moment is on the screen from now on, with a timer for the next one.</summary>
    private void MoveOn(long now)
    {
        _now = now;

        if (Wait() is int wait)
        {
            NativeMethods.SetTimer(_hwnd, MovingTimerId, (uint)wait, IntPtr.Zero);
        }
        else
        {
            StopMoving();
            NativeMethods.KillTimer(_hwnd, MovingTimerId);
        }
    }

    /// <summary>How long all of it stays as it is, and nothing once it is at rest.</summary>
    private int? Wait()
    {
        bool IsSliding((int From, long Since)? slide) => slide is (_, long since) && Elapsed(since) < Motion.SlideMs;

        bool isTicking = _ticked is (_, _, bool isOn, long since) && Elapsed(since) < Motion.CheckMs(isOn);

        if (IsSliding(_pageSlide) || IsSliding(_tabSlide) || isTicking || IsLineOnItsWay)
        {
            return Motion.FrameMs;
        }

        return _refused is (HotkeyField field, long refused, bool isMoving) && RefusalOf(field) is not null
            ? Motion.RefusalWait(Elapsed(refused), isMoving)
            : null;
    }

    /// <summary>Everything is at its place at once.</summary>
    private void StopMoving()
    {
        _pageSlide = null;
        _tabSlide = null;
        _line = null;
        _ticked = null;
        _refused = null;
    }
}
