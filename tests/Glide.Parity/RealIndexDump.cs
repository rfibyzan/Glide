using System.Text;
using Glide.Core.Index;
using Glide.Core.Search;
using Glide.Core.Settings;

namespace Glide.Parity;

/// <summary>
/// Prints the best rows for each query over real index files. The Rust example
/// <c>dump</c> prints the same lines; <c>scripts\compare-engines.ps1</c> compares them.
/// </summary>
internal static class RealIndexDump
{
    private const int Limit = 100;

    public static void Write(string indexFolder, string queryFile, string output)
    {
        string[] indexes = Directory.GetFiles(indexFolder, "*.gidx");
        Array.Sort(indexes, StringComparer.OrdinalIgnoreCase);

        using var text = new StreamWriter(output, append: false, new UTF8Encoding(false)) { NewLine = "\n" };

        foreach (string query in File.ReadAllLines(queryFile))
        {
            QueryIntent intent = QueryIntentParser.Parse(query, SearchFilterSettings.Defaults(), WebSearchSettings.Defaults());
            text.WriteLine($"# {query}");

            foreach (SearchResult row in IndexSearchSource.SearchMany(indexes, intent.Text, Limit, intent.Constraints))
            {
                text.WriteLine($"{row.Score}\t{(row.Entry.IsDirectory ? 'd' : 'f')}\t{string.Join(',', row.NamePositions)}\t{row.Entry.Path}");
            }
        }
    }
}
