using System.Buffers;
using System.Collections.Concurrent;
using System.Text;
using Glide.Core.Index.Usn;

namespace Glide.Core.Index;

/// <summary>
/// The changes a volume saw since its index file was last rebuilt: paths that
/// appeared and paths that went away. The service writes it beside the index
/// (<c>index-c.delta</c> next to <c>index-c.gidx</c>) within seconds of a
/// change, and searches lay it over the index, so a new or renamed file shows
/// up without rewriting a file of a million entries. A rebuild folds the delta
/// into the index and deletes it.
///
/// The format is UTF-8 text, one change per line after a header:
/// <c>+&lt;TAB&gt;d|f&lt;TAB&gt;path</c> for a path that exists now,
/// <c>-&lt;TAB&gt;path</c> for one that does not, and <c>x&lt;TAB&gt;path</c> for a
/// deleted folder: nothing the index holds below it exists any more. Lines are
/// in the order the changes happened, and the last line for a path wins.
///
/// Every operation is constant time but the ones that walk the whole delta
/// (saving, listing what was added), which a poll or a search does once.
/// </summary>
public sealed class IndexDelta
{
    public const string Extension = ".delta";
    private const string Header = "glide-delta 2";
    private const string PreviousHeader = "glide-delta 1";

    private static readonly ConcurrentDictionary<string, CachedDelta> Cache = new(StringComparer.OrdinalIgnoreCase);

    private readonly Dictionary<string, Change> _changes = new(StringComparer.OrdinalIgnoreCase);

    // Each change is numbered, so the order they happened in is known without
    // keeping a list that would have to be searched to move an entry to its end.
    private long _sequence;

    // Changes below a folder that was deleted after them are dropped, but not
    // one by one as folders go: a tree deleted bottom up would scan the delta
    // once per folder. Trees numbered above this have not been applied yet.
    private long _prunedThrough;

    // Built on demand and kept until the next change. A parsed delta builds
    // both before it is shared, so searches on several threads only read them.
    private string[]? _trees = [];
    private (string Path, bool IsDirectory)[]? _added = [];

    public static IndexDelta Empty { get; } = new();

    public int Count => _changes.Count;

    public int RemovedCount { get; private set; }

    /// <summary>Folders deleted as a whole; each may hide any number of index entries.</summary>
    public int RemovedTreeCount { get; private set; }

    public static string PathFor(string indexPath) => Path.ChangeExtension(indexPath, Extension);

    /// <summary>Records that <paramref name="path"/> exists now.</summary>
    public void Add(string path, bool isDirectory) => Set(path, removed: false, isDirectory, isTree: false);

    /// <summary>Records that <paramref name="path"/> no longer exists.</summary>
    public void Remove(string path) => Set(path, removed: true, isDirectory: false, isTree: false);

    /// <summary>
    /// Records that the folder <paramref name="path"/> is gone with everything
    /// in it. Index entries below it are hidden from then on, and changes
    /// recorded below it before now are dropped; ones recorded later, when the
    /// folder is made again, stand.
    /// </summary>
    public void RemoveTree(string path)
    {
        string folder = FolderOf(path);
        Remove(folder);
        Set(folder + "\\", removed: true, isDirectory: true, isTree: true);
    }

    public void Clear()
    {
        _changes.Clear();
        _sequence = 0;
        _prunedThrough = 0;
        _trees = [];
        _added = [];
        RemovedCount = 0;
        RemovedTreeCount = 0;
    }

    /// <summary>True when the delta says <paramref name="path"/> was added or removed; it then overrides the index.</summary>
    public bool Covers(string path) => _changes.ContainsKey(path);

    /// <summary>
    /// True when an index entry at <paramref name="path"/> must not be shown:
    /// the delta names the path itself, or a folder above it was deleted.
    /// </summary>
    public bool Hides(string path)
    {
        if (_changes.ContainsKey(path))
        {
            return true;
        }

        if (RemovedTreeCount == 0)
        {
            return false;
        }

        foreach (string prefix in Trees())
        {
            if (path.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }
        }

        return false;
    }

    public bool IsRemoved(string path) => _changes.TryGetValue(path, out Change change) && change.Removed;

