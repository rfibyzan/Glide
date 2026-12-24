using Glide.App.Automation;
using Glide.App.Win32;
using Glide.Core.Search;
using Glide.Core.Settings;
using Glide.Core.Ui;

namespace Glide.App.Ui;

/// <summary>
/// What a screen reader finds in the search window and the bars, and what it
/// may do there.
/// </summary>
internal sealed partial class SearchWindow
{
    private static readonly PartId EditId = new(1, 0, 0);
    private static readonly PartId FilterId = new(2, 0, 0);
    private static readonly PartId SettingsId = new(3, 0, 0);
    private static readonly PartId NoticeId = new(4, 0, 0);

    // What stands in place of the results.
    private static readonly PartId MessageId = new(5, 0, 0);
    private static readonly PartId ListId = new(6, 0, 0);
    private static readonly PartId FooterId = new(7, 0, 0);

    // Followed by the number of the list and that of the row in it.
    private const int RowId = 8;

    // Only said: the first result, and what was copied.
    private static readonly PartId ResultsId = new(9, 0, 0);
    private static readonly PartId CopiedId = new(10, 0, 0);

    private readonly AutomationHost _automation;

    // Counts the lists, so that no row is taken for one of another list.
    private int _list;

    // Whether the keys go along the rows. A letter brings them back to the text.
    private bool _isOnRow;

    IntPtr IDescribed.Handle => _hwnd;

    Tree IDescribed.Describe()
    {
        NativeMethods.GetClientRect(_hwnd, out NativeMethods.Rect client);
        int header = HeaderTop(client.Height);
        bool isResting = _docked && _passive;
        string text = _query;
        var line = new Line(text, _editor.Caret, _editor.Anchor);

        Box Across(int left, int right) => new(left, header, right, header + HeaderHeight);

        List<Part> parts =
        [
            new Part { Role = Role.Window, Name = "Glide", Area = Box.At(0, 0, client.Width, client.Height) },
            new Part
            {
                Id = EditId,
                Role = Role.Edit,
                Name = SearchHint,
                Area = Across(_textLeft, Math.Max(_textRight, _textLeft)),
                State = new PartState.Value(text),
                TakesFocus = true,
            },
        ];
        List<Saying> says = [];

        void AddText(PartId id, string name, Box area) => parts.Add(new Part { Id = id, Role = Role.Text, Name = name, Area = area });

        if (_filterLabel is not null && text.Length > 0)
        {
            string filter = $"Filter: {_filterLabel}";
            says.Add(new Saying(FilterId, filter, SayKind.News));
            AddText(FilterId, filter, Across(_textRight, client.Width - SidePadding));
        }

        if (!IsCompact)
        {
            Box area = Across(client.Width - SidePadding - Scale(30), client.Width);
            parts.Add(new Part { Id = SettingsId, Role = Role.Button, Name = "Options", Area = area, TakesPress = true });
        }

        if (isResting)
        {
            return new Tree { Parts = parts, Line = line };
        }

        int top = ListTop;

        Box NextRow()
        {
            Box area = Box.At(0, top, client.Width, RowHeight);
            top += RowHeight;
            return area;
        }

        if (_notice is not null)
        {
            says.Add(new Saying(NoticeId, _notice, SayKind.News));
            AddText(NoticeId, _notice, NextRow());
        }

        bool isSum = _calculatorResult is not null;
        bool isNothing = _results.Length == 0 && !isSum;
        string? message = !IsReady ? Progress : isNothing && text.Length > 0 && !_searching ? NoMatches : null;
        PartId focus = EditId;

        // What is said of the results waits for those of the text as it is.
        string? results = _searching ? null : string.Empty;

        if (message is not null)
        {
            AddText(MessageId, message, NextRow());
            results = message;
        }
        else if (!isNothing)
        {
            string[] names = isSum ? [$"{_calculatorResult}, {EnterToCopy}"] : [.. _results.Select(result => result.Spoken)];
            AddRows(parts, names, NextRow());

            if (_isOnRow && !isSum)
            {
                focus = new PartId(RowId, _list, _selected);
            }

            if (!_searching)
            {
                results = isSum ? names[0] : $"{names[0]}, 1 of {names.Length}";
            }
        }

        says.Add(new Saying(ResultsId, results, focus == EditId ? SayKind.News : SayKind.Quiet));

        if (_copied is { } copied && CopiedAt(copied.Row) is not null)
        {
            string? name = _calculatorResult ?? (copied.Row < _results.Length ? _results[copied.Row].Name : null);
            says.Add(new Saying(CopiedId, name is null ? null : $"Copied {name}", SayKind.Done));
        }

        if (FooterHeight > 0)
        {
            string keys = string.Join(", ", FooterHints.Split("        ").Select(key => key.Replace("  ", " ")));
            AddText(FooterId, keys, Box.At(0, client.Height - FooterHeight, client.Width, FooterHeight));
        }

        return new Tree { Parts = parts, Focus = GetFocus() == _hwnd ? focus : null, Line = line, Says = says };
    }

