using System.Diagnostics;
using Glide.App.Win32;
using Glide.Core.Settings;
using Glide.Core.Ui;

namespace Glide.App.Ui;

/// <summary>
/// What moves in the Options window: the markers of the chosen page and of the
/// chosen tab, which slide to another one, and the field of a shortcut that was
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
        RefusalOf(control) is Refusal refusal ? AccentPresets.Mix(_palette.Warning, color, refusal.Color) : color;

    /// <summary>Draws what moves as it is at this moment, until all of it is at rest.</summary>
    private void GoOnMoving(long now)
    {
        List<NativeMethods.Rect> parts = Moving();
        MoveOn(now);

        foreach (NativeMethods.Rect part in parts)
        {
            NativeMethods.InvalidateRect(_hwnd, (IntPtr)(&part), false);
        }
    }

    /// <summary>The parts of the window in which something moves.</summary>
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

        if (IsSliding(_pageSlide) || IsSliding(_tabSlide))
        {
            return Motion.FrameMs;
        }

        return _refused is (HotkeyField field, long since, bool isMoving) && RefusalOf(field) is not null
            ? Motion.RefusalWait(Elapsed(since), isMoving)
            : null;
    }

    /// <summary>Everything is at its place at once.</summary>
    private void StopMoving()
    {
        _pageSlide = null;
        _tabSlide = null;
        _refused = null;
    }
}
