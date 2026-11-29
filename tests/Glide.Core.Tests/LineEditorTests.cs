using Glide.Core.Text;

namespace Glide.Core.Tests;

public sealed class LineEditorTests
{
    private static LineEditor With(string text, int caret, int? anchor = null, int max = 200)
    {
        var editor = new LineEditor(max);
        editor.SetText(text);
        editor.MoveTo(anchor ?? caret, extend: false);
        editor.MoveTo(caret, extend: true);
        return editor;
    }

    [Fact]
    public void SetTextPutsCaretAtEnd()
    {
        var editor = new LineEditor(200);
        editor.SetText("report");

        Assert.Equal(6, editor.Caret);
        Assert.False(editor.HasSelection);
    }

    [Fact]
    public void SelectAllThenBackspaceClears()
    {
        LineEditor editor = With("quarterly report", 16);
        editor.SelectAll();

        Assert.Equal("quarterly report", editor.SelectedText);
        Assert.True(editor.DeleteBackward(byWord: false));
        Assert.Equal(string.Empty, editor.Text);
        Assert.Equal(0, editor.Caret);
    }

    [Fact]
    public void TypingReplacesSelection()
    {
        LineEditor editor = With("quarterly report", caret: 9, anchor: 0);

        editor.Insert("annual");

        Assert.Equal("annual report", editor.Text);
        Assert.Equal(6, editor.Caret);
        Assert.False(editor.HasSelection);
    }

    [Fact]
    public void InsertsAtCaretInTheMiddle()
    {
        LineEditor editor = With("dwnload", 1);

        editor.Insert("o");

        Assert.Equal("download", editor.Text);
        Assert.Equal(2, editor.Caret);
    }

    [Fact]
    public void BackspaceAndDeleteWorkAroundTheCaret()
    {
        LineEditor editor = With("abcd", 2);

        editor.DeleteBackward(byWord: false);
        Assert.Equal("acd", editor.Text);
        Assert.Equal(1, editor.Caret);

        editor.DeleteForward(byWord: false);
        Assert.Equal("ad", editor.Text);
        Assert.Equal(1, editor.Caret);
    }

    [Fact]
    public void NothingToDeleteAtTheEdges()
    {
        Assert.False(With("abc", 0).DeleteBackward(byWord: false));
        Assert.False(With("abc", 3).DeleteForward(byWord: false));
    }

    [Theory]
    [InlineData("pertemuan 10", 12, "pertemuan ")]
    [InlineData("pertemuan 10  ", 14, "pertemuan ")]
    [InlineData(@"C:\Users\Asus", 13, @"C:\Users\")]
    [InlineData(@"C:\Users\", 9, @"C:\Users")]
    [InlineData("word", 4, "")]
    public void CtrlBackspaceDeletesTheWordBefore(string text, int caret, string expected)
    {
        LineEditor editor = With(text, caret);

        editor.DeleteBackward(byWord: true);

        Assert.Equal(expected, editor.Text);
    }

    [Fact]
    public void CtrlDeleteDeletesTheWordAfterAndItsSpaces()
    {
        LineEditor editor = With("one two three", 4);

        editor.DeleteForward(byWord: true);

        Assert.Equal("one three", editor.Text);
    }

    [Fact]
    public void WordMovesStopAtWordStarts()
    {
        LineEditor editor = With("one two three", 13);

        editor.Move(-1, byWord: true, extend: false);
        Assert.Equal(8, editor.Caret);
        editor.Move(-1, byWord: true, extend: false);
        Assert.Equal(4, editor.Caret);

        editor.Move(1, byWord: true, extend: false);
        Assert.Equal(8, editor.Caret);
        editor.Move(1, byWord: true, extend: false);
        Assert.Equal(13, editor.Caret);
    }

    [Fact]
    public void ShiftArrowsExtendAndArrowsCollapse()
    {
        LineEditor editor = With("abcdef", 2);

        editor.Move(1, byWord: false, extend: true);
        editor.Move(1, byWord: false, extend: true);
        Assert.Equal("cd", editor.SelectedText);

        editor.Move(-1, byWord: false, extend: false);
        Assert.False(editor.HasSelection);
        Assert.Equal(2, editor.Caret);
    }

    [Fact]
    public void ShiftHomeSelectsToTheStart()
    {
        LineEditor editor = With("abcdef", 4);

        editor.Home(extend: true);

        Assert.Equal("abcd", editor.SelectedText);
    }

    [Theory]
    [InlineData(2, "pertemuan")]
    [InlineData(10, "10")]
    [InlineData(12, "10")]
    public void DoubleClickSelectsTheWord(int position, string expected)
    {
        LineEditor editor = With("pertemuan 10", 0);

        editor.SelectWordAt(position);

        Assert.Equal(expected, editor.SelectedText);
    }

    [Fact]
    public void InsertStopsAtTheLimitButStillReplacesSelection()
    {
        LineEditor editor = With("abcde", 5, max: 6);

        editor.Insert("xyz");
        Assert.Equal("abcdex", editor.Text);
        Assert.False(editor.Insert("q"));

        editor.SelectAll();
        Assert.True(editor.Insert("new"));
        Assert.Equal("new", editor.Text);
    }

    [Fact]
    public void CaretNeverSplitsASurrogatePair()
    {
        string smile = char.ConvertFromUtf32(0x1F600);
        LineEditor editor = With("a" + smile + "b", 4);

        editor.Move(-1, byWord: false, extend: false);
        Assert.Equal(3, editor.Caret);
        editor.Move(-1, byWord: false, extend: false);
        Assert.Equal(1, editor.Caret);

        editor.MoveTo(2, extend: false);
        Assert.Equal(1, editor.Caret);

        editor.MoveTo(3, extend: false);
        editor.DeleteBackward(byWord: false);
        Assert.Equal("ab", editor.Text);
    }
}
