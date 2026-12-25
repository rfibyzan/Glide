using System.Runtime.InteropServices;
using System.Runtime.InteropServices.Marshalling;

namespace Glide.App.Automation;

// The interfaces of UI Automation that Glide answers. The names and the order of
// the methods are those of Windows. What COM would hand out as an array or as
// an object of Windows' own is a plain pointer here.

/// <summary>A place on screen, as UI Automation has it.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct UiaRect
{
    public double Left;
    public double Top;
    public double Width;
    public double Height;
}

[StructLayout(LayoutKind.Sequential)]
internal struct UiaPoint
{
    public double X;
    public double Y;
}

[GeneratedComInterface, Guid("d6dd68d1-86fd-4332-8666-9abedea2d24c")]
internal unsafe partial interface IRawElementProviderSimple
{
    int ProviderOptions();

    [return: MarshalAs(UnmanagedType.Interface)]
    object? GetPatternProvider(int pattern);

    // A ComVariant cannot be returned without turning marshalling off for the
    // whole program.
    void GetPropertyValue(int property, ComVariant* value);

    nint HostRawElementProvider();
}

[GeneratedComInterface, Guid("f7063da8-8359-439c-9297-bbc5299a7d87")]
internal partial interface IRawElementProviderFragment
{
    IRawElementProviderFragment? Navigate(int direction);

    nint GetRuntimeId();

    UiaRect BoundingRectangle();

    nint GetEmbeddedFragmentRoots();

    void SetFocus();

    IRawElementProviderFragmentRoot FragmentRoot();
}

[GeneratedComInterface, Guid("620ce2a5-ab8f-40a9-86cb-de3c75599b58")]
internal partial interface IRawElementProviderFragmentRoot
{
    IRawElementProviderFragment? ElementProviderFromPoint(double x, double y);

    IRawElementProviderFragment? GetFocus();
}

[GeneratedComInterface, Guid("1d5df27c-8947-4425-b8d9-79787bb460b8")]
internal partial interface IRawElementProviderHwndOverride
{
    IRawElementProviderSimple? GetOverrideProviderForHwnd(nint window);
}

[GeneratedComInterface, Guid("54fcb24b-e18e-47a2-b4d3-eccbe77599a2")]
internal partial interface IInvokeProvider
{
    void Invoke();
}

[GeneratedComInterface, Guid("56d00bd0-c4f4-433c-a836-1a52a57e0892")]
internal partial interface IToggleProvider
{
    void Toggle();

    int ToggleState();
}

[GeneratedComInterface, Guid("c7935180-6fb3-4201-b174-7df73adbf64a")]
internal partial interface IValueProvider
{
    void SetValue([MarshalAs(UnmanagedType.LPWStr)] string? value);

    [return: MarshalAs(UnmanagedType.BStr)]
    string Value();

    [return: MarshalAs(UnmanagedType.Bool)]
    bool IsReadOnly();
}

[GeneratedComInterface, Guid("fb8b03af-3bdf-48d4-bd36-1a65793be168")]
internal partial interface ISelectionProvider
{
    nint GetSelection();

    [return: MarshalAs(UnmanagedType.Bool)]
    bool CanSelectMultiple();

    [return: MarshalAs(UnmanagedType.Bool)]
    bool IsSelectionRequired();
}

[GeneratedComInterface, Guid("2acad808-b2d4-452d-a407-91ff1ad167b2")]
internal partial interface ISelectionItemProvider
{
    void Select();

    void AddToSelection();

    void RemoveFromSelection();

    [return: MarshalAs(UnmanagedType.Bool)]
    bool IsSelected();

    IRawElementProviderSimple? SelectionContainer();
}

[GeneratedComInterface, Guid("d847d3a5-cab0-4a98-8c32-ecb45c59ad24")]
internal partial interface IExpandCollapseProvider
{
    void Expand();

    void Collapse();

    int ExpandCollapseState();
}

[GeneratedComInterface, Guid("2360c714-4bf1-4b26-ba65-9b21316127eb")]
internal partial interface IScrollItemProvider
{
    void ScrollIntoView();
}

[GeneratedComInterface, Guid("3589c92c-63f3-4367-99bb-ada653b77cf2")]
internal partial interface ITextProvider
{
    nint GetSelection();

    nint GetVisibleRanges();

    ITextRangeProvider? RangeFromChild(nint child);

    ITextRangeProvider RangeFromPoint(UiaPoint point);

    ITextRangeProvider DocumentRange();

    int SupportedTextSelection();
}

[GeneratedComInterface, Guid("5347ad7b-c355-46f8-aff5-909033582f63")]
internal unsafe partial interface ITextRangeProvider
{
    ITextRangeProvider Clone();

    [return: MarshalAs(UnmanagedType.Bool)]
    bool Compare(ITextRangeProvider? other);

