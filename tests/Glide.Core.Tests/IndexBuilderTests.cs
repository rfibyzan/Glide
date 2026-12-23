using System.Buffers.Binary;
using System.Text;
using Glide.Core.Index;
using Glide.Core.Index.Usn;

namespace Glide.Core.Tests;

/// <summary>
/// The index builder's two passes against the string-based resolver it
/// replaced, which stays here as the reference: for the same journal records
/// both must write the same bytes and name the same quiet directories.
/// </summary>
public sealed class IndexBuilderTests : IDisposable
{
    private const string Root = @"C:\";
    private const string IndexDirectory = @"C:\ProgramData\Glide";
    private const uint Dir = UsnEntry.DirectoryAttribute;

    private readonly string _directory = Path.Combine(Path.GetTempPath(), "GlideBuilder_" + Guid.NewGuid().ToString("N"));

    public IndexBuilderTests() => Directory.CreateDirectory(_directory);

    public void Dispose() => Directory.Delete(_directory, recursive: true);

    [Fact]
    public void WritesWhatTheStringResolverWrote_ForTheAwkwardCases()
    {
        var records = new List<byte[]>
        {
            Record(5, 5, ".", Dir),                                   // the root itself
            Record(10, 5, "Users", Dir),
            Record(11 | Seq(3), 10 | Seq(1), "me", Dir),               // sequence bits on both ids
            Record(12, 11 | Seq(9), "Documents", Dir),
            Record(30, 12, "report.md"),
            Record(31, 5, "pagefile.sys"),                             // a file in the root
            Record(0, 5, "$MFT"),                                      // NTFS's own files are there too
            Record(8 | Seq(8), 5 | Seq(5), "$BadClus"),
            Record(13, 5, "$Recycle.Bin", Dir),
            Record(14, 13, "S-1-5-21", Dir),
            Record(32, 14, "deleted.txt"),
            Record(15, 11, "AppData", Dir),
            Record(16, 15, "Local", Dir),
            Record(17, 16, "Temp", Dir),
            Record(33, 17, "setup.log"),
            Record(18, 5, "ProgramData", Dir),
            Record(19, 18, "Glide", Dir),
            Record(34, 19, "index-c.gidx"),
            Record(20, 20, "loop", Dir),                               // its own parent
            Record(35, 20, "in-loop.txt"),
            Record(21, 999, "orphan", Dir),                            // parent never seen
            Record(36, 21, "orphaned.txt"),
            Record(22, 23, "a", Dir),                                  // a cycle of two
            Record(23, 22, "b", Dir),
            Record(24, 12, "first-name", Dir),                         // same id twice: the later wins
            Record(24, 12, "second-name", Dir),
            Record(37, 24, "kept.txt"),
            Record(25, 12, "Résumé ıtem 日本", Dir),                    // non-ASCII, dotless i
            Record(38, 25, "naïve.txt"),
            Record(26, 12, "SYSTEM VOLUME INFORMATION", Dir),          // case of a metadata name
            Record(39, 26, "tracking.log"),
            Record(27, 40, "forward", Dir),                            // parent listed after it
            Record(40, 12, "later", Dir),
            Record(41, 27, "deep.txt"),
            RawRecord(42, 12, [0x00, 0xD8, 0x41, 0x00], 0),            // lone surrogate, then 'A'
            RawRecord(43, 12, [0x41, 0x00, 0x42], 0),                  // odd byte count
        };

        // Deeper than the old resolver's 512-step walk; it still got there
        // because each folder's parent was resolved first.
        records.AddRange(Chain(start: 1000, length: 600, parent: 12));

        AssertSameAsTheStringResolver(records);
    }

    [Fact]
    public void FilesInTheRootAreInTheIndex()
    {
        string index = Path.Combine(_directory, "root.gidx");
        List<byte[]> records = [Record(40, 5, "video.mp4"), Record(10, 5, "docs", Dir), Record(41, 10, "a.txt"), Record(42, 5 | Seq(5), "swapfile.sys"), Record(1, 5, "$MFTMirr")];

        IndexBuilder.Write((_, visitor) => Enumerate(records, visitor), Root, index, skip: null, onEnumerated: null, IndexDirectory);

        Assert.Equal([@"C:\docs", @"C:\docs\a.txt", @"C:\swapfile.sys", @"C:\video.mp4"], IndexSearchSource.SearchMany([index], "", 10).Select(row => row.Entry.Path).Order());
    }

    [Theory]
    [InlineData(1)]
    [InlineData(2)]
    [InlineData(3)]
    public void WritesWhatTheStringResolverWrote_ForARandomTree(int seed)
    {
        var random = new Random(seed);
        string[] names = ["src", "Temp", "AppData", "Local", "Packages", "café", "ıi", "日本語", "$Extend", "a b", "x.y", "Glide", "ProgramData", "node_modules", "Ω"];
        var records = new List<byte[]>();
        var directoryIds = new List<ulong> { 5 };

        for (ulong id = 100; id < 3100; id++)
        {
            // Mostly earlier folders, some later ones, a few that never exist.
            ulong parent = random.Next(20) switch
            {
                0 => id + (ulong)random.Next(1, 50),
                1 => 90_000 + (ulong)random.Next(10),
                _ => directoryIds[random.Next(directoryIds.Count)],
            };

            string name = names[random.Next(names.Length)] + (random.Next(3) == 0 ? string.Empty : id.ToString(System.Globalization.CultureInfo.InvariantCulture));
            records.Add(Record(id | Seq((ulong)random.Next(4)), parent | Seq((ulong)random.Next(4)), name, Dir));
            directoryIds.Add(id);
        }

        for (ulong id = 10_000; id < 20_000; id++)
        {
            ulong parent = random.Next(50) == 0 ? 5 : directoryIds[random.Next(directoryIds.Count)];
            records.Add(Record(id, parent, names[random.Next(names.Length)] + "-" + id.ToString(System.Globalization.CultureInfo.InvariantCulture) + ".txt"));
        }

        // Interleave, as the MFT does.
        records = [.. records.OrderBy(_ => random.Next())];

        AssertSameAsTheStringResolver(records);
    }