    /// <summary>The paths that exist now according to the delta, oldest change first.</summary>
    public IReadOnlyList<(string Path, bool IsDirectory)> Added()
    {
        Prune();

        if (_added is null)
        {
            var added = new List<(long Sequence, string Path, bool IsDirectory)>();
            foreach (var (path, change) in _changes)
            {
                if (!change.Removed)
                {
                    added.Add((change.Sequence, path, change.IsDirectory));
                }
            }

            added.Sort((a, b) => a.Sequence.CompareTo(b.Sequence));
            _added = [.. added.Select(item => (item.Path, item.IsDirectory))];
        }

        return _added;
    }

    /// <summary>
    /// Writes the delta, replacing the file in one rename so a reader never sees
    /// half of it. An empty delta deletes the file; an <see cref="IOException"/>
    /// says the old file is still there.
    /// </summary>
    public void Save(string deltaPath)
    {
        Prune();

        if (Count == 0)
        {
            if (!Delete(deltaPath))
            {
                throw new IOException($"Cannot delete {deltaPath}; a reader holds it open.");
            }

            return;
        }

        // In the order the changes happened, sorted through pooled arrays: a
        // delta of thousands of entries would otherwise make large-heap garbage
        // on every save.
        int count = _changes.Count;
        long[] order = ArrayPool<long>.Shared.Rent(count);
        string[] paths = ArrayPool<string>.Shared.Rent(count);

        try
        {
            int i = 0;
            foreach (var (path, change) in _changes)
            {
                order[i] = change.Sequence;
                paths[i] = path;
                i++;
            }

            Array.Sort(order, paths, 0, count);

            string temporary = deltaPath + ".tmp";
            using (var writer = new StreamWriter(temporary, append: false, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false), bufferSize: 16 * 1024))
            {
                writer.Write(Header);
                writer.Write('\n');

                for (i = 0; i < count; i++)
                {
                    string path = paths[i];
                    Change change = _changes[path];

                    if (change.IsTree)
                    {
                        writer.Write("x\t");
                        writer.Write(path.AsSpan(0, path.Length - 1));
                    }
                    else if (change.Removed)
                    {
                        writer.Write("-\t");
                        writer.Write(path);
                    }
                    else
                    {
                        writer.Write(change.IsDirectory ? "+\td\t" : "+\tf\t");
                        writer.Write(path);
                    }

                    writer.Write('\n');
                }
            }

            File.Move(temporary, deltaPath, overwrite: true);
        }
        finally
        {
            ArrayPool<long>.Shared.Return(order);
            ArrayPool<string>.Shared.Return(paths, clearArray: true);
        }
    }

    /// <summary>Deletes the file. False when a reader holds it open; the next save replaces it.</summary>
    public static bool Delete(string deltaPath)
    {
        try
        {
            File.Delete(deltaPath);
            return true;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            return false;
        }
    }

    public static IndexDelta Parse(string text)
    {
        using var reader = new StringReader(text);
        return Parse(reader);
    }

    public static IndexDelta Parse(TextReader reader)
    {
        ArgumentNullException.ThrowIfNull(reader);

        var delta = new IndexDelta();

        string? header = reader.ReadLine();
        if (header != Header && header != PreviousHeader)
        {
            return delta;
        }

        // The file was pruned when it was written, so a tree line is taken as
        // it stands: entries after it below the same folder are newer and stay.
        while (reader.ReadLine() is string line)
        {
            if (line.StartsWith("-\t", StringComparison.Ordinal) && line.Length > 2)
            {
                delta.Remove(line[2..]);
            }
            else if (line.StartsWith("x\t", StringComparison.Ordinal) && line.Length > 2)
            {
                string folder = line[2..].TrimEnd('\\');
                if (folder.Length > 0 && !folder.EndsWith(':'))
                {
                    delta.Set(folder + "\\", removed: true, isDirectory: true, isTree: true);
                }
            }
            else if (line.Length > 4 && line[0] == '+' && line[1] == '\t' && line[3] == '\t')
            {
                delta.Add(line[4..], isDirectory: line[2] == 'd');
            }
        }

        delta._prunedThrough = delta._sequence;
        delta.Trees();
        delta.Added();
        return delta;
    }

    /// <summary>
    /// The delta beside <paramref name="indexPath"/>, read again only when the
    /// file changed. One stat per search; no delta file means an empty delta.
    /// </summary>
    public static IndexDelta LoadFor(string indexPath)
    {
        string deltaPath = PathFor(indexPath);

        try
        {
            var info = new FileInfo(deltaPath);
            if (!info.Exists)
            {
                Cache.TryRemove(deltaPath, out _);
                return Empty;
            }

            long length = info.Length;
            DateTime written = info.LastWriteTimeUtc;

            if (Cache.TryGetValue(deltaPath, out CachedDelta cached) && cached.Length == length && cached.Written == written)
            {
                return cached.Delta;
            }

            IndexDelta delta;
            using (var reader = new StreamReader(deltaPath, Encoding.UTF8, detectEncodingFromByteOrderMarks: false, bufferSize: 16 * 1024))
            {
                delta = Parse(reader);
            }

            Cache[deltaPath] = new CachedDelta(length, written, delta);
            return delta;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            return Cache.TryGetValue(deltaPath, out CachedDelta cached) ? cached.Delta : Empty;
        }
    }

    private static string FolderOf(string path)
    {
        ArgumentException.ThrowIfNullOrEmpty(path);

        string folder = path.TrimEnd('\\');
        if (folder.Length == 0 || folder.EndsWith(':'))
        {
            throw new ArgumentException("A volume root cannot be removed.", nameof(path));
        }

        return folder;
    }

    private void Set(string path, bool removed, bool isDirectory, bool isTree)
    {
        ArgumentException.ThrowIfNullOrEmpty(path);

        if (_changes.Remove(path, out Change previous))
        {
            Forget(previous);
        }

        var change = new Change(removed, isDirectory, isTree, ++_sequence);
        _changes[path] = change;

        if (removed)
        {
            RemovedCount++;
        }

        if (isTree)
        {
            RemovedTreeCount++;
            _trees = null;
        }

        _added = null;
    }

    private void Forget(Change change)
    {
        if (change.Removed)
        {
            RemovedCount--;
        }

        if (change.IsTree)
        {
            RemovedTreeCount--;
            _trees = null;
        }

        _added = null;
    }

    /// <summary>Drops the changes below each folder deleted after them.</summary>
    private void Prune()
    {
        if (_prunedThrough == _sequence)
        {
            return;
        }

        long before = _prunedThrough;
        _prunedThrough = _sequence;

        bool hasFreshTree = false;
        foreach (Change change in _changes.Values)
        {
            if (change.IsTree && change.Sequence > before)
            {
                hasFreshTree = true;
                break;
            }
        }

        if (!hasFreshTree)
        {
            return;
        }

        List<string>? stale = null;
        foreach (var (path, change) in _changes)
        {
            if (IsBelowTreeAfter(path, Math.Max(before, change.Sequence)))
            {
                (stale ??= []).Add(path);
            }
        }

        if (stale is not null)
        {
            foreach (string path in stale)
            {
                if (_changes.Remove(path, out Change change))
                {
                    Forget(change);
                }
            }
        }
    }

    /// <summary>
    /// True when a folder above <paramref name="path"/> was deleted after
    /// <paramref name="sequence"/>. Looks up each folder above the path, since
    /// thousands of folders can have been deleted.
    /// </summary>
    private bool IsBelowTreeAfter(string path, long sequence)
    {
        var changes = _changes.GetAlternateLookup<ReadOnlySpan<char>>();

        for (int at = path.IndexOf('\\'); at >= 0 && at + 1 < path.Length; at = path.IndexOf('\\', at + 1))
        {
            if (changes.TryGetValue(path.AsSpan(0, at + 1), out Change above) && above.IsTree && above.Sequence > sequence)
            {
                return true;
            }
        }

        return false;
    }

    private string[] Trees()
    {
        if (_trees is null)
        {
            var trees = new List<string>(RemovedTreeCount);
            foreach (var (path, change) in _changes)
            {
                if (change.IsTree)
                {
                    trees.Add(path);
                }
            }

            _trees = [.. trees];
        }

        return _trees;
    }

    private readonly record struct Change(bool Removed, bool IsDirectory, bool IsTree, long Sequence);

    private readonly record struct CachedDelta(long Length, DateTime Written, IndexDelta Delta);
}

