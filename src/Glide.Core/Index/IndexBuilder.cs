using System.Text;
using Glide.Core.Index.Usn;

namespace Glide.Core.Index;

/// <summary>
/// Builds an index file from a volume's USN journal, in two passes over the
/// MFT:
/// 1. Directories are collected into a <see cref="DirectoryTable"/>: an id, a
///    parent id and a UTF-8 name each, packed into arrays. A system drive's
///    300,000 directories take about 12 MB this way, against about 100 MB as
///    a dictionary of records and a second of full path strings.
/// 2. Every record is read again and written straight to the file. A path is
///    put together from the parent links when it is written; no file name or
///    path becomes a string.
/// The output is byte for byte what the string-based resolver produced, plus
/// the files in the volume's root, which it left out.
/// </summary>
public static class IndexBuilder
{
    /// <summary>Records before this one are NTFS's own files, such as <c>$MFT</c>. They are in the root.</summary>
    private const ulong FirstUserRecord = 16;

    public static IndexBuildResult Build(
        string volume,
        string indexPath,
        Func<string, bool>? skip = null,
        Action<long>? onEnumerated = null,
        string? quietIndexDirectory = null)
    {
        using UsnVolume usn = UsnVolume.Open(volume);
        return Build(usn, indexPath, skip, onEnumerated, quietIndexDirectory);
    }

    public static IndexBuildResult Build(
        UsnVolume usn,
        string indexPath,
        Func<string, bool>? skip = null,
        Action<long>? onEnumerated = null,
        string? quietIndexDirectory = null)
    {
        ArgumentNullException.ThrowIfNull(usn);
        ArgumentException.ThrowIfNullOrWhiteSpace(indexPath);

        // Anchor the journal before reading anything: a change made while the
        // index is built is replayed by the next read instead of being lost.
        UsnJournalState journal = usn.QueryJournal();

        var (written, enumerated, resolved, quiet) = Write(usn.Enumerate, usn.Root, indexPath, skip, onEnumerated, quietIndexDirectory);
        return new IndexBuildResult(written, enumerated, resolved, usn.Root, journal, new ChangeFilter(quiet));
    }

    /// <summary>
    /// The two passes, over any source of records: <paramref name="enumerate"/>
    /// is called twice and must hand over the same records both times.
    /// </summary>
    internal static (int Written, long Enumerated, int Resolved, HashSet<ulong> Quiet) Write(
        Func<byte[], UsnRecordVisitor, long> enumerate,
        string root,
        string indexPath,
        Func<string, bool>? skip,
        Action<long>? onEnumerated,
        string? quietIndexDirectory)
    {
        byte[] buffer = new byte[UsnVolume.EnumerateBufferBytes];
        var directories = new DirectoryTable(root);
        long enumerated = 0;

        // Pass 1: directories only.
        enumerate(buffer, (in UsnRecordView record) =>
        {
            enumerated++;
            if (UsnPathResolver.IsRoot(record.FileId))
            {
                return;
            }

            if (record.IsDirectory)
            {
                directories.Add(record.FileId & UsnPathResolver.MftRecordMask, record.ParentId & UsnPathResolver.MftRecordMask, record.NameUtf16);
            }

            onEnumerated?.Invoke(enumerated);
        });

        directories.Seal();

        // Directories in the order they were first seen, as before. Skipped
        // directories and the noisy ones the change filter names are
        // remembered by id, so the service can tell which later journal
        // records are worth a rebuild. A skipped directory still serves as a
        // parent when paths are put together; its files are left out.
        var quiet = new HashSet<ulong>();
        var rules = new DirectoryPathRules(quietIndexDirectory);
        var path = new PathBuilder();
        int resolved = 0;

        using var writer = new IndexStreamWriter(indexPath);

        for (int i = 0; i < directories.Count; i++)
        {
            if (!directories.TryBuildPath(i, path))
            {
                continue;
            }

            ReadOnlySpan<byte> utf8 = path.Bytes;

            if ((skip is not null && skip(Encoding.UTF8.GetString(utf8))) || rules.IsMetadata(utf8))
            {
                quiet.Add(directories.IdAt(i));
                continue;
            }

            directories.MarkWritten(i);
            resolved++;

            if (rules.IsQuiet(utf8))
            {
                quiet.Add(directories.IdAt(i));
            }

            writer.WriteUtf8(utf8, isDirectory: true);
        }

        // Pass 2: files, each in the root or under a directory written above.
        // Records come in MFT order, where files of one folder often sit
        // together, so the last parent's path is kept.
        var parentPath = new PathBuilder();
        int lastParent = -1;
        char[] name = new char[512];

        enumerate(buffer, (in UsnRecordView record) =>
        {
            if (record.IsDirectory || UsnPathResolver.IsRoot(record.FileId))
            {
                return;
            }

            ReadOnlySpan<byte> folder;
            if (UsnPathResolver.IsRoot(record.ParentId))
            {
                if ((record.FileId & UsnPathResolver.MftRecordMask) < FirstUserRecord)
                {
                    return;
                }

                folder = directories.Root;
            }
            else
            {
                int parent = directories.Find(record.ParentId & UsnPathResolver.MftRecordMask);
                if (parent < 0 || !directories.IsWritten(parent))
                {
                    return;
                }

                if (parent != lastParent)
                {
                    directories.TryBuildPath(parent, parentPath);
                    lastParent = parent;
                }

                folder = parentPath.Bytes;
            }

            int chars = Encoding.Unicode.GetMaxCharCount(record.NameUtf16.Length);
            if (chars > name.Length)
            {
                name = new char[chars];
            }

            int length = Encoding.Unicode.GetChars(record.NameUtf16, name);
            writer.WriteCombined(folder, name.AsSpan(0, length), isDirectory: false, skip);
        });

        return (writer.Finish(), enumerated, resolved, quiet);
    }
}

