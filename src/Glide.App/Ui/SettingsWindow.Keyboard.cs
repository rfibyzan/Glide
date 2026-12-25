using System.Runtime.InteropServices;
using Glide.App.Win32;

namespace Glide.App.Ui;

/// <summary>
/// The keyboard in the Options window. Windows knows only of the text boxes, so
/// what has the keyboard is kept here.
/// </summary>
internal sealed unsafe partial class SettingsWindow
{
    private const uint WmSetFocus = 0x0007;
    private const uint EmGetSel = 0x00B0;
    private const uint EmSetSel = 0x00B1;
    private const uint EmScrollCaret = 0x00B7;

    // OK, Cancel and Apply, the last controls of every page.
    private const int FooterButtons = 3;

    private const int OnPages = -1;
    private const int OnFooter = 1000;

    // What has the keyboard, in the order of the Tab key: the list of pages, a
    // control of the page by its number, or from OnFooter on the buttons at the
    // bottom, which are the same on every page.
    private int _focus = OnPages;

    // Whether a line shows where the keyboard is.
    private bool _showsFocus;

    /// <summary>
    /// Whether a message was a key that the Options window has a use for. It
    /// would go to a text box otherwise, which knows nothing of what is around it.
    /// </summary>
    public static bool Takes(in NativeMethods.Msg message)
    {
        if (message.Message != NativeMethods.WmKeyDown || s_instance is not SettingsWindow window)
        {
            return false;
        }

        bool isOurs = message.Hwnd == window._hwnd || IsChild(window._hwnd, message.Hwnd);
        bool isTaken = isOurs && window._recording is null && window.OnKey(
            (int)message.WParam,
            IsHeld(NativeMethods.VkControl),
            IsHeld(NativeMethods.VkShift),
            IsHeld(NativeMethods.VkMenu),
            IsRepeat(message.LParam));

        if (isTaken)
        {
            // The window itself does not get to see this message.
            window._automation.LookAgain(message.Message);
        }

        return isTaken;
    }

    private static bool IsHeld(int key) => (GetKeyState(key) & 0x8000) != 0;

    /// <summary>Whether a key was down already.</summary>
    private static bool IsRepeat(IntPtr lParam) => (lParam.ToInt64() & (1 << 30)) != 0;

    /// <summary>
    /// Where a key leads among some things of a kind, from the one at
    /// <paramref name="at"/>. Page Up and Page Down go as far as a page.
    /// </summary>
    private static int? Led(int key, int at, int count, int page = 0)
    {
        int? to = key switch
        {
            NativeMethods.VkUp or NativeMethods.VkLeft => at - 1,
            NativeMethods.VkDown or NativeMethods.VkRight => at + 1,
            NativeMethods.VkPrior => at - page,
            NativeMethods.VkNext => at + page,
            NativeMethods.VkHome => 0,
            NativeMethods.VkEnd => count,
            _ => null,
        };
        return to is int there ? Math.Clamp(there, 0, Math.Max(0, count - 1)) : null;
    }

    private bool IsOnPage => _focus is >= 0 and < OnFooter;

    private int PageNumber => Array.FindIndex(Pages, it => it.Page == _page);

    /// <summary>The control with the keyboard, unless that is the list of pages.</summary>
    private Control? Focused
    {
        get
        {
            int number = _focus < OnFooter ? _focus : _controls.Count - FooterButtons + _focus - OnFooter;
            return number >= 0 && number < _controls.Count ? _controls[number] : null;
        }
    }

    /// <summary>The text box with the keyboard.</summary>
    private TextFrame? Typing =>
        _focusedEdit == IntPtr.Zero ? null : _controls.Find(control => control is TextFrame frame && frame.Edit == _focusedEdit) as TextFrame;

    private int FocusOf(int number)
    {
        int onPage = _controls.Count - FooterButtons;
        return number < onPage ? number : OnFooter + number - onPage;
    }

    private IEnumerable<IntPtr> TextBoxes => _controls.OfType<TextFrame>().Select(frame => frame.Edit);

