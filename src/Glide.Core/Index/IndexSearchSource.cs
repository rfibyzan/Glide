using System.Buffers;
using System.Text;
using Glide.Core.Search;
using Microsoft.Win32.SafeHandles;

namespace Glide.Core.Index;

/// <summary>
/// Searches an index file by streaming it. Nothing is mapped or cached beyond a
/// per-worker read buffer, so query cost is a sequential read instead of a heap
/// that has to stay resident. ASCII paths are scored as bytes, so a million
/// entries never turn into a million strings.
/// </summary>
public static class IndexSearchSource
{
    private const int MaxPathChars = 32 * 1024;
    private const int ParallelThresholdBytes = 2 * 1024 * 1024;
    private const int MaxWorkers = 8;

    public static IReadOnlyList<SearchResult> Search(string indexPath, string? query, int limit = 50, SearchConstraints? constraints = null, CancellationToken cancellation = default)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(indexPath);

        if (limit <= 0)
        {
            return Array.Empty<SearchResult>();
        }

        string[] terms = QueryParser.Parse(query);

        using SafeFileHandle handle = IndexFile.OpenHandle(indexPath);
        IndexHeader header = IndexFile.ReadHeader(handle);

        if (terms.Length == 0 && constraints is null)
        {
            return First(handle, header, limit);
        }

        byte[][]? termBytes = AsciiTerms(terms);
        int workers = WorkCount(header.RecordsLength);

