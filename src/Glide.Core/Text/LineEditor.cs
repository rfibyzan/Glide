namespace Glide.Core.Text;

/// <summary>
/// The text, caret and selection of a single-line input, with the editing
/// rules of a Windows edit box: typing replaces the selection, Ctrl moves and
/// deletes by word, Shift extends the selection. Positions never fall inside
/// a surrogate pair. Holds no UI; the window draws it and feeds it keys.
/// </summary>
public sealed class LineEditor
{
    private readonly int _maxLength;
    private string _text = string.Empty;

    public LineEditor(int maxLength)
    {
        ArgumentOutOfRangeException.ThrowIfNegativeOrZero(maxLength);
        _maxLength = maxLength;
    }

    public string Text => _text;

    /// <summary>Where the caret is, between 0 and <see cref="Text"/>.Length.</summary>
    public int Caret { get; private set; }

    /// <summary>The fixed end of the selection; equals <see cref="Caret"/> when nothing is selected.</summary>
    public int Anchor { get; private set; }

    public int SelectionStart => Math.Min(Caret, Anchor);

    public int SelectionEnd => Math.Max(Caret, Anchor);

    public bool HasSelection => Caret != Anchor;

    public string SelectedText => _text[SelectionStart..SelectionEnd];

    /// <summary>Replaces the whole text and puts the caret at its end.</summary>
    public void SetText(string text)
    {
        _text = text.Length <= _maxLength ? text : Trim(text, _maxLength);
        Caret = Anchor = _text.Length;
    }

    public void SelectAll()
    {
        Anchor = 0;
        Caret = _text.Length;
    }

    /// <summary>Moves the caret to <paramref name="position"/>; with <paramref name="extend"/> the selection grows to it.</summary>
    public void MoveTo(int position, bool extend)
    {
        Caret = Snap(Math.Clamp(position, 0, _text.Length));
        if (!extend)
        {
            Anchor = Caret;
        }
    }

    /// <summary>
    /// One step left or right. Without Shift a selection collapses to the side
    /// the arrow points at, as in an edit box, instead of moving past it.
    /// </summary>
    public void Move(int direction, bool byWord, bool extend)
    {
        if (!extend && HasSelection && !byWord)
        {
            MoveTo(direction < 0 ? SelectionStart : SelectionEnd, extend: false);
            return;
        }

        int target = direction < 0
            ? (byWord ? PreviousWordStart(Caret) : PreviousPosition(Caret))
            : (byWord ? NextWordStart(Caret) : NextPosition(Caret));

        MoveTo(target, extend);
    }

    public void Home(bool extend) => MoveTo(0, extend);

    public void End(bool extend) => MoveTo(_text.Length, extend);

    /// <summary>Selects the word (or run of punctuation or spaces) under <paramref name="position"/>.</summary>
    public void SelectWordAt(int position)
    {
        if (_text.Length == 0)
        {
            return;
        }

        int at = Math.Clamp(position, 0, _text.Length);

        // A click past the last character belongs to the last word.
        int probe = at == _text.Length ? at - 1 : at;
        CharClass kind = Classify(_text[probe]);

        int start = probe;
        while (start > 0 && Classify(_text[start - 1]) == kind)
        {
            start--;
        }

        int end = probe + 1;
        while (end < _text.Length && Classify(_text[end]) == kind)
        {
            end++;
        }

        Anchor = Snap(start);
        Caret = Snap(end);
    }

    /// <summary>Types <paramref name="value"/> over the selection. Returns false when nothing changed.</summary>
    public bool Insert(string value)
    {
        int room = _maxLength - (_text.Length - (SelectionEnd - SelectionStart));
        if (room <= 0 && !HasSelection)
        {
            return false;
        }

        string fitted = value.Length <= room ? value : Trim(value, Math.Max(0, room));
        if (fitted.Length == 0 && !HasSelection)
        {
            return false;
        }

        int start = SelectionStart;
        _text = string.Concat(_text.AsSpan(0, start), fitted, _text.AsSpan(SelectionEnd));
        Caret = Anchor = start + fitted.Length;
        return true;
    }

    /// <summary>Backspace: the selection, else the character or (with Ctrl) the word before the caret.</summary>
    public bool DeleteBackward(bool byWord)
    {
        if (!HasSelection)
        {
            if (Caret == 0)
            {
                return false;
            }

            Anchor = byWord ? PreviousWordStart(Caret) : PreviousPosition(Caret);
        }

        return DeleteSelection();
    }

    /// <summary>Delete: the selection, else the character or (with Ctrl) the word after the caret.</summary>
    public bool DeleteForward(bool byWord)
    {
        if (!HasSelection)
        {
            if (Caret == _text.Length)
            {
                return false;
            }

            Anchor = byWord ? NextWordStart(Caret) : NextPosition(Caret);
        }

        return DeleteSelection();
    }

    public bool DeleteSelection()
    {
        if (!HasSelection)
        {
            return false;
        }

        int start = SelectionStart;
        _text = string.Concat(_text.AsSpan(0, start), _text.AsSpan(SelectionEnd));
        Caret = Anchor = start;
        return true;
    }

    private int PreviousPosition(int from) => from <= 0 ? 0 : Snap(from - 1);

    private int NextPosition(int from)
    {
        if (from >= _text.Length)
        {
            return _text.Length;
        }

        return char.IsHighSurrogate(_text[from]) && from + 1 < _text.Length && char.IsLowSurrogate(_text[from + 1])
            ? from + 2
            : from + 1;
    }

    /// <summary>Ctrl+Left: back over spaces, then to the start of the word or punctuation run before them.</summary>
    private int PreviousWordStart(int from)
    {
        int i = from;
        while (i > 0 && Classify(_text[i - 1]) == CharClass.Space)
        {
            i--;
        }

        if (i == 0)
        {
            return 0;
        }

        CharClass kind = Classify(_text[i - 1]);
        while (i > 0 && Classify(_text[i - 1]) == kind)
        {
            i--;
        }

        return Snap(i);
    }

    /// <summary>Ctrl+Right: past the current word or punctuation run, then past the spaces after it.</summary>
    private int NextWordStart(int from)
    {
        int i = from;
        if (i < _text.Length && Classify(_text[i]) != CharClass.Space)
        {
            CharClass kind = Classify(_text[i]);
            while (i < _text.Length && Classify(_text[i]) == kind)
            {
                i++;
            }
        }

        while (i < _text.Length && Classify(_text[i]) == CharClass.Space)
        {
            i++;
        }

        return Snap(i);
    }

    /// <summary>Moves a position that splits a surrogate pair to the pair's start.</summary>
    private int Snap(int position)
    {
        return position > 0 && position < _text.Length &&
               char.IsLowSurrogate(_text[position]) && char.IsHighSurrogate(_text[position - 1])
            ? position - 1
            : position;
    }

    private static string Trim(string value, int length)
    {
        if (length <= 0)
        {
            return string.Empty;
        }

        // Never cut a surrogate pair in half.
        return char.IsHighSurrogate(value[length - 1]) ? value[..(length - 1)] : value[..length];
    }

    internal enum CharClass
    {
        Space,
        Word,
        Punctuation,
    }

    internal static CharClass Classify(char c) =>
        char.IsWhiteSpace(c) ? CharClass.Space
        : char.IsLetterOrDigit(c) || char.IsSurrogate(c) || c == '_' ? CharClass.Word
        : CharClass.Punctuation;
}
