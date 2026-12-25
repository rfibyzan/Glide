using Glide.Core.Settings;

namespace Glide.Core.Ui;

/// <summary>The number of a part. It stays the same as long as the part is the same thing.</summary>
public readonly record struct PartId(int Kind, int Number, int Piece)
{
    /// <summary>The window itself.</summary>
    public static PartId Window => default;
}

/// <summary>What a part is.</summary>
public enum Role
{
    Window,

    /// <summary>The search line.</summary>
    Edit,
    Text,
    Button,
    CheckBox,
    RadioButton,
    ComboBox,
    List,
    ListItem,
    Tab,
    TabItem,
    Group,
    Image,

    /// <summary>A text box of Windows, which speaks for itself but for its name.</summary>
    TextBox,
}

/// <summary>What a part says of itself besides its name.</summary>
public abstract record PartState
{
    public static readonly PartState None = new Nothing();

    private sealed record Nothing : PartState;

    /// <summary>A switch, or a button that stays down.</summary>
    public sealed record On(bool Is) : PartState;

    /// <summary>One of several, of which one is chosen.</summary>
    public sealed record Chosen(bool Is) : PartState;

    /// <summary>What was chosen or typed.</summary>
    public sealed record Value(string Text) : PartState;
}

/// <summary>Something in a window that a screen reader can find.</summary>
public sealed record Part
{
    public PartId Id { get; init; }

    public PartId Parent { get; init; }

    public Role Role { get; init; }

    public string Name { get; init; } = string.Empty;

    public string Help { get; init; } = string.Empty;

    /// <summary>Where it is in the window.</summary>
    public Box Area { get; init; }

    public PartState State { get; init; } = PartState.None;

    /// <summary>Which one of how many, from 1.</summary>
    public (int At, int Of)? Place { get; init; }

    public bool IsEnabled { get; init; } = true;

    /// <summary>False for a row that a list has to be scrolled to.</summary>
    public bool IsInView { get; init; } = true;

    public bool TakesFocus { get; init; }

    /// <summary>Whether a press does something: opens a result, or what a button says.</summary>
    public bool TakesPress { get; init; }

    /// <summary>That of a text box of Windows.</summary>
    public nint Window { get; init; }
}

/// <summary>The text of the search line, with its caret and the other end of its selection.</summary>
public sealed record Line(string Text, int Caret, int Anchor);

/// <summary>When a text is told.</summary>
public enum SayKind
{
    /// <summary>When it is there, and when it changes.</summary>
    News,

    /// <summary>When it changes.</summary>
    State,

    /// <summary>Like news: something was done.</summary>
    Done,

    /// <summary>Not at all: the focus says it already.</summary>
    Quiet,
}

/// <summary>A text to tell. None while it is not known yet, and empty when there is nothing to tell.</summary>
public sealed record Saying(PartId Id, string? Text, SayKind Kind);

/// <summary>All that a screen reader can know of a window. The window comes first, and every part after the one it is in.</summary>
public sealed record Tree
{
    public IReadOnlyList<Part> Parts { get; init; } = [];

    /// <summary>What has the keyboard, if the window does.</summary>
    public PartId? Focus { get; init; }

    public Line? Line { get; init; }

    public IReadOnlyList<Saying> Says { get; init; } = [];

    public Part? Find(PartId id)
    {
        foreach (Part part in Parts)
        {
            if (part.Id == id)
            {
                return part;
            }
        }

        return null;
    }

    public IEnumerable<Part> Children(PartId id) => Parts.Where(part => part.Parent == id && part.Id != PartId.Window);

    /// <summary>The innermost part at a place in the window.</summary>
    public Part? At(int x, int y) => Parts.LastOrDefault(part =>
        part.IsInView && x >= part.Area.Left && x < part.Area.Right && y >= part.Area.Top && y < part.Area.Bottom);
}

/// <summary>Something to tell a screen reader.</summary>
public abstract record Change
{
    public sealed record Focus(PartId Id) : Change;

    /// <summary>There are other parts than before.</summary>
    public sealed record Structure : Change;

    public sealed record On(PartId Id, bool Is) : Change;

    public sealed record Value(PartId Id, string Text) : Change;

    /// <summary>The text of the search line.</summary>
    public sealed record Typed : Change;

    /// <summary>The caret or the selection in it.</summary>
    public sealed record Caret : Change;

    public sealed record Say(Saying Told) : Change;
}

public static class Access
{
    /// <summary>
    /// What to tell of a window that is like <paramref name="now"/>, to someone
    /// who knows <paramref name="told"/>. After this they know. Without the
    /// keyboard a window tells nothing, and starts anew when it has it again.
    /// </summary>
    public static List<Change> Changes(ref Tree told, Tree now)
    {
        List<Change> changes = [];
        Tree before = told;

        if (now.Focus is not PartId focus)
        {
            told = new Tree();
            return changes;
        }

        Saying?[] said = [.. now.Says.Select(saying => before.Says.FirstOrDefault(old => old.Id == saying.Id))];
        told = now with { Says = [.. now.Says.Zip(said, (saying, old) => saying with { Text = saying.Text ?? old?.Text })] };

        if (before.Parts.Count > 0 && !before.Parts.Select(part => part.Id).SequenceEqual(now.Parts.Select(part => part.Id)))
        {
            changes.Add(new Change.Structure());
        }

        foreach (Part part in now.Parts)
        {
            if (part.State is PartState.On or PartState.Value && before.Find(part.Id) is Part old && old.State != part.State)
            {
                changes.Add(part.State is PartState.On state
                    ? new Change.On(part.Id, state.Is)
                    : new Change.Value(part.Id, ((PartState.Value)part.State).Text));
            }
        }

        if (before.Focus != focus)
        {
            changes.Add(new Change.Focus(focus));
        }

        if (before.Line is Line line && now.Line is Line next)
        {
            if (line.Text != next.Text)
            {
                changes.Add(new Change.Typed());
            }

            if (line != next)
            {
                changes.Add(new Change.Caret());
            }
        }

        foreach ((Saying saying, Saying? old) in now.Says.Zip(said))
        {
            bool isTold = saying.Kind switch
            {
                SayKind.News or SayKind.Done => true,
                SayKind.State => old?.Text is not null,
                _ => false,
            };

            if (isTold && !string.IsNullOrEmpty(saying.Text) && saying.Text != old?.Text)
            {
                changes.Add(new Change.Say(saying));
            }
        }

        return changes;
    }
}
