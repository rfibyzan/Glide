namespace Glide.Core.Search;

public enum SearchResultKind
{
    File,
    History,
    Bookmark,

    /// <summary>A web search; <see cref="FileEntry.Path"/> holds the URL.</summary>
    WebSearch,

    /// <summary>A built-in command; <see cref="FileEntry.Path"/> holds its target.</summary>
    Command,

    /// <summary>A folder open in a File Explorer window.</summary>
    OpenedFolder,
}

/// <summary>
/// A ranked candidate. <see cref="NamePositions"/> holds character offsets in
/// the file name, so the UI can highlight what the query matched.
/// <see cref="Title"/> replaces the file name on rows that are not files.
/// </summary>
public readonly record struct SearchResult(
    FileEntry Entry,
    int Score,
    int[] NamePositions,
    SearchResultKind Kind = SearchResultKind.File,
    string? Title = null)
{
    private const string Dots = "  ·  ";

    /// <summary>The first line of the row: what a file is called, or the whole path of a drive or share.</summary>
    public string Name
    {
        get
        {
            string name = Title ?? Path.GetFileName(Entry.Path.TrimEnd('\\'));
            return name.Length > 0 ? name : Entry.Path;
        }
    }

    /// <summary>The second line, in the launcher.</summary>
    public string Details => Kind switch
    {
        SearchResultKind.WebSearch => Entry.Path,
        SearchResultKind.Command => "Command",
        SearchResultKind.OpenedFolder => "Open in Explorer" + Dots + Entry.Path,
        SearchResultKind.History => "Recent" + Dots + (Path.GetDirectoryName(Entry.Path) ?? Entry.Path),
        SearchResultKind.Bookmark => "Bookmark" + Dots + (Path.GetDirectoryName(Entry.Path) ?? Entry.Path),
        _ => Path.GetDirectoryName(Entry.Path) ?? string.Empty,
    };

    /// <summary>What a screen reader says of it. It never asks the disk.</summary>
    public string Spoken
    {
        get
        {
            bool isFile = Kind is not (SearchResultKind.WebSearch or SearchResultKind.Command);
            bool isFolder = isFile && (Entry.IsDirectory || Entry.Path.EndsWith('\\'));

            // The address of a search says no more than its name.
            string details = Kind == SearchResultKind.WebSearch ? "Web" : Details.Replace(Dots, ", ");
            string[] parts = [Name, isFolder ? "folder" : string.Empty, details];
            return string.Join(", ", parts.Where(part => part.Length > 0));
        }
    }
}