    /// <summary>
    /// Makes the controls of the page anew. What is chosen in the text boxes, or
    /// where their caret is, stays the same.
    /// </summary>
    private void BuildAgain()
    {
        (int Start, int End)[] chosen = [.. TextBoxes.Select(ChosenIn)];
        BuildPage();

        foreach ((IntPtr edit, (int start, int end)) in TextBoxes.Zip(chosen))
        {
            NativeMethods.SendMessageW(edit, EmSetSel, start, end);
            NativeMethods.SendMessageW(edit, EmScrollCaret, 0, 0);
        }
    }

    private static (int Start, int End) ChosenIn(IntPtr edit)
    {
        int start = 0;
        int end = 0;
        NativeMethods.SendMessageW(edit, EmGetSel, (IntPtr)(&start), (IntPtr)(&end));
        return (start, end);
    }

    /// <summary>
    /// The keyboard goes to what was clicked. Its line is for those who use the
    /// keys.
    /// </summary>
    private void FocusClicked(Control? control) => _focus = control is null ? OnPages : FocusOf(_controls.IndexOf(control));

    /// <summary>
    /// Has the text box with the keyboard get it from Windows too. Everything
    /// else leaves it with the window.
    /// </summary>
    private void PassFocus() => NativeMethods.SetFocus(Focused is TextFrame frame ? frame.Edit : _hwnd);

    /// <summary>
    /// After the controls were made anew, the keyboard is where it was. If there
    /// is nothing any more, it goes to the stop before.
    /// </summary>
    private void KeepFocus()
    {
        // A button may be gray now, and still be the one that was pressed.
        bool isThere = _focus < _controls.Count - FooterButtons && Focused is { IsStop: true } or Button;

        if (IsOnPage && !isThere)
        {
            _focus = Stops().FindLast(stop => stop < _focus);
        }

        // Not while another window has it.
        IntPtr now = GetFocus();

        if (now == _hwnd || IsChild(_hwnd, now))
        {
            PassFocus();
        }
    }

    /// <summary>
    /// The controls that share a stop with this one, as the first and the number
    /// of them: the themes, or the align buttons.
    /// </summary>
    private (int First, int Count) GroupOf(int number)
    {
        bool IsIn(int other) => other >= 0 && other < _controls.Count && _controls[number].SharesStopWith(_controls[other]);

        int first = number;
        int after = number + 1;

        while (IsIn(first - 1))
        {
            first--;
        }

        while (IsIn(after))
        {
            after++;
        }

        return (first, after - first);
    }

    /// <summary>The control that stands for its group: the one that is chosen, or else the first.</summary>
    private int StopOf(int number)
    {
        (int first, int count) = GroupOf(number);
        int chosen = _controls.FindIndex(first, count, control => control.IsChosen);
        return chosen >= 0 ? chosen : first;
    }

    /// <summary>Where the Tab key stops.</summary>
    private List<int> Stops()
    {
        List<int> stops = [OnPages];

        for (int number = 0; number < _controls.Count; number++)
        {
            if (_controls[number].IsStop && StopOf(number) == number)
            {
                stops.Add(FocusOf(number));
            }
        }

        return stops;
    }

    /// <summary>Goes to the next stop, or back to the one before, and around.</summary>
    private void Step(bool isBack)
    {
        List<int> stops = Stops();
        int here = IsOnPage ? StopOf(_focus) : _focus;
        int next = isBack ? stops.FindLastIndex(stop => stop < here) : stops.FindIndex(stop => stop > here);
        _focus = next >= 0 ? stops[next] : isBack ? stops[^1] : OnPages;
        PassFocus();

        // As everywhere in Windows, typing then takes the place of the text.
        if (Typing is { HasLines: false } frame)
        {
            NativeMethods.SendMessageW(frame.Edit, EmSetSel, 0, -1);
        }
    }

    /// <summary>
    /// Opens a page. On the page before, the keyboard goes to the first thing on
    /// this one.
    /// </summary>
    private void GoTo(int number)
    {
        int before = PageNumber;
        NativeMethods.Rect marker = PageMarker();
        bool wasOnPage = IsOnPage;

        if (wasOnPage)
        {
            _focus = OnPages;
        }

        _page = Pages[number].Page;
        _status = null;
        BuildPage();

        if (wasOnPage)
        {
            Step(isBack: false);
        }

        if (number != before)
        {
            SlidePage(marker);
        }
    }