        return workers == 1
            ? ScanRange(handle, header.RecordsOffset, header.RecordsOffset + header.RecordsLength, terms, termBytes, limit, constraints, cancellation)
            : ScanInParallel(indexPath, header, terms, termBytes, limit, workers, constraints, cancellation);
    }

    /// <summary>
    /// Searches several index files, one per volume, and merges the top lists with
    /// the same rules a single file uses. A query that spans volumes must rank
    /// exactly as if every entry lived in one index.
    /// </summary>
    public static IReadOnlyList<SearchResult> SearchMany(
        IReadOnlyList<string> indexPaths,
        string? query,
        int limit = 50,
        SearchConstraints? constraints = null,
        CancellationToken cancellation = default)
    {
        ArgumentNullException.ThrowIfNull(indexPaths);

        if (indexPaths.Count == 0 || limit <= 0)
        {
            return Array.Empty<SearchResult>();
        }

        string[] terms = QueryParser.Parse(query);
        bool listing = terms.Length == 0 && constraints is null;

        // The service's recent changes, one small file per volume, read again
        // only when it changed. The empty-query listing ignores them.
        var deltas = new IndexDelta[indexPaths.Count];
        bool anyDelta = false;

        for (int i = 0; i < indexPaths.Count; i++)
        {
            deltas[i] = listing ? IndexDelta.Empty : IndexDelta.LoadFor(indexPaths[i]);
            anyDelta |= deltas[i].Count > 0;
        }

        if (indexPaths.Count == 1 && !anyDelta)
        {
            return Search(indexPaths[0], query, limit, constraints, cancellation);
        }

        if (listing)
        {
            var prefix = new List<SearchResult>(limit);

            foreach (string indexPath in indexPaths)
            {
                prefix.AddRange(Search(indexPath, query, limit - prefix.Count, constraints));

                if (prefix.Count == limit)
                {
                    break;
                }
            }

            return prefix;
        }

        var merged = new List<SearchResult>(limit);

        for (int i = 0; i < indexPaths.Count; i++)
        {
            string indexPath = indexPaths[i];
            if (!CoversScope(indexPath, constraints))
            {
                continue;
            }

            IndexDelta delta = deltas[i];

            // The delta overrides the index for every path it names: a removed
            // path is dropped, an added one is scored from the delta, so neither
            // shows twice, and everything below a deleted folder is dropped.
            // Ask the index for enough extra rows to stay full after the
            // removed ones are dropped; a deleted folder can hide many, so it
            // counts for more than one path.
            // If the delta still hid so many that the list came up short, and
            // the index had more, ask again for more: a folder deleted with
            // thousands of matching files in it must not leave the list empty.
            int fetch = limit + Math.Min(delta.RemovedCount + (delta.RemovedTreeCount * RowsPerDeletedFolder), MaxDeltaOverfetch);
            var visible = new List<SearchResult>(limit);

            while (true)
            {
                IReadOnlyList<SearchResult> candidates = Search(indexPath, query, fetch, constraints, cancellation);
                visible.Clear();

                foreach (SearchResult candidate in candidates)
                {
                    if (delta.Count == 0 || !delta.Hides(candidate.Entry.Path))
                    {
                        visible.Add(candidate);
                    }
                }

                if (visible.Count >= limit || candidates.Count < fetch || fetch >= MaxRefetch)
                {
                    break;
                }

                fetch = Math.Min(fetch * 4, MaxRefetch);
            }

            foreach (SearchResult candidate in visible)
            {
                EntryScorer.Insert(merged, candidate.Score, candidate.Entry.Path, candidate.Entry.IsDirectory, limit);
            }

            foreach ((string path, bool isDirectory) in delta.Added())
            {
                if (constraints is not null && !constraints.Accepts(path.AsSpan(), isDirectory))
                {
                    continue;
                }

                if (EntryScorer.TryScore(path.AsSpan(), terms, out int score))
                {
                    EntryScorer.Insert(merged, score, path, isDirectory, limit);
                }
            }
        }

        EntryScorer.FillPositions(merged, terms);
        return merged;
    }

    private const int MaxDeltaOverfetch = 1000;
    private const int RowsPerDeletedFolder = 50;
    private const int MaxRefetch = 16_000;

    public static int Count(string indexPath)
    {
        using SafeFileHandle handle = IndexFile.OpenHandle(indexPath);
        return (int)IndexFile.ReadHeader(handle).Count;
    }

    /// <summary>
    /// The service names files <c>index-c.gidx</c>, one per volume, so a query
    /// scoped to <c>D:\</c> can skip reading every other volume's file.
    /// Files named differently are always searched.
    /// </summary>
    public static bool CoversScope(string indexPath, SearchConstraints? constraints)
    {
        if (constraints?.ScopeDrive is not char drive)
        {
            return true;
        }

        string name = Path.GetFileNameWithoutExtension(indexPath);
        if (name.Length == 7 && name.StartsWith("index-", StringComparison.OrdinalIgnoreCase) && char.IsAsciiLetter(name[6]))
        {
            return char.ToUpperInvariant(name[6]) == drive;
        }

        return true;
    }

    private static int WorkCount(long recordsLength)
    {
        int cpus = Environment.ProcessorCount;

        return cpus <= 1 || recordsLength < ParallelThresholdBytes
            ? 1
            : Math.Min(MaxWorkers, cpus);
    }

    private static List<SearchResult> ScanInParallel(
        string indexPath,
        IndexHeader header,
        string[] terms,
        byte[][]? termBytes,
        int limit,
        int workers,
        SearchConstraints? constraints,
        CancellationToken cancellation)
    {
        long[] bounds = ChunkBounds(indexPath, header, workers);
        var parts = new List<SearchResult>[workers];

        var options = new ParallelOptions { CancellationToken = cancellation };

        Parallel.For(0, workers, options, worker =>
        {
            long start = bounds[worker];
            long end = bounds[worker + 1];

            if (start >= end)
            {
                parts[worker] = new List<SearchResult>();
                return;
            }

            // Each worker opens its own handle. Reads on one synchronous handle
            // are serialized by the file object, and opening the handle for
            // overlapped I/O instead makes RandomAccess fault under NativeAOT.
            using SafeFileHandle handle = IndexFile.OpenHandle(indexPath);
            parts[worker] = ScanRange(handle, start, end, terms, termBytes, limit, constraints, cancellation);
        });

        var merged = new List<SearchResult>(limit);

        foreach (List<SearchResult> part in parts)
        {
            foreach (SearchResult candidate in part)
            {
                EntryScorer.Insert(merged, candidate.Score, candidate.Entry.Path, candidate.Entry.IsDirectory, limit);
            }
        }

        EntryScorer.FillPositions(merged, terms);
        return merged;
    }

    /// <summary>
    /// Splits the record area into one range per worker, each starting on a record.
    /// The split is computed once so adjacent workers agree on every boundary: a
    /// record belongs to exactly one range.
    /// </summary>
    private static long[] ChunkBounds(string indexPath, IndexHeader header, int workers)
    {
        long first = header.RecordsOffset;
        long end = header.RecordsOffset + header.RecordsLength;
        long chunk = (header.RecordsLength + workers - 1) / workers;
        var bounds = new long[workers + 1];
        bounds[0] = first;
        bounds[workers] = end;

        using SafeFileHandle handle = IndexFile.OpenHandle(indexPath);

        for (int i = 1; i < workers; i++)
        {
            long target = Math.Min(end, first + (i * chunk));
            bounds[i] = Math.Max(bounds[i - 1], RecordStartAtOrAfter(handle, first, end, target));
        }

        return bounds;
    }

    /// <summary>
    /// Finds the first record that starts at or after <paramref name="target"/>.
    /// A record is a flags byte, a non-empty path with no NUL, and a NUL. The flags
    /// byte itself can be 0, so a NUL is a terminator only when the byte before it
    /// is not NUL; a NUL right after a terminator is the next record's flags.
    /// </summary>
    private static long RecordStartAtOrAfter(SafeFileHandle handle, long first, long end, long target)
    {
        if (target <= first)
        {
            return first;
        }

        Span<byte> probe = stackalloc byte[4096];
        long position = target - 1;
        bool previousIsNul = false;
        bool havePrevious = false;

        if (position - 1 >= first)
        {
            Span<byte> one = stackalloc byte[1];
            if (RandomAccess.Read(handle, one, position - 1) == 1)
            {
                previousIsNul = one[0] == 0;
                havePrevious = true;
            }
        }

        while (position < end)
        {
            int wanted = (int)Math.Min(probe.Length, end - position);
            int read = RandomAccess.Read(handle, probe[..wanted], position);

            if (read <= 0)
            {
                break;
            }

            for (int i = 0; i < read; i++)
            {
                bool isNul = probe[i] == 0;

                if (isNul && havePrevious)
                {
                    // A NUL after a NUL is a zero flags byte: its record starts here.
                    // A NUL after a path byte ends a record: the next one starts after it.
                    long start = previousIsNul ? position + i : position + i + 1;
                    if (start >= target)
                    {
                        return start;
                    }
                }

                previousIsNul = isNul;
                havePrevious = true;
            }

            position += read;
        }

        return end;
    }

    private static List<SearchResult> First(SafeFileHandle handle, IndexHeader header, int limit)
    {
        var results = new List<SearchResult>(Math.Min(limit, 64));
        using var reader = new RecordReader(handle, header.RecordsOffset, header.RecordsOffset + header.RecordsLength);

        while (results.Count < limit && reader.TryNext(out byte flags, out ReadOnlySpan<byte> path))
        {
            results.Add(new SearchResult(
                new FileEntry(Decode(path), IsDirectory(flags), 0, default),
                0,
                Array.Empty<int>()));
        }

        return results;
    }

    private static List<SearchResult> ScanRange(
        SafeFileHandle handle,
        long start,
        long end,
        string[] terms,
        byte[][]? termBytes,
        int limit,
        SearchConstraints? constraints = null,
        CancellationToken cancellation = default)
    {
        var top = new TopBuffer(limit);
        char[] pathBuffer = ArrayPool<char>.Shared.Rent(MaxPathChars);

        try
        {
            using var reader = new RecordReader(handle, start, end);

            int sinceCheck = 0;

            while (reader.TryNext(out byte flags, out ReadOnlySpan<byte> pathBytes))
            {
                // A newer keystroke supersedes this query; stop within a few
                // thousand rows instead of finishing a scan nobody will see.
                if (++sinceCheck == 4096)
                {
                    sinceCheck = 0;
                    cancellation.ThrowIfCancellationRequested();
                }

                bool isAscii = (flags & IndexFile.AsciiPathFlag) != 0;

                if (constraints is not null && !constraints.Accepts(pathBytes, IsDirectory(flags)))
                {
                    continue;
                }

                int score;

                if (termBytes is not null && isAscii)
                {
                    if (!EntryScorer.TryScore(pathBytes, termBytes, out score))
                    {
                        continue;
                    }
                }
                else
                {
                    if (pathBytes.Length > MaxPathChars * 3)
                    {
                        continue;
                    }

                    int pathLength = Decode(pathBytes, pathBuffer);
                    if (!EntryScorer.TryScore(pathBuffer.AsSpan(0, pathLength), terms, out score))
                    {
                        continue;
                    }
                }

                top.Offer(score, pathBytes, isAscii, IsDirectory(flags));
            }
        }
        finally
        {
            ArrayPool<char>.Shared.Return(pathBuffer);
        }

        EntryScorer.FillPositions(top.Rows, terms);
        return top.Rows;
    }

    private static byte[][]? AsciiTerms(string[] terms)
    {
        var encoded = new byte[terms.Length][];

        for (int i = 0; i < terms.Length; i++)
        {
            foreach (char c in terms[i])
            {
                if (c > 127)
                {
                    return null;
                }
            }

            encoded[i] = Encoding.ASCII.GetBytes(terms[i]);
        }

        return encoded;
    }

    private static string Decode(ReadOnlySpan<byte> bytes)
    {
        return Encoding.UTF8.GetString(bytes);
    }

    private static int Decode(ReadOnlySpan<byte> bytes, Span<char> chars)
    {
        return Ascii.IsValid(bytes)
            ? Encoding.Latin1.GetChars(bytes, chars)
            : Encoding.UTF8.GetChars(bytes, chars);
    }

    private static bool IsDirectory(byte flags)
    {
        return (flags & IndexFile.DirectoryFlag) != 0;
    }
}

