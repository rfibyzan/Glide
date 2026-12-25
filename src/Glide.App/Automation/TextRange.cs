using System.Runtime.InteropServices.Marshalling;
using Glide.Core.Settings;
using Glide.Core.Ui;

namespace Glide.App.Automation;

/// <summary>
/// A piece of the text in the search line, which a screen reader moves along to
/// read by character or word.
/// </summary>
[GeneratedComClass]
internal sealed unsafe partial class TextRange(AutomationHost host, PartId id, int start, int end) : ITextRangeProvider
{
    private const int InvalidArgument = unchecked((int)0x80070057);
    private const int StartPoint = 0;

    private int _start = start;
    private int _end = end;

    /// <summary>The text as it is now.</summary>
    private string Text => host.Look().Line?.Text ?? throw UiaNative.Error(UiaNative.ElementNotAvailable);

    /// <summary>The range. The text may have become shorter since it was made.</summary>
    private (int Start, int End) Within(string text)
    {
        int end = Math.Min(_end, text.Length);
        return (Math.Min(_start, end), end);
    }

    private static TextUnit UnitOf(int unit) => unit switch
    {
        0 => TextUnit.Character,
        2 => TextUnit.Word,

        // There is one line, all of one format.
        _ => TextUnit.All,
    };

    private static TextRange Ours(ITextRangeProvider? range) => range as TextRange ?? throw UiaNative.Error(InvalidArgument);

    private int EndPoint(int which) => which == StartPoint ? _start : _end;

    /// <summary>One end goes somewhere, and takes the other along when it passes it.</summary>
    private void SetEnd(int which, int to, int start, int end) =>
        (_start, _end) = which == StartPoint ? (to, Math.Max(end, to)) : (Math.Min(start, to), to);

    ITextRangeProvider ITextRangeProvider.Clone() => new TextRange(host, id, _start, _end);

    bool ITextRangeProvider.Compare(ITextRangeProvider? other)
    {
        TextRange range = Ours(other);
        return range.IsOf(host) && (range._start, range._end) == (_start, _end);
    }

    private bool IsOf(AutomationHost other) => host == other;

    int ITextRangeProvider.CompareEndpoints(int which, ITextRangeProvider? other, int ofOther) =>
        Math.Sign(EndPoint(which) - Ours(other).EndPoint(ofOther));

    void ITextRangeProvider.ExpandToEnclosingUnit(int unit)
    {
        string text = Text;
        (_start, _end) = Reading.Around(text, Within(text).Start, UnitOf(unit));
    }

    ITextRangeProvider? ITextRangeProvider.FindAttribute(int attribute, ComVariant* value, bool isBack) => null;

    ITextRangeProvider? ITextRangeProvider.FindText(string? wanted, bool isBack, bool ignoresCase)
    {
        if (string.IsNullOrEmpty(wanted))
        {
            throw UiaNative.Error(InvalidArgument);
        }

        string text = Text;
        (int start, int end) = Within(text);
        ReadOnlySpan<char> piece = text.AsSpan(start, end - start);
        StringComparison how = ignoresCase ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal;
        int found = isBack ? piece.LastIndexOf(wanted, how) : piece.IndexOf(wanted, how);
        return found < 0 ? null : new TextRange(host, id, start + found, start + found + wanted.Length);
    }

    void ITextRangeProvider.GetAttributeValue(int attribute, ComVariant* value)
    {
        *value = default;
        UiaNative.Check(UiaNative.UiaGetReservedNotSupportedValue(out nint none));
        *value = ComVariant.CreateRaw(System.Runtime.InteropServices.VarEnum.VT_UNKNOWN, none);
    }

    nint ITextRangeProvider.GetBoundingRectangles()
    {
        (int start, int end) = Within(Text);

        if (start == end)
        {
            return UiaNative.ArrayOf(ReadOnlySpan<double>.Empty);
        }

        Box area = host.Window.Span(start, end);
        UiaRect place = Element.OnScreen(host.Window.Handle, area);
        return UiaNative.ArrayOf([place.Left, place.Top, place.Width, place.Height]);
    }

    IRawElementProviderSimple ITextRangeProvider.GetEnclosingElement() => new Element(host, id);

    string ITextRangeProvider.GetText(int most)
    {
        string text = Text;
        (int start, int end) = Within(text);
        int length = most < 0 ? end - start : Math.Min(most, end - start);
        return text.Substring(start, length);
    }

    int ITextRangeProvider.Move(int unit, int count)
    {
        string text = Text;
        (int start, int end) = Within(text);
        (_start, _end, int made) = Reading.Move(text, start, end, UnitOf(unit), count);
        return made;
    }

    int ITextRangeProvider.MoveEndpointByUnit(int which, int unit, int count)
    {
        string text = Text;
        (int start, int end) = Within(text);
        (int to, int made) = Reading.Step(text, which == StartPoint ? start : end, UnitOf(unit), count);
        SetEnd(which, to, start, end);
        return made;
    }

    void ITextRangeProvider.MoveEndpointByRange(int which, ITextRangeProvider? other, int ofOther) =>
        SetEnd(which, Ours(other).EndPoint(ofOther), _start, _end);

    void ITextRangeProvider.Select()
    {
        (int start, int end) = Within(Text);
        host.Window.Mark(start, end);
        host.LookAgain(0);
    }

    void ITextRangeProvider.AddToSelection() => throw UiaNative.Error(UiaNative.InvalidOperation);

    void ITextRangeProvider.RemoveFromSelection() => throw UiaNative.Error(UiaNative.InvalidOperation);

    void ITextRangeProvider.ScrollIntoView(bool isAtTop)
    {
    }

    nint ITextRangeProvider.GetChildren() => UiaNative.ArrayOf();
}
