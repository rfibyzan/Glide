using System.Text;
using System.Text.Json;
using Glide.Core.Index;
using Glide.Core.Search;
using Glide.Core.Settings;

namespace Glide.Parity;

/// <summary>
/// Runs the C# engine over an invented index and writes the inputs with its
/// answers. The Rust tests replay them. Nothing here depends on the machine:
/// the names are invented, the priorities hold no environment variables, and
/// the random source is seeded.
/// </summary>
internal static class SharedCases
{
    private static readonly FileSearchPriorities Priorities = new()
    {
        HighPriorityPaths = [@"D:\Projects\Pinned"],
        NormalPriorityPaths = [@"C:\ProgramData\Microsoft\Windows\Start Menu"],
        RarelyUsedPaths = [@"C:\Windows", @"C:\Program Files (x86)", @"C:\Users\Rina\AppData", @"D:\Área Lama"],
        DoNotIndexPaths = [@"\$Recycle.Bin", @"\System Volume Information", @"\Privé\"],
    };

    private static readonly string[] Folders =
    [
        @"C:\Users\Rina\Documents",
        @"C:\Users\Rina\Documents\Laporan Keuangan",
        @"C:\Users\Rina\AppData\Local\Temp",
        @"C:\ProgramData\Microsoft\Windows\Start Menu\Programs",
        @"C:\Windows\System32",
        @"C:\Program Files (x86)\Common Files",
        @"C:\$Recycle.Bin\S-1-5-21",
        @"C:\src\app\node_modules\lodash",
        @"C:\src\app\.git\objects",
        @"D:\Projects\glide\src",
        @"D:\Projects\Pinned\Reports",
        @"D:\Área Lama\relatório",
        @"D:\área nova\relatórios",
        @"D:\Музыка\Отчёты",
        @"D:\写真\2024年",
        @"D:\Privé\notes",
        @"D:\privÉ\notes",
        @"D:\Fotos 😀\İstanbul",
    ];

    private static readonly string[] Stems =
    [
        "report", "Report", "annual-report", "MyReport", "re_port", "r-e-p-o-r-t", "rapport", "relatório", "RELATÓRIO",
        "résumé", "Résumé Final", "отчёт", "ОТЧЁТ", "写真", "straße", "STRASSE", "ΣΊΣΥΦΟΣ", "σίσυφος", "ıstanbul", "İstanbul",
        "Kelvin", "ſharp", "½ cup", "Ⅷ chapter", "ⅷ chapter", "photo", "IMG_2041", "glide", "GlideSetup", "Glide.Core",
        "MainWindow", "readme", "README", "notes", "budget 2024", "😀 party", "！party", "party", "𐐀deseret", "𐐨deseret",
        "node_modules", ".gitignore", "~$draft", "$temp", "a", "x",
    ];

    private static readonly string[] Endings = [".txt", ".pdf", ".md", ".docx", ".lnk", ".cs", ".PNG", ""];

    private static readonly string[] Queries =
    [
        "report", "Report", "r", "re", "rpt", "rep fin", "report pdf", "documents report", "zzzz", "relatório", "RELATÓRIO", "relatorio",
        "résumé", "отчёт", "ОТЧ", "写真", "straße", "ΣΊΣ", "σισ", "ı", "İstanbul", "istanbul", "kelvin", "ſh", "sh", "½", "ⅷ", "😀", "！party",
        "party", "𐐀", "𐐨", "glide", "gc", "mw", "img 2041", "node", ".git", "~", "$", "txt", "users documents", "área", "ÁREA nova", "privé",
        "report report", "report-1", "o", "a x", "doc: report", "folder: glide", "folder:", "ext:pdf,md report", "file: relatório", "pic:",
        @"D:\ report", @"C:\Users\Rina\Documents\ report", @"D:\Área Nova\ relat", @"D:\Projects\ doc: re", "doc: pic: r", "unknown: report", "",
    ];

    private static readonly string[] KnownFolders =
        [@"C:\", @"D:\", @"C:\Users\Rina\Documents", @"C:\Program Files", @"D:\Projects", @"D:\Projects\glide", @"D:\Área Nova", @"\\nas\share", @"\\nas\share\Reports"];

    private static readonly string[] IntentQueries =
    [
        "budget 2024", "  spaced   out  ", "gg c# & .net", "GG weather", "gg", "gg ", "gg   ", "wiki straße 写真", "yt a+b/c?d=e~f_g-h.i", "maps 😀",
        "doc: budget", "DOC:budget", "folder:glide", "file: folder: x", "ext:pdf", "ext:.PDF;docx|Md a", "ext:", "ext:,", "doc: ext:rs x", "code: pic: y",
        "http://example.com", ": x", "a:b", @"D:\Projects\gl", @"D:\Projects", @"D:\Projects ", @"D:\Projects\", @"d:\projects\GLIDE\src", @"C:\Program Files\ doc: setup",
        @"C:\Program Files\setup", @"C:\Missing\Folder\x y", @"D:\Projects\glide\ ext:cs main", @"D:\nothing here", @"\\nas\share\Reports\ x", @"\\nas\share\Reports", @"\\nas\sh",
        @"\\nas\", @"\\", @"D:/Projects/x", @"D:", @"D:\Projects\doc:x", "tab\tterm", "nbsp\u00a0term", "\u00a0",
    ];

    public static void Write(string folder)
    {
        Directory.CreateDirectory(folder);
        PriorityEvaluator.Initialize(Priorities);

        string c = Path.Combine(folder, "index-c.gidx");
        string d = Path.Combine(folder, "index-d.gidx");
        var random = new Random(20261223);
        FileEntry[] entries = Entries(random);

        IndexWriter.Write(c, entries.Where(e => e.Path[0] == 'C'));
        IndexWriter.Write(d, entries.Where(e => e.Path[0] == 'D'));
        Changes(entries).Save(IndexDelta.PathFor(d));

        SearchFilterSettings[] filters = SearchFilterSettings.Defaults();
        WebSearchSettings[] web = WebSearchSettings.Defaults();
        QueryIntent Parse(string query) => QueryIntentParser.Parse(query, filters, web, IsKnownFolder);

        using var stream = new FileStream(Path.Combine(folder, "cases.json"), FileMode.Create);
        using var text = new StreamWriter(stream, new UTF8Encoding(false)) { NewLine = "\n" };

        text.WriteLine("{");
        text.WriteLine($"\"priorities\": {Json(new { high = Priorities.HighPriorityPaths, normal = Priorities.NormalPriorityPaths, rarely = Priorities.RarelyUsedPaths, excluded = Priorities.DoNotIndexPaths })},");
        text.WriteLine($"\"folders\": {Json(KnownFolders)},");

        Section(text, "terms", Queries.Concat(IntentQueries).Distinct(), q => new { query = q, terms = QueryParser.Parse(q) });
        Section(text, "matcher", MatcherInputs(random, entries), m => new
        {
            pattern = m.Pattern,
            candidate = m.Candidate,
            score = FuzzyMatcher.Score(m.Pattern, m.Candidate),
            positions = FuzzyMatcher.MatchPositions(m.Pattern, m.Candidate),
        });
        Section(text, "intents", IntentQueries, q => Describe(q, Parse(q)));
        Section(text, "searches", SearchInputs().Where(s => Parse(s.Query).Kind == QueryKind.Search), s =>
        {
            QueryIntent intent = Parse(s.Query);
            string[] volumes = [.. s.Volumes.Select(v => v == "c" ? c : d)];
            return new { volumes = s.Volumes, query = s.Query, limit = s.Limit, rows = Rows(IndexSearchSource.SearchMany(volumes, intent.Text, s.Limit, intent.Constraints)) };
        });

        string[] recent = Recent(entries);
        text.WriteLine($"\"recent\": {Json(recent)},");
        Section(text, "boosted", Queries.Where(q => Parse(q).Kind == QueryKind.Search), q =>
        {
            QueryIntent intent = Parse(q);
            var found = IndexSearchSource.SearchMany([c, d], intent.Text, 30, intent.Constraints);
            return new { query = q, scan = 30, limit = 10, rows = Rows(RecentBoost.Apply(found, recent, intent.Text, 10, intent.Constraints)) };
        }, last: true);
        text.WriteLine("}");
    }

    private static bool IsKnownFolder(string path) =>
        KnownFolders.Any(known => known.TrimEnd('\\').Equals(path.TrimEnd('\\'), StringComparison.OrdinalIgnoreCase));

    private static FileEntry[] Entries(Random random)
    {
        var entries = new List<FileEntry>();
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        foreach (string folder in Folders)
        {
            entries.Add(new FileEntry(folder, true, 0, default));

            for (int i = 0; i < 130; i++)
            {
                string name = Stems[random.Next(Stems.Length)];

                if (random.Next(3) == 0)
                {
                    name += "-" + random.Next(40);
                }

                bool isDirectory = random.Next(6) == 0;
                string path = folder + "\\" + name + (isDirectory ? "" : Endings[random.Next(Endings.Length)]);

                if (seen.Add(path))
                {
                    entries.Add(new FileEntry(path, isDirectory, 0, default));
                }
            }
        }

        return [.. entries];
    }

    /// <summary>Removed files, added files, a folder deleted whole, and one made again after it.</summary>
    private static IndexDelta Changes(FileEntry[] entries)
    {
        var delta = new IndexDelta();

        foreach (FileEntry entry in entries.Where(e => e.Path.StartsWith(@"D:\Projects\glide\", StringComparison.Ordinal)).Take(12))
        {
            delta.Remove(entry.Path.ToUpperInvariant());
        }

        delta.Add(@"D:\Projects\Pinned\report.txt", false);
        delta.Add(@"D:\Projects\Pinned\Reports\gone\report.txt", false);
        delta.RemoveTree(@"D:\Музыка\Отчёты");
        delta.Add(@"D:\Музыка\Отчёты", true);
        delta.Add(@"D:\Музыка\Отчёты\отчёт новый.txt", false);
        delta.RemoveTree(@"D:\projects\pinned\reports");
        delta.Add(@"D:\Privé\report.txt", false);
        delta.Add(@"D:\área nova\RELATÓRIO recente.pdf", false);
        delta.Add(@"D:\Kelvin report", true);
        return delta;
    }

    private static string[] Recent(FileEntry[] entries) =>
    [
        .. entries.Where((_, i) => i % 97 == 5).Select(e => e.Path).Take(14),
        @"Q:\Opened before\Report.pdf",
        @"Q:\Opened before\report folder\",
        @"\\nas\share\Reports\report-share.pdf",
        @"q:\opened BEFORE\report.PDF",
        @"Q:\relatório\İstanbul.pdf",
        .. entries.Where((_, i) => i % 211 == 9).Select(e => e.Path.ToLowerInvariant()).Take(8),
    ];

    private static IEnumerable<(string Pattern, string Candidate)> MatcherInputs(Random random, FileEntry[] entries)
    {
        yield return ("", "anything");
        yield return ("a", "");
        yield return ("longer", "abc");
        yield return ("0a", @"C:\a0\b");
        yield return ("ab", "a--------------------b");
        yield return ("b", "½b");
        yield return ("b", "Ⅷb");
        yield return ("b", "\u0301b");
        yield return ("b", "ªb");
        yield return ("é", "aÉ");
        yield return ("k", "\u212A");
        yield return ("i", "İ");
        yield return ("ß", "ẞ");
        yield return ("ǆ", "aǅ");

        for (int i = 0; i < 400; i++)
        {
            string path = entries[random.Next(entries.Length)].Path;
            string candidate = random.Next(2) == 0 ? path : path[(path.LastIndexOf('\\') + 1)..];
            var pattern = new StringBuilder();

            for (int at = random.Next(3); at < candidate.Length && pattern.Length < 9; at += 1 + (random.Next(3) == 0 ? random.Next(6) : 0))
            {
                pattern.Append(random.Next(4) == 0 ? candidate[at] : char.ToLowerInvariant(candidate[at]));
            }

            // Half a surrogate pair cannot be written as JSON text.
            string letters = string.Concat(pattern.ToString().Where(ch => !char.IsSurrogate(ch)));
            yield return (random.Next(12) == 0 ? letters + "q" : letters, candidate);
        }
    }

    private static IEnumerable<(string[] Volumes, string Query, int Limit)> SearchInputs()
    {
        foreach (string query in Queries)
        {
            yield return (["c", "d"], query, 20);
        }

        foreach (string query in Queries.Where((_, i) => i % 3 == 0))
        {
            yield return (["c"], query, 8);
            yield return (["d"], query, 8);
        }

        yield return (["c", "d"], "r", 400);
    }

    private static object Describe(string query, QueryIntent intent) => new
    {
        query,
        kind = intent.Kind.ToString(),
        text = intent.Text,
        filter = intent.FilterName,
        url = intent.WebUrl,
        folder = intent.Folder,
        constraints = intent.Constraints is SearchConstraints rules
            ? new { foldersOnly = rules.FoldersOnly, filesOnly = rules.FilesOnly, extensions = rules.Extensions, scope = rules.Scope }
            : null,
    };

    private static object[][] Rows(IEnumerable<SearchResult> results) =>
        [.. results.Select(r => new object[] { r.Entry.Path, r.Score, r.Entry.IsDirectory, r.NamePositions })];

    private static void Section<T>(TextWriter text, string name, IEnumerable<T> inputs, Func<T, object> describe, bool last = false)
    {
        text.WriteLine($"\"{name}\": [");
        text.WriteLine(string.Join(",\n", inputs.Select(input => Json(describe(input)))));
        text.WriteLine(last ? "]" : "],");
    }

    private static string Json(object value) => JsonSerializer.Serialize(value);
}
