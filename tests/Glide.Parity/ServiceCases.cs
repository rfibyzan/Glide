using System.Globalization;
using System.Text;
using System.Text.Json;
using Glide.Core.Index;
using Glide.Core.Index.Usn;

namespace Glide.Parity;

/// <summary>
/// What the C# index service makes of invented journal records: the index file
/// and the quiet folders for a volume, and the delta for a run of changes. The
/// Rust service must make the same.
/// </summary>
internal static class ServiceCases
{
    private const uint Dir = UsnEntry.DirectoryAttribute;
    private const string Root = @"C:\";

    private static readonly string?[] QuietFolders = [null, @"C:\ProgramData\Glide", @"c:\Área\índice\"];

    public static void Write(string folder)
    {
        Directory.CreateDirectory(folder);
        WriteIndex(folder);
        WriteChanges(folder);
    }

    private static void WriteIndex(string folder)
    {
        string records = Path.Combine(folder, "records.bin");
        string index = Path.Combine(folder, "index.gidx");

        using (var writer = new RecordFile.Writer(records, blockSize: 16 * 1024))
        {
            foreach (byte[] record in AwkwardRecords().Concat(QuietChains()).Concat(RandomTree(new Random(20261223))))
            {
                writer.Add(record);
            }
        }

        var runs = QuietFolders.Select(quietFolder =>
        {
            var (written, enumerated, resolved, quiet) =
                IndexBuilder.Write((_, visitor) => RecordFile.Read(records, visitor), Root, index, skip: null, onEnumerated: null, quietFolder);
            return new { quietFolder, entries = written, records = enumerated, directories = resolved, quiet = quiet.Order() };
        });

        WriteLines(Path.Combine(folder, "records.json"), runs);
    }

    private static IEnumerable<byte[]> AwkwardRecords()
    {
        static ulong Seq(ulong sequence) => sequence << 48;

        return
        [
            RecordFile.Record(5 | Seq(5), 5 | Seq(5), ".", Dir),
            RecordFile.Record(10, 5, "Users", Dir),
            RecordFile.Record(11 | Seq(3), 10 | Seq(1), "me", Dir),
            RecordFile.Record(12, 11 | Seq(9), "Documents", Dir),
            RecordFile.Record(30, 12, "report.md"),
            RecordFile.Record(31, 5, "pagefile.sys"),
            RecordFile.Record(0, 5, "$MFT"),
            RecordFile.Record(8 | Seq(8), 5 | Seq(5), "$BadClus"),
            RecordFile.Record(18, 5, "ProgramData", Dir),
            RecordFile.Record(19, 18, "GLIDE", Dir),
            RecordFile.Record(34, 19, "index-c.gidx"),
            RecordFile.Record(28, 5, "ÁREA", Dir),
            RecordFile.Record(29, 28, "Índice", Dir),
            RecordFile.Record(20, 20, "own parent", Dir),
            RecordFile.Record(35, 20, "in-loop.txt"),
            RecordFile.Record(21, 999, "parent never seen", Dir),
            RecordFile.Record(36, 21, "orphaned.txt"),
            RecordFile.Record(22, 23, "cycle a", Dir),
            RecordFile.Record(23, 22, "cycle b", Dir),
            RecordFile.Record(24, 12, "first name", Dir),
            RecordFile.Record(24, 12, "second name wins", Dir),
            RecordFile.Record(37, 24, "kept.txt"),
            RecordFile.Record(38, 30, "below a file.txt"),
            RecordFile.Record(27, 40, "listed before its parent", Dir),
            RecordFile.Record(40, 12, "later", Dir),
            RecordFile.Record(41, 27, "deep.txt"),
            RecordFile.Record(42, 12, [0x00, 0xD8, 0x41, 0x00]),                   // half a surrogate pair
            RecordFile.Record(43, 12, [0x41, 0x00, 0x42]),                         // an odd byte at the end
            RecordFile.Record(44, 12, [0x00, 0xD8, 0x42]),                         // both
            RecordFile.Record(45, 12, [0x00, 0xDC, 0x00, 0xD8], Dir),              // the halves in the wrong order
            RecordFile.Record(46, 45, "😀 below it.txt"),
            .. Enumerable.Range(0, 150).Select(i => RecordFile.Record(1000 + (ulong)i, i == 0 ? 12 : 999 + (ulong)i, "d" + Text(i), Dir)),
            RecordFile.Record(47, 1149, "150 folders down.txt"),
        ];
    }

    /// <summary>For every folder the service leaves out or keeps quiet: the folder, one inside it, and one that only starts like it.</summary>
    private static IEnumerable<byte[]> QuietChains()
    {
        ulong next = 2000;

        foreach (string fragment in UsnPathResolver.MetadataFragments.Concat(ChangeFilter.QuietFragments))
        {
            string[] names = fragment.Trim('\\').Split('\\');

            foreach (string top in (string[])["plain ", "ünïcode "])
            {
                ulong parent = 5;

                foreach (string name in names.Prepend(top + Text((int)next)))
                {
                    yield return RecordFile.Record(next, parent, next % 3 == 0 ? name.ToUpperInvariant() : name, Dir);
                    parent = next++;
                }

                yield return RecordFile.Record(next, parent, "inside", Dir);
                yield return RecordFile.Record(next + 1, next, "file.txt");
                yield return RecordFile.Record(next + 2, parent - 1, names[^1] + "2", Dir);
                next += 3;
            }
        }
    }

    private static IEnumerable<byte[]> RandomTree(Random random)
    {
        string[] names = ["src", "Temp", "AppData", "Local", "Packages", "café", "ıi", "日本語", "$Extend", "a b", "x.y", "Glide", "ProgramData", "Ω", "Windows"];
        var folders = new List<ulong> { 5 };
        var records = new List<byte[]>();

        string Name(ulong id) => names[random.Next(names.Length)] + (random.Next(3) == 0 ? "" : "-" + id.ToString(CultureInfo.InvariantCulture));
        ulong Sequence() => (ulong)random.Next(4) << 48;

        for (ulong id = 10_000; id < 10_400; id++)
        {
            ulong parent = random.Next(20) switch
            {
                0 => id + (ulong)random.Next(1, 50),
                1 => 90_000 + (ulong)random.Next(10),
                _ => folders[random.Next(folders.Count)],
            };

            records.Add(RecordFile.Record(id | Sequence(), parent | Sequence(), Name(id), Dir));
            folders.Add(id);
        }

        for (ulong id = 20_000; id < 21_000; id++)
        {
            records.Add(RecordFile.Record(id, folders[random.Next(folders.Count)], Name(id) + ".txt"));
        }

        return records.OrderBy(_ => random.Next()).ToArray();
    }

    /// <summary>
    /// The folders of a volume and the quiet ones, then batches of journal
    /// records, as polls read them, with the folders that can no longer be found
    /// while each is read.
    /// </summary>
    private static void WriteChanges(string folder)
    {
        const uint Close = 0x8000_0000;
        const uint Overwrite = 0x1;

        var random = new Random(23122026);
        var folders = new Dictionary<ulong, string>
        {
            [5] = @"C:\", [10] = @"C:\Users", [11] = @"C:\Users\me", [12] = @"C:\Users\me\Documents", [13] = @"C:\work", [14] = @"C:\work\build",
            [15] = @"C:\work\build\obj", [16] = @"C:\work\BUILD\obj\x64", [17] = @"C:\relatório", [18] = @"C:\RELATÓRIO\Ünï", [40] = @"C:\Windows\Temp", [41] = @"C:\Windows\Temp\setup",
        };
        string[] names = ["build", "Build", "obj", "x64", "a.txt", "A.TXT", "report.pdf", "relatório.md", "RELATÓRIO.MD", "Ünï", "me", "😀.png", "build 2", "notes"];
        uint[] reasons =
        [
            UsnEntry.ReasonFileCreate, UsnEntry.ReasonFileCreate | Close, UsnEntry.ReasonFileDelete, UsnEntry.ReasonFileDelete | Close,
            UsnEntry.ReasonFileCreate | UsnEntry.ReasonFileDelete | Close, UsnEntry.ReasonRenameNewName, UsnEntry.ReasonRenameNewName | Close,
            UsnEntry.ReasonRenameOldName, UsnEntry.ReasonFileCreate | UsnEntry.ReasonRenameNewName, Overwrite, Overwrite | Close,
        ];

        ulong[] ids = [.. folders.Keys, 60, 61, 62];
        ulong[] quiet = [40, 41, 60];
        var filter = new ChangeFilter([.. quiet]);
        Dictionary<ulong, string> found = [];
        var recorder = new IndexDeltaRecorder(id => found.GetValueOrDefault(id));
        string delta = Path.Combine(folder, "changes.tmp");
        var batches = new List<object>();

        for (int batch = 1; batch <= 300; batch++)
        {
            found = folders.Where(_ => random.Next(12) != 0).ToDictionary(f => Sequenced(f.Key), f => f.Value);
            var records = new List<object>();

            for (int i = random.Next(1, 7); i > 0; i--)
            {
                ulong id = random.Next(2) == 0 ? ids[random.Next(1, ids.Length)] : 100 + (ulong)random.Next(60);
                bool folderRecord = random.Next(3) == 0;
                uint reason = reasons[random.Next(reasons.Length)];

                // A renamed folder asks for a rebuild, after which little is left to compare.
                if (folderRecord && (reason & UsnEntry.ReasonRenameOldName) != 0 && random.Next(4) != 0)
                {
                    reason = UsnEntry.ReasonFileDelete;
                }

                var entry = new UsnEntry(Sequenced(id), Sequenced(ids[random.Next(ids.Length)]), folderRecord ? Dir : 0x20, names[random.Next(names.Length)], reason);
                bool relevant = filter.IsRelevant(entry);
                bool changed = relevant && recorder.Apply(entry);
                records.Add(new { id = entry.FileId, parent = entry.ParentId, attributes = entry.Attributes, reason, name = entry.Name, relevant, changed });
            }

            recorder.EndBatch();

            string? saved = null;
            if (batch % 5 == 0)
            {
                recorder.Delta.Save(delta);
                saved = File.Exists(delta) ? File.ReadAllText(delta) : "";
            }

            bool needsRebuild = recorder.NeedsRebuild;
            bool reset = needsRebuild && random.Next(5) == 0;

            batches.Add(new
            {
                lost = folders.Keys.Select(Sequenced).Where(id => !found.ContainsKey(id)).ToArray(),
                records,
                count = recorder.Delta.Count,
                trees = recorder.Delta.RemovedTreeCount,
                quiet = filter.QuietCount,
                needsRebuild,
                saved,
                reset,
            });

            if (reset)
            {
                // As after a rebuild, which also finds the quiet folders again.
                recorder.Reset();
                filter = new ChangeFilter([.. quiet]);
            }
        }

        IndexDelta.Delete(delta);
        WriteLines(Path.Combine(folder, "changes.json"), batches.Prepend(new { folders = folders.Select(f => new object[] { Sequenced(f.Key), f.Value }), quiet }));
    }

    private static ulong Sequenced(ulong id) => (id % 7 << 48) | id;

    private static string Text(int number) => number.ToString(CultureInfo.InvariantCulture);

    private static void WriteLines(string path, IEnumerable<object> values)
    {
        string text = "[\n" + string.Join(",\n", values.Select(value => JsonSerializer.Serialize(value))) + "\n]\n";
        File.WriteAllText(path, text, new UTF8Encoding(false));
    }
}