/// <summary>
/// Turns journal records into delta changes. A record carries only its parent
/// directory's id, so the full path comes from <c>resolveDirectory</c>, which
/// the service backs with <see cref="UsnVolume.TryGetPathById"/>.
///
/// A directory that goes away, deleted or renamed, becomes one tree entry in
/// the delta, which hides everything the index holds below it at once. A
/// renamed directory's contents show up again under the new name only after a
/// rebuild, so a rename also sets <see cref="NeedsRebuild"/>.
///
/// The lookup is live, so a record read a second after the fact can name a
/// parent that is already gone: a folder made, filled and deleted between two
/// polls, or a tree deleted from the bottom up. Such a record is set aside.
/// NTFS deletes a folder only once it is empty, so the parent's own delete or
/// rename record follows in the journal, and that record accounts for it. A
/// parent that no such record names within <see cref="OrphanPatience"/>
/// batches is unexplained and sets <see cref="NeedsRebuild"/>.
/// </summary>
public sealed class IndexDeltaRecorder
{
    private const int MaxCachedDirectories = 4096;

    /// <summary>Batches an orphaned record may wait for its parent's removal record.</summary>
    private const int OrphanPatience = 2;

    /// <summary>
    /// Deleted folders a search checks every index row against, and which may
    /// each hide many rows a search has to read past. More than this and a
    /// rebuild is cheaper.
    /// </summary>
    public const int MaxRemovedTrees = 200;