    /// <summary>
    /// Whether a key that came to the window or to one of its text boxes meant
    /// something here, and nothing more is to be done about it.
    /// </summary>
    private bool OnKey(int key, bool control, bool shift, bool alt, bool isRepeat)
    {
        if (!isRepeat)
        {
            ForgetRefusal();
        }

        if (alt || (control && key != NativeMethods.VkTab))
        {
            return false;
        }

        TextFrame? typing = Typing;
        (NativeMethods.Rect area, int radius) = LineNow();
        (Page, NativeMethods.Rect, int)? line = _showsFocus ? (_page, area, radius) : null;

        switch (key)
        {
            case NativeMethods.VkTab when control:
                GoTo((PageNumber + (shift ? Pages.Length - 1 : 1)) % Pages.Length);
                break;

            case NativeMethods.VkTab:
                Step(shift);
                break;

            case NativeMethods.VkReturn when typing is { HasLines: true }:
            case NativeMethods.VkSpace when typing is not null:
                return false;

            case NativeMethods.VkEscape or NativeMethods.VkReturn or NativeMethods.VkSpace when isRepeat:
                // One that is held down has done its work, here or elsewhere.
                break;

            case NativeMethods.VkEscape:
                Close();
                break;

            case NativeMethods.VkReturn or NativeMethods.VkSpace:
                Press(isEnter: key == NativeMethods.VkReturn);
                break;

            default:
                if (typing is not null || !Lead(key, shift))
                {
                    return false;
                }

                break;
        }

        // Without a window this would paint every window there is.
        if (_hwnd != IntPtr.Zero)
        {
            ShowLine(line);
        }

        return true;
    }

    /// <summary>
    /// Space presses what has the keyboard. Enter does the same to a button and
    /// means OK elsewhere.
    /// </summary>
    private void Press(bool isEnter)
    {
        Control? control = Focused;

        if (control is null)
        {
            Step(isBack: false);
        }
        else if (isEnter && !control.TakesEnter)
        {
            Accept();
        }
        else if (control.Enabled)
        {
            control.Click(-1);
        }
    }

    /// <summary>
    /// Follows an arrow, Home, End, Page Up or Page Down. False when it means
    /// nothing where the keyboard is.
    /// </summary>
    private bool Lead(int key, bool isShifted)
    {
        if (Focused is Control control)
        {
            return control.Lead(key, isShifted);
        }

        int here = PageNumber;

        if (Led(key, here, Pages.Length) is not int page)
        {
            return false;
        }

        if (key == NativeMethods.VkRight)
        {
            Step(isBack: false);
        }
        else if (key != NativeMethods.VkLeft && page != here)
        {
            GoTo(page);
        }

        return true;
    }

    /// <summary>Moves the keyboard among controls that share a stop.</summary>
    private bool LeadInGroup(int key)
    {
        (int first, int count) = GroupOf(_focus);

        if (Led(key, _focus - first, count) is not int to)
        {
            return false;
        }

        _focus = first + to;
        return true;
    }

    /// <summary>
    /// The line around what has the keyboard as it is drawn, and how round its
    /// corners are. The text boxes have one of their own.
    /// </summary>
    private (NativeMethods.Rect Area, int Radius)? FocusLine() => Focused is TextFrame && !IsLineOnItsWay ? null : LineNow();

    /// <summary>Where the line around what has the keyboard belongs.</summary>
    private (NativeMethods.Rect Area, int Radius) FocusPlace() => Focused is Control control ? control.FocusPlace() : (PageMarker(), Scale(6));

    /// <summary>A place with some space around it, or taken from it where that is less than none.</summary>
    private static NativeMethods.Rect Around(NativeMethods.Rect area, int x, int y) =>
        Rect(area.Left - x, area.Top - y, area.Right + x, area.Bottom + y);

    [DllImport("user32.dll")]
    private static extern IntPtr GetFocus();

    [DllImport("user32.dll")]
    private static extern bool IsChild(IntPtr parent, IntPtr window);
}