    /// <summary>
    /// The list and all its rows, the first of which would be in this place when
    /// the list is at its start.
    /// </summary>
    private void AddRows(List<Part> parts, string[] names, Box first)
    {
        int visible = GetVisibleRowCount();
        Box area = first with { Bottom = first.Top + (Math.Min(names.Length, visible) * first.Height) };
        parts.Add(new Part { Id = ListId, Role = Role.List, Name = "Results", Area = area });

        for (int at = 0; at < names.Length; at++)
        {
            parts.Add(new Part
            {
                Id = new PartId(RowId, _list, at),
                Parent = ListId,
                Role = Role.ListItem,
                Name = names[at],
                Area = Box.At(first.Left, first.Top + ((at - _scrollOffset) * first.Height), first.Width, first.Height),
                State = new PartState.Chosen(at == _selected),
                Place = (at + 1, names.Length),
                IsInView = at >= _scrollOffset && at < _scrollOffset + visible,
                TakesFocus = _calculatorResult is null,
                TakesPress = true,
            });
        }
    }

    bool IDescribed.Do(PartId id, Act act)
    {
        if (!_visible)
        {
            return false;
        }

        if (id == SettingsId && act == Act.Press && !IsCompact)
        {
            ShowOptions();
            return true;
        }

        if (id == EditId && act == Act.Focus)
        {
            _isOnRow = false;
            ForceForeground();
            return true;
        }

        int count = _calculatorResult is null ? _results.Length : 1;

        if (id.Kind != RowId || id.Number != _list || id.Piece < 0 || id.Piece >= count)
        {
            return false;
        }

        switch (act)
        {
            case Act.Press:
                // As with a click on it.
                _selected = id.Piece;
                NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
                OpenSelected();
                return true;

            case Act.Choose or Act.Focus when _calculatorResult is null:
                MoveSelection(id.Piece - _selected);

                if (act == Act.Focus)
                {
                    ForceForeground();
                }

                return true;

            case Act.Choose:
                return true;

            case Act.Reveal:
                _scrollOffset = ListScroll.Reveal(_scrollOffset, id.Piece, GetVisibleRowCount());
                NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
                return true;

            default:
                return false;
        }
    }

    bool IDescribed.Write(string text)
    {
        if (!_visible)
        {
            return false;
        }

        _editor.SetText(text);
        Refresh();
        return true;
    }

    void IDescribed.Mark(int start, int end)
    {
        if (_visible)
        {
            _editor.MoveTo(start, extend: false);
            _editor.MoveTo(end, extend: true);
            ShowCaretChange();
        }
    }

    Box IDescribed.Span(int start, int end)
    {
        NativeMethods.GetClientRect(_hwnd, out NativeMethods.Rect client);
        int[] widths = QueryWidths();
        int right = Math.Max(_textRight, _textLeft);
        int top = HeaderTop(client.Height);

        int At(int index) => Math.Clamp(_textLeft - _textScroll + widths[Math.Min(index, widths.Length - 1)], _textLeft, right);

        return new Box(At(start), top, At(end), top + HeaderHeight);
    }

    int IDescribed.IndexAt(int x) => TextIndexAt(x);
}