public readonly record struct IndexBuildResult(
    int IndexedEntries,
    long EnumeratedRecords,
    int ResolvedCandidates,
    string Root,
    UsnJournalState Journal,
    ChangeFilter Changes);

/// <summary>A reusable UTF-8 path being put together, grown on demand.</summary>
internal sealed class PathBuilder
{
    private byte[] _bytes = new byte[1024];
    private int _length;

    public ReadOnlySpan<byte> Bytes => _bytes.AsSpan(0, _length);

    public void Clear() => _length = 0;

    public void Append(ReadOnlySpan<byte> part)
    {
        if (_length + part.Length > _bytes.Length)
        {
            Array.Resize(ref _bytes, Math.Max(_bytes.Length * 2, _length + part.Length));
        }

        part.CopyTo(_bytes.AsSpan(_length));
        _length += part.Length;
    }

    public void AppendSeparatorIfNeeded()
    {
        if (_length == 0 || _bytes[_length - 1] != (byte)'\\')
        {
            Append("\\"u8);
        }
    }
}

/// <summary>
/// Every directory of a volume, packed: MFT record number, parent record
/// number and a UTF-8 name in a shared arena. Rows are found by id through an
/// open-addressing table and kept in the order they were first added, which
/// is the order the old dictionary enumerated them in. Storage grows in
/// fixed chunks, so growing never copies what is already there.
/// </summary>
internal sealed class DirectoryTable
{
    private const int ChunkBits = 16;
    private const int ChunkSize = 1 << ChunkBits;
    private const int ChunkMask = ChunkSize - 1;
    private const int ArenaPageSize = 1 << 20;

    // An NTFS path is at most 32,767 characters and every level adds at least
    // two, so a walk longer than this is a cycle in the parent links.
    private const int MaxDepth = 16_384;

    private const byte Written = 1;

    private readonly byte[] _root;
    private readonly List<Row[]> _rows = [];
    private readonly List<byte[]> _arena = [];
    private int _arenaUsed;
    private int[] _slots = new int[1 << 17];
    private int[]? _chain;
    private char[] _decode = new char[512];

    public DirectoryTable(string root)
    {
        string normalized = root.EndsWith('\\') ? root : root + "\\";
        _root = Encoding.UTF8.GetBytes(normalized);
    }

    public int Count { get; private set; }

    /// <summary>The path of the volume's root, which is not a row.</summary>
    public ReadOnlySpan<byte> Root => _root;

