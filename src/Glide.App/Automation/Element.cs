using System.Runtime.InteropServices;
using System.Runtime.InteropServices.Marshalling;
using Glide.App.Win32;
using Glide.Core.Settings;
using Glide.Core.Ui;

namespace Glide.App.Automation;

/// <summary>
/// A part of a window as UI Automation sees it. It only knows which part it is,
/// and looks up the rest whenever it is asked. The calls come on the thread of
/// the window, which <c>UseComThreading</c> asks for.
/// </summary>
[GeneratedComClass]
internal sealed unsafe partial class Element(AutomationHost host, PartId id) :
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot,
    IRawElementProviderHwndOverride,
    IInvokeProvider,
    IToggleProvider,
    IValueProvider,
    ISelectionProvider,
    ISelectionItemProvider,
    IExpandCollapseProvider,
    IScrollItemProvider,
    ITextProvider
{
    private Part Here => host.Look().Find(id) ?? throw UiaNative.Error(UiaNative.ElementNotAvailable);

    private Element Other(PartId other) => new(host, other);

    private Element? Other(Part? other) => other is null ? null : Other(other.Id);

    private void Do(Act act)
    {
        _ = Here;
        Finish(host.Window.Do(id, act));
    }

    private void Finish(bool isDone)
    {
        host.LookAgain(0);

        if (!isDone)
        {
            throw UiaNative.Error(UiaNative.InvalidOperation);
        }
    }

    /// <summary>Later, when the client has its answer.</summary>
    private void Press()
    {
        if (!Here.IsEnabled)
        {
            throw UiaNative.Error(UiaNative.ElementNotEnabled);
        }

        host.Press(id);
    }

    /// <summary>Where a part of a window is on screen.</summary>
    internal static UiaRect OnScreen(IntPtr window, Box area)
    {
        var corner = new NativeMethods.Point { X = area.Left, Y = area.Top };
        ClientToScreen(window, ref corner);
        return new UiaRect { Left = corner.X, Top = corner.Y, Width = area.Width, Height = area.Height };
    }

    /// <summary>The other way round.</summary>
    private NativeMethods.Point InWindow(double x, double y)
    {
        var at = new NativeMethods.Point { X = (int)x, Y = (int)y };
        ScreenToClient(host.Window.Handle, ref at);
        return at;
    }

    int IRawElementProviderSimple.ProviderOptions()
    {
        const int ServerSide = 2;
        const int Override = 8;
        const int UseComThreading = 32;

        // Windows would add a title bar with four buttons at places where there
        // are none.
        const int RefuseNonClientSupport = 64;
        const int Options = ServerSide | UseComThreading | RefuseNonClientSupport;
        return host.Look().Find(id) is { Role: Role.TextBox } ? Options | Override : Options;
    }

    object? IRawElementProviderSimple.GetPatternProvider(int pattern)
    {
        Part part = Here;
        bool hasIt = pattern switch
        {
            10000 => part.TakesPress && part.Role != Role.ComboBox, // Invoke
            10001 => part.Role is Role.List or Role.Tab, // Selection
            10002 => part.State is PartState.Value, // Value
            10005 => part.Role == Role.ComboBox, // ExpandCollapse
            10010 => part.State is PartState.Chosen, // SelectionItem
            10014 => part.Role == Role.Edit, // Text
            10015 => part.State is PartState.On, // Toggle
            10017 => part.Role == Role.ListItem, // ScrollItem
            _ => false,
        };
        return hasIt ? this : null;
    }

    void IRawElementProviderSimple.GetPropertyValue(int property, ComVariant* value)
    {
        *value = default;
        Tree tree = host.Look();
        Part part = Here;

        // A text box of Windows says the rest itself.
        bool isOurs = part.Role != Role.TextBox;

        *value = property switch
        {
            30005 => ComVariant.Create(part.Name),
            30013 when part.Help.Length > 0 => ComVariant.Create(part.Help),
            30003 when isOurs => ComVariant.Create(ControlType(part.Role)),
            30008 when isOurs => ComVariant.Create(tree.Focus == id), // HasKeyboardFocus
            30009 when isOurs => ComVariant.Create(part.TakesFocus), // IsKeyboardFocusable
            30010 when isOurs => ComVariant.Create(part.IsEnabled),
            30022 when isOurs => ComVariant.Create(!part.IsInView), // IsOffscreen
            30152 when part.Place is (int at, _) => ComVariant.Create(at), // PositionInSet
            30153 when part.Place is (_, int of) => ComVariant.Create(of), // SizeOfSet
            _ => default,
        };
    }

    private static int ControlType(Role role) => role switch
    {
        Role.Button => 50000,
        Role.CheckBox => 50002,
        Role.ComboBox => 50003,
        Role.Edit or Role.TextBox => 50004,
        Role.Image => 50006,
        Role.ListItem => 50007,
        Role.List => 50008,
        Role.RadioButton => 50013,
        Role.Tab => 50018,
        Role.TabItem => 50019,
        Role.Text => 50020,
        Role.Group => 50026,
        _ => 50032, // Window
    };

    nint IRawElementProviderSimple.HostRawElementProvider()
    {
        Part part = Here;
        IntPtr window = part.Role switch
        {
            Role.Window => host.Window.Handle,
            Role.TextBox => part.Window,
            _ => IntPtr.Zero,
        };

        if (window == IntPtr.Zero)
        {
            return 0;
        }

        UiaNative.Check(UiaNative.UiaHostProviderFromHwnd(window, out nint provider));
        return provider;
    }

    IRawElementProviderFragment? IRawElementProviderFragment.Navigate(int direction)
    {
        const int Parent = 0;
        const int Next = 1;
        const int Previous = 2;
        const int First = 3;
        const int Last = 4;

        Tree tree = host.Look();
        Part part = Here;

        Part? Beside(int by)
        {
            List<Part> around = [.. tree.Children(part.Parent)];
            int to = around.IndexOf(part) + by;
            return to >= 0 && to < around.Count ? around[to] : null;
        }

        return direction switch
        {
            First => Other(tree.Children(id).FirstOrDefault()),
            Last => Other(tree.Children(id).LastOrDefault()),
            _ when id == PartId.Window => null,
            Parent => Other(part.Parent),
            Next => Other(Beside(1)),
            Previous => Other(Beside(-1)),
            _ => null,
        };
    }

    /// <summary>Those of Windows' own windows come from Windows.</summary>
    nint IRawElementProviderFragment.GetRuntimeId()
    {
        const int AppendRuntimeId = 3;
        return id == PartId.Window || Here.Role == Role.TextBox ? 0 : UiaNative.ArrayOf([AppendRuntimeId, id.Kind, id.Number, id.Piece]);
    }

    UiaRect IRawElementProviderFragment.BoundingRectangle()
    {
        Part part = Here;

        if (part.Role != Role.TextBox)
        {
            return part.IsInView ? OnScreen(host.Window.Handle, part.Area) : default;
        }

        return GetWindowRect(part.Window, out NativeMethods.Rect area)
            ? new UiaRect { Left = area.Left, Top = area.Top, Width = area.Width, Height = area.Height }
            : throw UiaNative.Error(UiaNative.ElementNotAvailable);
    }

    nint IRawElementProviderFragment.GetEmbeddedFragmentRoots() => 0;

    void IRawElementProviderFragment.SetFocus() => Do(Act.Focus);

    IRawElementProviderFragmentRoot IRawElementProviderFragment.FragmentRoot() => Other(PartId.Window);

    IRawElementProviderFragment? IRawElementProviderFragmentRoot.ElementProviderFromPoint(double x, double y)
    {
        NativeMethods.Point at = InWindow(x, y);
        return Other(host.Look().At(at.X, at.Y));
    }

    IRawElementProviderFragment? IRawElementProviderFragmentRoot.GetFocus() => host.Look().Focus is PartId focus ? Other(focus) : null;

    IRawElementProviderSimple? IRawElementProviderHwndOverride.GetOverrideProviderForHwnd(nint window) =>
        Other(host.Look().Parts.FirstOrDefault(part => part.Role == Role.TextBox && part.Window == window));

    void IInvokeProvider.Invoke() => Press();

    void IToggleProvider.Toggle() => Do(Act.Switch);

    int IToggleProvider.ToggleState() => Here.State is PartState.On(true) ? 1 : 0;

    void IValueProvider.SetValue(string? value)
    {
        Finish(Here.Role == Role.Edit && host.Window.Write(value ?? string.Empty));
    }

    string IValueProvider.Value() => Here.State is PartState.Value(string text) ? text : string.Empty;

    bool IValueProvider.IsReadOnly() => Here.Role != Role.Edit;

    nint ISelectionProvider.GetSelection()
    {
        Part? chosen = host.Look().Children(Here.Id).FirstOrDefault(part => part.State is PartState.Chosen(true));
        return chosen is null ? UiaNative.ArrayOf() : UiaNative.ArrayOf(Other(chosen.Id));
    }

    bool ISelectionProvider.CanSelectMultiple() => false;

    bool ISelectionProvider.IsSelectionRequired() => true;

    void ISelectionItemProvider.Select() => Do(Act.Choose);

    void ISelectionItemProvider.AddToSelection() => Do(Act.Choose);

    void ISelectionItemProvider.RemoveFromSelection() => throw UiaNative.Error(UiaNative.InvalidOperation);

    bool ISelectionItemProvider.IsSelected() => Here.State is PartState.Chosen(true);

    IRawElementProviderSimple? ISelectionItemProvider.SelectionContainer() =>
        host.Look().Find(Here.Parent) is { Role: Role.List or Role.Tab } list ? Other(list.Id) : null;

    void IExpandCollapseProvider.Expand() => Press();

    /// <summary>While the menu is open, it has the keyboard, and Esc closes it.</summary>
    void IExpandCollapseProvider.Collapse()
    {
    }

    int IExpandCollapseProvider.ExpandCollapseState() => 0;

    void IScrollItemProvider.ScrollIntoView() => Do(Act.Reveal);

    private TextRange Range(int start, int end) => new(host, id, start, end);

    private TextRange Whole() => Range(0, host.Look().Line?.Text.Length ?? 0);

    nint ITextProvider.GetSelection()
    {
        Line line = host.Look().Line ?? new Line(string.Empty, 0, 0);
        return UiaNative.ArrayOf(Range(Math.Min(line.Caret, line.Anchor), Math.Max(line.Caret, line.Anchor)));
    }

    nint ITextProvider.GetVisibleRanges() => UiaNative.ArrayOf(Whole());

    ITextRangeProvider? ITextProvider.RangeFromChild(nint child) => throw UiaNative.Error(UiaNative.InvalidOperation);

    ITextRangeProvider ITextProvider.RangeFromPoint(UiaPoint point)
    {
        int at = host.Window.IndexAt(InWindow(point.X, point.Y).X);
        return Range(at, at);
    }

    ITextRangeProvider ITextProvider.DocumentRange() => Whole();

    int ITextProvider.SupportedTextSelection() => 1;

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool ClientToScreen(IntPtr window, ref NativeMethods.Point point);

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool ScreenToClient(IntPtr window, ref NativeMethods.Point point);

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool GetWindowRect(IntPtr window, out NativeMethods.Rect area);
}