/// <summary>
/// The best few rows for one scanned range. Candidates are compared as bytes
/// until they can actually enter the list, so a query that ties on thousands of
/// entries does not decode and allocate a string for each tie. When the current
/// worst row is not ASCII, the byte comparison is skipped and the exact
/// character-based rules decide, because UTF-8 byte order is not guaranteed to
/// agree with UTF-16 code-unit order outside ASCII.
/// </summary>
internal sealed class TopBuffer
{
    private readonly int _limit;
    private readonly List<SearchResult> _rows;
    private byte[]? _worstPath;
    private int _worstNameLength;

    internal TopBuffer(int limit)
    {
        _limit = limit;
        _rows = new List<SearchResult>(Math.Min(limit, 64));
    }

    internal List<SearchResult> Rows => _rows;

    internal void Offer(int score, ReadOnlySpan<byte> path, bool isAscii, bool isDirectory)
    {
        if (_rows.Count == _limit && isAscii && !BeatsWorst(score, path))
        {
            return;
        }

        EntryScorer.Insert(_rows, score, Decode(path), isDirectory, _limit);
        RefreshWorst();
    }

    private bool BeatsWorst(int score, ReadOnlySpan<byte> path)
    {
        int worst = _rows[^1].Score;
        if (score != worst)
        {
            return score > worst;
        }

        if (_worstPath is null)
        {
            return true;
        }

        int byNameLength = NameLength(path).CompareTo(_worstNameLength);
        if (byNameLength != 0)
        {
            return byNameLength < 0;
        }

        return path.SequenceCompareTo(_worstPath) < 0;
    }