    public ulong IdAt(int index) => RowAt(index).Id;

    public bool IsWritten(int index) => (RowAt(index).Flags & Written) != 0;

    public void MarkWritten(int index) => RowAt(index).Flags |= Written;

    /// <summary>Adds a directory, or replaces the parent and name of one already added (the later record wins).</summary>
    public void Add(ulong id, ulong parentId, ReadOnlySpan<byte> nameUtf16)
    {
        int nameOffset = StoreName(nameUtf16, out ushort nameLength);

        int existing = Find(id);
        if (existing >= 0)
        {
            ref Row row = ref RowAt(existing);
            row.ParentId = parentId;
            row.NameOffset = nameOffset;
            row.NameLength = nameLength;
            return;
        }

        if ((Count + 1) * 2 > _slots.Length)
        {
            Rehash(_slots.Length * 2);
        }

        if ((Count & ChunkMask) == 0)
        {
            _rows.Add(new Row[ChunkSize]);
        }

        int index = Count++;
        RowAt(index) = new Row { Id = id, ParentId = parentId, NameOffset = nameOffset, NameLength = nameLength };
        Insert(id, index);
    }

    /// <summary>Done adding: the scratch space for names goes.</summary>
    public void Seal() => _decode = [];

    /// <summary>The row of directory <paramref name="id"/>, or -1.</summary>
    public int Find(ulong id)
    {
        int mask = _slots.Length - 1;
        for (int slot = Hash(id) & mask; ; slot = (slot + 1) & mask)
        {
            int entry = _slots[slot];
            if (entry == 0)
            {
                return -1;
            }

            if (RowAt(entry - 1).Id == id)
            {
                return entry - 1;
            }
        }
    }

    /// <summary>
    /// Puts the full path of row <paramref name="index"/> into
    /// <paramref name="path"/>, walking parent links up to the root. False when
    /// a link leads nowhere, to itself, or round in a cycle.
    /// </summary>
    public bool TryBuildPath(int index, PathBuilder path)
    {
        _chain ??= new int[64];
        int depth = 0;
        int current = index;
        _chain[depth++] = current;

        // A record naming itself as parent has no path, nor does one whose
        // links go round in a cycle.
        while (true)
        {
            ref Row row = ref RowAt(current);
            if (row.ParentId == UsnPathResolver.RootFileId)
            {
                break;
            }

            if (row.ParentId == row.Id || depth > MaxDepth)
            {
                return false;
            }

            int parent = Find(row.ParentId);
            if (parent < 0)
            {
                return false;
            }

            if (depth == _chain.Length)
            {
                Array.Resize(ref _chain, depth * 2);
            }

            _chain[depth++] = parent;
            current = parent;
        }

        path.Clear();
        path.Append(_root);

        for (int i = depth - 1; i >= 0; i--)
        {
            ref Row row = ref RowAt(_chain[i]);
            path.AppendSeparatorIfNeeded();
            path.Append(NameOf(row));
        }

        return true;
    }

    private ref Row RowAt(int index) => ref _rows[index >> ChunkBits][index & ChunkMask];

    private ReadOnlySpan<byte> NameOf(in Row row) =>
        _arena[row.NameOffset / ArenaPageSize].AsSpan(row.NameOffset % ArenaPageSize, row.NameLength);

    private int StoreName(ReadOnlySpan<byte> nameUtf16, out ushort length)
    {
        // Decoded through UTF-16 chars exactly as Encoding.Unicode.GetString
        // would, so an odd byte or a lone surrogate turns out the same.
        int chars = Encoding.Unicode.GetMaxCharCount(nameUtf16.Length);
        if (chars > _decode.Length)
        {
            _decode = new char[chars];
        }

        int charCount = Encoding.Unicode.GetChars(nameUtf16, _decode);
        ReadOnlySpan<char> name = _decode.AsSpan(0, charCount);
        int bytes = Encoding.UTF8.GetByteCount(name);

        if (_arena.Count == 0 || _arenaUsed + bytes > ArenaPageSize)
        {
            _arena.Add(new byte[Math.Max(ArenaPageSize, bytes)]);
            _arenaUsed = 0;
        }

        int page = _arena.Count - 1;
        Encoding.UTF8.GetBytes(name, _arena[page].AsSpan(_arenaUsed));
        int offset = (page * ArenaPageSize) + _arenaUsed;
        _arenaUsed += bytes;
        length = (ushort)bytes;
        return offset;
    }