    private void AssertSameAsTheStringResolver(List<byte[]> records)
    {
        string expectedPath = Path.Combine(_directory, "old.gidx");
        string actualPath = Path.Combine(_directory, "new.gidx");

        (int oldWritten, int oldResolved, HashSet<ulong> oldQuiet) = BuildTheOldWay(records, expectedPath);

        long enumerated = 0;
        var (written, counted, resolved, quiet) = IndexBuilder.Write(
            (buffer, visitor) => Enumerate(records, visitor),
            Root,
            actualPath,
            skip: null,
            onEnumerated: _ => enumerated++,
            IndexDirectory);

        Assert.Equal(File.ReadAllBytes(expectedPath), File.ReadAllBytes(actualPath));
        Assert.Equal(oldWritten, written);
        Assert.Equal(oldResolved, resolved);
        Assert.Equal(records.Count, counted);
        Assert.Equal(oldQuiet.Order(), quiet.Order());
        Assert.True(enumerated > 0);
    }

    /// <summary>The builder as it was before it stopped making strings, but for files in the root, which it left out.</summary>
    private static (int Written, int Resolved, HashSet<ulong> Quiet) BuildTheOldWay(List<byte[]> records, string indexPath)
    {
        var entries = new List<UsnEntry>();
        foreach (byte[] record in records)
        {
            int offset = 0;
            Assert.True(UsnRecordParser.TryRead(record, ref offset, out UsnEntry entry));
            entries.Add(entry);
        }

        var directories = new Dictionary<ulong, UsnEntry>(capacity: 1 << 16);
        foreach (UsnEntry entry in entries)
        {
            if (!UsnPathResolver.IsRoot(entry.FileId) && entry.IsDirectory)
            {
                directories[entry.FileId & UsnPathResolver.MftRecordMask] = entry;
            }
        }

        var quiet = new HashSet<ulong>();
        Dictionary<ulong, string> resolvedDirs = UsnPathResolver.ResolveDirectoryPaths(directories, Root, null, quiet);

        foreach (var (key, dirPath) in resolvedDirs)
        {
            if (ChangeFilter.IsQuietPath(dirPath, IndexDirectory))
            {
                quiet.Add(key);
            }
        }

        using var writer = new IndexStreamWriter(indexPath);
        foreach (var (_, dirPath) in resolvedDirs)
        {
            writer.Write(dirPath, isDirectory: true);
        }

        foreach (UsnEntry entry in entries)
        {
            if (entry.IsDirectory || UsnPathResolver.IsRoot(entry.FileId))
            {
                continue;
            }

            if (UsnPathResolver.IsRoot(entry.ParentId))
            {
                if ((entry.FileId & UsnPathResolver.MftRecordMask) >= 16)
                {
                    writer.WriteCombined(Root, entry.Name, isDirectory: false);
                }

                continue;
            }

            if (resolvedDirs.TryGetValue(entry.ParentId & UsnPathResolver.MftRecordMask, out string? parentPath))
            {
                writer.WriteCombined(parentPath, entry.Name, isDirectory: false);
            }
        }

        return (writer.Finish(), resolvedDirs.Count, quiet);
    }

    private static long Enumerate(List<byte[]> records, UsnRecordVisitor visitor)
    {
        foreach (byte[] record in records)
        {
            int offset = 0;
            Assert.True(UsnRecordParser.TryReadView(record, ref offset, out UsnRecordView view));
            visitor(view);
        }

        return records.Count;
    }

    private static IEnumerable<byte[]> Chain(ulong start, int length, ulong parent)
    {
        for (int i = 0; i < length; i++)
        {
            yield return Record(start + (ulong)i, i == 0 ? parent : start + (ulong)i - 1, "d" + i.ToString(System.Globalization.CultureInfo.InvariantCulture), Dir);
            yield return Record(start + 10_000 + (ulong)i, start + (ulong)i, "f.txt");
        }
    }

    private static ulong Seq(ulong sequence) => sequence << 48;

    private static byte[] Record(ulong fileId, ulong parentId, string name, uint attributes = 0) =>
        RawRecord(fileId, parentId, Encoding.Unicode.GetBytes(name), attributes);

    private static byte[] RawRecord(ulong fileId, ulong parentId, byte[] name, uint attributes)
    {
        int length = (UsnRecordParser.V2HeaderSize + name.Length + 7) & ~7;
        byte[] record = new byte[length];

        BinaryPrimitives.WriteInt32LittleEndian(record, length);
        BinaryPrimitives.WriteUInt16LittleEndian(record.AsSpan(4), UsnRecordParser.V2MajorVersion);
        BinaryPrimitives.WriteUInt64LittleEndian(record.AsSpan(8), fileId);
        BinaryPrimitives.WriteUInt64LittleEndian(record.AsSpan(16), parentId);
        BinaryPrimitives.WriteUInt32LittleEndian(record.AsSpan(52), attributes);
        BinaryPrimitives.WriteUInt16LittleEndian(record.AsSpan(56), (ushort)name.Length);
        BinaryPrimitives.WriteUInt16LittleEndian(record.AsSpan(58), UsnRecordParser.V2HeaderSize);
        name.CopyTo(record, UsnRecordParser.V2HeaderSize);

        return record;
    }
}