    private readonly Func<ulong, string?> _resolveDirectory;
    private readonly Dictionary<ulong, string> _directories = [];

    // Parents that could not be found, by MFT record number, with the number of
    // batches they have waited; and the directories removed this batch.
    private readonly Dictionary<ulong, int> _missingParents = [];
    private readonly HashSet<ulong> _removedDirectories = [];

    public IndexDeltaRecorder(Func<ulong, string?> resolveDirectory)
    {
        _resolveDirectory = resolveDirectory ?? throw new ArgumentNullException(nameof(resolveDirectory));
    }

    public IndexDelta Delta { get; } = new();

    public bool NeedsRebuild { get; private set; }

    /// <summary>Applies one record. Returns true when the delta changed.</summary>
    public bool Apply(in UsnEntry entry)
    {
        bool removal = entry.IsRemoval;
        if (!removal && !entry.IsAddition)
        {
            return false;
        }

        bool renamedAway = (entry.Reason & UsnEntry.ReasonRenameOldName) != 0;

        if (entry.IsDirectory && removal)
        {
            // It accounts for any record set aside because this directory
            // could no longer be found.
            _removedDirectories.Add(entry.FileId & UsnPathResolver.MftRecordMask);

            if (renamedAway)
            {
                // Everything under it moved to paths only a rebuild can list,
                // and cached paths below it are stale. A deleted folder needs
                // neither: what was below it was deleted first.
                NeedsRebuild = true;
                _directories.Clear();
            }
        }

        string? parent = ResolveDirectory(entry.ParentId);
        if (parent is null)
        {
            ulong missing = entry.ParentId & UsnPathResolver.MftRecordMask;
            _missingParents.TryAdd(missing, 0);
            return false;
        }

        string path = parent.EndsWith('\\') ? parent + entry.Name : parent + "\\" + entry.Name;

        if (removal && entry.IsDirectory)
        {
            Delta.RemoveTree(path);
            if (Delta.RemovedTreeCount > MaxRemovedTrees)
            {
                NeedsRebuild = true;
            }
        }
        else if (removal)
        {
            Delta.Remove(path);
        }
        else
        {
            Delta.Add(path, entry.IsDirectory);
        }

        return true;
    }

    /// <summary>
    /// Called after each journal read. Parents named by a directory removal
    /// are accounted for; one still unexplained after
    /// <see cref="OrphanPatience"/> reads sets <see cref="NeedsRebuild"/>.
    /// </summary>
    public void EndBatch()
    {
        if (_missingParents.Count > 0)
        {
            foreach (ulong id in _missingParents.Keys.ToArray())
            {
                if (_removedDirectories.Contains(id))
                {
                    _missingParents.Remove(id);
                }
                else if (++_missingParents[id] >= OrphanPatience)
                {
                    NeedsRebuild = true;
                    _missingParents.Remove(id);
                }
            }
        }

        _removedDirectories.Clear();
    }

    /// <summary>After a rebuild: the index holds everything, start over.</summary>
    public void Reset()
    {
        Delta.Clear();
        _directories.Clear();
        _missingParents.Clear();
        _removedDirectories.Clear();
        NeedsRebuild = false;
    }

    private string? ResolveDirectory(ulong parentId)
    {
        if (_directories.TryGetValue(parentId, out string? cached))
        {
            return cached;
        }

        string? path = _resolveDirectory(parentId);
        if (path is null)
        {
            return null;
        }

        if (_directories.Count >= MaxCachedDirectories)
        {
            _directories.Clear();
        }

        _directories[parentId] = path;
        return path;
    }
}