    private void Rehash(int capacity)
    {
        _slots = new int[capacity];
        for (int i = 0; i < Count; i++)
        {
            Insert(RowAt(i).Id, i);
        }
    }

    private void Insert(ulong id, int index)
    {
        int mask = _slots.Length - 1;
        int slot = Hash(id) & mask;
        while (_slots[slot] != 0)
        {
            slot = (slot + 1) & mask;
        }

        _slots[slot] = index + 1;
    }

    private static int Hash(ulong id) => (int)((id * 0x9E3779B97F4A7C15UL) >> 33);

    private struct Row
    {
        public ulong Id;
        public ulong ParentId;
        public int NameOffset;
        public ushort NameLength;
        public byte Flags;
    }
}

/// <summary>
/// <see cref="UsnPathResolver.IsMetadataPath"/> and
/// <see cref="ChangeFilter.IsQuietPath"/> for UTF-8 paths, without making a
/// string. Every pattern is ASCII, so an ASCII path is lowered once and
/// searched as bytes; any other path goes through the string versions, which
/// stay the definition.
/// </summary>
internal sealed class DirectoryPathRules
{
    private readonly byte[][] _metadata = Lower(UsnPathResolver.MetadataFragments);
    private readonly byte[][] _quiet = Lower(ChangeFilter.QuietFragments);
    private readonly string? _indexDirectory;
    private readonly byte[]? _indexPrefix;
    private readonly bool _indexIsAscii;
    private byte[] _lowered = new byte[1024];

    public DirectoryPathRules(string? indexDirectory)
    {
        _indexDirectory = indexDirectory;
        _indexIsAscii = true;

        if (!string.IsNullOrEmpty(indexDirectory))
        {
            string withSlash = indexDirectory.EndsWith('\\') ? indexDirectory : indexDirectory + "\\";
            _indexIsAscii = Ascii.IsValid(withSlash);
            _indexPrefix = _indexIsAscii ? Encoding.ASCII.GetBytes(withSlash.ToLowerInvariant()) : null;
        }
    }

    public bool IsMetadata(ReadOnlySpan<byte> path)
    {
        if (!Ascii.IsValid(path))
        {
            return UsnPathResolver.IsMetadataPath(Encoding.UTF8.GetString(path));
        }

        return ContainsAny(LowerWithSlash(path), _metadata);
    }

    public bool IsQuiet(ReadOnlySpan<byte> path)
    {
        if (!_indexIsAscii || !Ascii.IsValid(path))
        {
            return ChangeFilter.IsQuietPath(Encoding.UTF8.GetString(path), _indexDirectory);
        }

        ReadOnlySpan<byte> lowered = LowerWithSlash(path);
        if (_indexPrefix is not null && lowered.StartsWith(_indexPrefix))
        {
            return true;
        }

        return ContainsAny(lowered, _quiet);
    }

    private ReadOnlySpan<byte> LowerWithSlash(ReadOnlySpan<byte> path)
    {
        if (path.Length + 1 > _lowered.Length)
        {
            _lowered = new byte[Math.Max(_lowered.Length * 2, path.Length + 1)];
        }

        Ascii.ToLower(path, _lowered, out int length);
        if (length == 0 || _lowered[length - 1] != (byte)'\\')
        {
            _lowered[length++] = (byte)'\\';
        }

        return _lowered.AsSpan(0, length);
    }

    private static bool ContainsAny(ReadOnlySpan<byte> lowered, byte[][] fragments)
    {
        foreach (byte[] fragment in fragments)
        {
            if (lowered.IndexOf(fragment) >= 0)
            {
                return true;
            }
        }

        return false;
    }

    private static byte[][] Lower(string[] fragments) =>
        [.. fragments.Select(fragment => Encoding.ASCII.GetBytes(fragment.ToLowerInvariant()))];
}