    private void RefreshWorst()
    {
        if (_rows.Count < _limit)
        {
            return;
        }

        string path = _rows[^1].Entry.Path;
        _worstPath = null;

        foreach (char c in path)
        {
            if (c > 127)
            {
                return;
            }
        }

        _worstNameLength = EntryScorer.NameOf(path.AsSpan()).Length;
        _worstPath = Encoding.UTF8.GetBytes(path);
    }

    private static ReadOnlySpan<byte> NameOfBytes(ReadOnlySpan<byte> path)
    {
        int separator = path.LastIndexOfAny((byte)'\\', (byte)'/');
        return separator < 0 ? path : path[(separator + 1)..];
    }

    private static int NameLength(ReadOnlySpan<byte> path)
    {
        return NameOfBytes(path).Length;
    }

    private static string Decode(ReadOnlySpan<byte> bytes)
    {
        return Encoding.UTF8.GetString(bytes);
    }
}

/// <summary>
/// Splits a byte range of the record area into flags and path bytes without
/// allocating per entry. The range must start on a record boundary.
/// </summary>
internal sealed class RecordReader : IDisposable
{
    private const int DefaultCapacity = 128 * 1024;

    private readonly SafeFileHandle _handle;
    private readonly byte[] _buffer;
    private readonly long _end;
    private long _position;
    private int _start;
    private int _count;

    internal RecordReader(SafeFileHandle handle, long start, long end)
    {
        _handle = handle;
        _end = end;
        _buffer = ArrayPool<byte>.Shared.Rent(DefaultCapacity);
        _position = start;
    }

    internal bool TryNext(out byte flags, out ReadOnlySpan<byte> path)
    {
        while (true)
        {
            if (_start < _count)
            {
                int nul = _buffer.AsSpan(_start + 1, _count - _start - 1).IndexOf((byte)0);
                if (nul >= 0)
                {
                    flags = _buffer[_start];
                    path = _buffer.AsSpan(_start + 1, nul);
                    _start += nul + 2;
                    return true;
                }
            }

            if (_start > 0)
            {
                Buffer.BlockCopy(_buffer, _start, _buffer, 0, _count - _start);
                _count -= _start;
                _start = 0;
            }

            if (_count == _buffer.Length)
            {
                throw new InvalidDataException("Index record is longer than the read buffer.");
            }

            if (_position >= _end)
            {
                flags = 0;
                path = default;
                return false;
            }

            int wanted = (int)Math.Min(_buffer.Length - _count, _end - _position);
            int read = RandomAccess.Read(_handle, _buffer.AsSpan(_count, wanted), _position);

            if (read <= 0)
            {
                throw new InvalidDataException("Index file ends inside the record area.");
            }

            _count += read;
            _position += read;
        }
    }

    public void Dispose()
    {
        ArrayPool<byte>.Shared.Return(_buffer);
    }
}
