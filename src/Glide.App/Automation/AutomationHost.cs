using System.Runtime.InteropServices.Marshalling;
using Glide.App.Win32;
using Glide.Core.Settings;
using Glide.Core.Ui;

namespace Glide.App.Automation;

/// <summary>What a client wants done with a part of a window.</summary>
internal enum Act
{
    Press,
    Switch,
    Choose,
    Focus,

    /// <summary>Scrolls a row into view.</summary>
    Reveal,
}

/// <summary>A window that can say what is in it.</summary>
internal interface IDescribed
{
    IntPtr Handle { get; }

    Tree Describe();

    /// <summary>False when that is not possible.</summary>
    bool Do(PartId id, Act act);

    /// <summary>Puts a text in the search line.</summary>
    bool Write(string text) => false;

    /// <summary>Selects a part of the text there.</summary>
    void Mark(int start, int end)
    {
    }

    /// <summary>Where a part of that text is.</summary>
    Box Span(int start, int end) => default;

    /// <summary>The place in that text at a distance from the left edge.</summary>
    int IndexAt(int x) => 0;
}

/// <summary>
/// Answers screen readers, through UI Automation. Both windows are painted, so
/// Windows itself finds nothing in them.
///
/// Nothing happens until a program asks a window what is in it. From then on
/// the window looks after its messages whether there is something to tell. It
/// does so in a message of its own, so that typing goes on first.
/// </summary>
internal sealed unsafe class AutomationHost(IDescribed window)
{
    private const uint WmGetObject = 0x003D;
    private const uint WmTell = 0x8000 + 8;
    private const uint WmPress = 0x8000 + 9;
    private const int RootObjectId = -25;

    private const int ToggleStateId = 30086;
    private const int ValueId = 30045;

    // Whether anyone has ever asked, and whether a message to tell what is new
    // is on its way.
    private bool _isAsked;
    private bool _isTelling;

    /// <summary>What the window is like, until its next message.</summary>
    private Tree? _tree;

    /// <summary>What its clients know.</summary>
    private Tree _told = new();

    // What a client pressed. That may open a menu or a window, and the client
    // is not to wait for them.
    private PartId? _pressed;

    /// <summary>The window, or an error for the client when it is no more.</summary>
    public IDescribed Window => _isGone ? throw UiaNative.Error(UiaNative.ElementNotAvailable) : window;

    private bool _isGone;

    public Tree Look() => _tree ??= Window.Describe();

    /// <summary>Takes the messages that are about screen readers.</summary>
    public IntPtr? Handle(uint message, IntPtr wParam, IntPtr lParam)
    {
        switch (message)
        {
            case WmGetObject when unchecked((int)lParam.ToInt64()) == RootObjectId:
                if (!_isAsked)
                {
                    _isAsked = true;
                    LookAgain(0);
                }

                return UiaNative.UiaReturnRawElementProvider(window.Handle, wParam, lParam, new Element(this, PartId.Window));

            case WmTell:
                _isTelling = false;
                Tell();
                return IntPtr.Zero;

            case WmPress:
                if (_pressed is PartId id)
                {
                    _pressed = null;
                    window.Do(id, Act.Press);
                    LookAgain(message);
                }

                return IntPtr.Zero;

            case NativeMethods.WmDestroy when _isAsked:
                // So Windows lets go of all objects of a window.
                _isAsked = false;
                _isGone = true;
                _tree = null;
                UiaNative.UiaReturnRawElementProvider(window.Handle, 0, 0, null);
                return null;

            default:
                return null;
        }
    }

    /// <summary>
    /// The window may not be like it was any more, after a message or after what
    /// a client did.
    /// </summary>
    public void LookAgain(uint after)
    {
        if (!_isAsked)
        {
            return;
        }

        _tree = null;

        if (after is not (WmTell or WmGetObject or NativeMethods.WmPaint or NativeMethods.WmEraseBkgnd or NativeMethods.WmMouseMove or WmNcHitTest or WmSetCursor) && !_isTelling)
        {
            _isTelling = true;
            NativeMethods.PostMessageW(window.Handle, WmTell, 0, 0);
        }
    }

    private const uint WmNcHitTest = 0x0084;
    private const uint WmSetCursor = 0x0020;

    /// <summary>Presses a part later, when the client has its answer.</summary>
    public void Press(PartId id)
    {
        _pressed = id;
        NativeMethods.PostMessageW(Window.Handle, WmPress, 0, 0);
    }

    private void Tell()
    {
        if (!UiaNative.UiaClientsAreListening())
        {
            _told = new Tree();
            return;
        }

        Tree tree = Look();

        foreach (Change change in Access.Changes(ref _told, tree))
        {
            int result = Raise(tree, change);

            if (result < 0)
            {
                AppLog.Write($"a screen reader could not be told: 0x{result:X8}");
            }
        }
    }

    private int Raise(Tree tree, Change change)
    {
        const int FocusChanged = 20005;
        const int ElementSelected = 20012;
        const int SelectionChanged = 20014;
        const int TextChanged = 20015;
        const int ChildrenInvalidated = 2;

        switch (change)
        {
            case Change.Focus(PartId id):
                // For a text box Windows says so itself.
                if (tree.Find(id) is not Part part || part.Role == Role.TextBox)
                {
                    return 0;
                }

                var element = new Element(this, id);
                int selected = part.State is PartState.Chosen(true) ? UiaNative.UiaRaiseAutomationEvent(element, ElementSelected) : 0;
                return selected < 0 ? selected : UiaNative.UiaRaiseAutomationEvent(element, FocusChanged);

            case Change.Structure:
                int none = 0;
                return UiaNative.UiaRaiseStructureChangedEvent(new Element(this, PartId.Window), ChildrenInvalidated, &none, 0);

            case Change.On(PartId id, bool isOn):
                return Raise(id, ToggleStateId, ComVariant.Create(isOn ? 0 : 1), ComVariant.Create(isOn ? 1 : 0));

            case Change.Value(PartId id, string text):
                return Raise(id, ValueId, default, ComVariant.Create(text));

            case Change.Typed or Change.Caret:
                Part? line = tree.Parts.FirstOrDefault(part => part.Role == Role.Edit);
                int what = change is Change.Typed ? TextChanged : SelectionChanged;
                return line is null ? 0 : UiaNative.UiaRaiseAutomationEvent(new Element(this, line.Id), what);

            case Change.Say(Saying saying):
                const int ActionCompleted = 2;
                const int Other = 4;
                const int MostRecent = 3;

                // A newer text takes the place of one on the same matter that
                // was not read yet.
                var from = new Element(this, tree.Find(saying.Id) is null ? PartId.Window : saying.Id);
                int kind = saying.Kind == SayKind.Done ? ActionCompleted : Other;
                return UiaNative.UiaRaiseNotificationEvent(from, kind, MostRecent, saying.Text ?? string.Empty, $"Glide.{saying.Id.Kind}.{saying.Id.Number}");

            default:
                return 0;
        }
    }

    private int Raise(PartId id, int property, ComVariant old, ComVariant now)
    {
        int result = UiaNative.UiaRaiseAutomationPropertyChangedEvent(new Element(this, id), property, &old, &now);
        now.Dispose();
        return result;
    }
}