    int CompareEndpoints(int which, ITextRangeProvider? other, int ofOther);

    void ExpandToEnclosingUnit(int unit);

    // Windows passes a value of this size by its address.
    ITextRangeProvider? FindAttribute(int attribute, ComVariant* value, [MarshalAs(UnmanagedType.Bool)] bool isBack);

    ITextRangeProvider? FindText(
        [MarshalAs(UnmanagedType.BStr)] string? wanted,
        [MarshalAs(UnmanagedType.Bool)] bool isBack,
        [MarshalAs(UnmanagedType.Bool)] bool ignoresCase);

    void GetAttributeValue(int attribute, ComVariant* value);

    nint GetBoundingRectangles();

    IRawElementProviderSimple GetEnclosingElement();

    [return: MarshalAs(UnmanagedType.BStr)]
    string GetText(int most);

    int Move(int unit, int count);

    int MoveEndpointByUnit(int which, int unit, int count);

    void MoveEndpointByRange(int which, ITextRangeProvider? other, int ofOther);

    void Select();

    void AddToSelection();

    void RemoveFromSelection();

    void ScrollIntoView([MarshalAs(UnmanagedType.Bool)] bool isAtTop);

    nint GetChildren();
}

/// <summary>What Glide calls of UI Automation. Windows loads it at the first call.</summary>
internal static unsafe partial class UiaNative
{
    private const string Library = "uiautomationcore.dll";

    public const int ElementNotEnabled = unchecked((int)0x80040200);
    public const int ElementNotAvailable = unchecked((int)0x80040201);
    public const int InvalidOperation = unchecked((int)0x80131509);

    private const ushort VtI4 = 3;
    private const ushort VtR8 = 5;
    private const ushort VtUnknown = 13;

    [LibraryImport(Library)]
    public static partial nint UiaReturnRawElementProvider(nint window, nint wParam, nint lParam, IRawElementProviderSimple? provider);

    [LibraryImport(Library)]
    public static partial int UiaHostProviderFromHwnd(nint window, out nint provider);

    [LibraryImport(Library)]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static partial bool UiaClientsAreListening();

    [LibraryImport(Library)]
    public static partial int UiaRaiseAutomationEvent(IRawElementProviderSimple provider, int happening);

    // Windows takes values of this size by their address.
    [LibraryImport(Library)]
    public static partial int UiaRaiseAutomationPropertyChangedEvent(IRawElementProviderSimple provider, int property, ComVariant* old, ComVariant* now);

    [LibraryImport(Library)]
    public static partial int UiaRaiseStructureChangedEvent(IRawElementProviderSimple provider, int kind, int* id, int length);

    [LibraryImport(Library)]
    public static partial int UiaRaiseNotificationEvent(
        IRawElementProviderSimple provider,
        int kind,
        int processing,
        [MarshalAs(UnmanagedType.BStr)] string text,
        [MarshalAs(UnmanagedType.BStr)] string matter);

    [LibraryImport(Library)]
    public static partial int UiaGetReservedNotSupportedValue(out nint value);

    [LibraryImport("oleaut32.dll")]
    private static partial nint SafeArrayCreateVector(ushort type, int first, uint count);

    [LibraryImport("oleaut32.dll")]
    private static partial int SafeArrayPutElement(nint array, int* at, void* item);

    /// <summary>An array for UI Automation to free.</summary>
    public static nint ArrayOf(ReadOnlySpan<int> numbers)
    {
        nint array = SafeArrayCreateVector(VtI4, 0, (uint)numbers.Length);

        for (int at = 0; at < numbers.Length; at++)
        {
            int number = numbers[at];
            Check(SafeArrayPutElement(array, &at, &number));
        }

        return array;
    }

    public static nint ArrayOf(ReadOnlySpan<double> numbers)
    {
        nint array = SafeArrayCreateVector(VtR8, 0, (uint)numbers.Length);

        for (int at = 0; at < numbers.Length; at++)
        {
            double number = numbers[at];
            Check(SafeArrayPutElement(array, &at, &number));
        }

        return array;
    }

    public static nint ArrayOf(params ReadOnlySpan<object> items)
    {
        nint array = SafeArrayCreateVector(VtUnknown, 0, (uint)items.Length);

        for (int at = 0; at < items.Length; at++)
        {
            // The array takes a reference of its own.
            void* item = ComInterfaceMarshaller<object>.ConvertToUnmanaged(items[at]);
            int result = SafeArrayPutElement(array, &at, item);
            ComInterfaceMarshaller<object>.Free(item);
            Check(result);
        }

        return array;
    }

    /// <summary>An error with a number that a client knows.</summary>
    public static COMException Error(int number) => new(null, number);

    public static void Check(int result)
    {
        if (result < 0)
        {
            throw Error(result);
        }
    }
}
