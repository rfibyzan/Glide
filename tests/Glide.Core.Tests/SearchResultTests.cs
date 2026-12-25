using Glide.Core.Search;
using Xunit;

namespace Glide.Core.Tests;

public sealed class SearchResultTests
{
    private static SearchResult Row(SearchResultKind kind, string path, bool isDirectory = false, string? title = null) =>
        new(new FileEntry(path, isDirectory, 0, default), 0, [], kind, title);

    [Theory]
    [InlineData(@"C:\a\b.txt", "b.txt")]
    [InlineData(@"C:\a\b\", "b")]
    [InlineData(@"C:\", @"C:\")]
    public void AFileIsCalledByItsNameAndADriveByItsPath(string path, string name)
    {
        Assert.Equal(name, Row(SearchResultKind.File, path).Name);
    }

    [Theory]
    [InlineData(SearchResultKind.File, @"C:\a\b", @"C:\a")]
    [InlineData(SearchResultKind.File, @"C:\", "")]
    [InlineData(SearchResultKind.OpenedFolder, @"C:\a\b", @"Open in Explorer  ·  C:\a\b")]
    [InlineData(SearchResultKind.History, @"C:\a\b", @"Recent  ·  C:\a")]
    [InlineData(SearchResultKind.History, @"C:\", @"Recent  ·  C:\")]
    [InlineData(SearchResultKind.Bookmark, @"C:\a\b", @"Bookmark  ·  C:\a")]
    [InlineData(SearchResultKind.WebSearch, "https://a.b/?q=x", "https://a.b/?q=x")]
    [InlineData(SearchResultKind.Command, "lock", "Command")]
    public void TheSecondLineSaysWhereItIsAndWhereItCameFrom(SearchResultKind kind, string path, string details)
    {
        Assert.Equal(details, Row(kind, path).Details);
    }

    [Theory]
    [InlineData(SearchResultKind.File, @"C:\a\b.txt", false, null, @"b.txt, C:\a")]
    [InlineData(SearchResultKind.History, @"C:\a\b", true, null, @"b, folder, Recent, C:\a")]
    [InlineData(SearchResultKind.OpenedFolder, @"C:\a\b", true, null, @"b, folder, Open in Explorer, C:\a\b")]
    [InlineData(SearchResultKind.File, @"C:\", false, null, @"C:\, folder")]
    [InlineData(SearchResultKind.Command, "lock", false, "Lock", "Lock, Command")]
    [InlineData(SearchResultKind.WebSearch, "https://a.b/?q=x", false, "Search A for “x”", "Search A for “x”, Web")]
    public void ItIsToldWithWhatItsIconShows(SearchResultKind kind, string path, bool isDirectory, string? title, string spoken)
    {
        Assert.Equal(spoken, Row(kind, path, isDirectory, title).Spoken);
    }
}
