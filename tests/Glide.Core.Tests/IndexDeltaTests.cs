using System.Buffers.Binary;
using System.Text;
using Glide.Core.Index;
using Glide.Core.Index.Usn;
using Glide.Core.Search;

namespace Glide.Core.Tests;

public sealed class IndexDeltaTests : IDisposable
{
    private readonly string _directory = Path.Combine(Path.GetTempPath(), "GlideDelta_" + Guid.NewGuid().ToString("N"));
    private readonly string _index;

    public IndexDeltaTests()
    {
        Directory.CreateDirectory(_directory);
        _index = Path.Combine(_directory, "index-c.gidx");
    }

    public void Dispose() => Directory.Delete(_directory, recursive: true);

    private static FileEntry FileAt(string path) => new(path, false, 0, default);

    private void WriteIndex(params string[] paths) => IndexWriter.Write(_index, paths.Select(FileAt));

    [Fact]
    public void SaveAndParse_RoundTripsTheLastChangePerPath()
    {
        var delta = new IndexDelta();
        delta.Add(@"C:\a\new.txt", isDirectory: false);
        delta.Add(@"C:\a\folder", isDirectory: true);
        delta.Remove(@"C:\a\old.txt");
        delta.Add(@"C:\a\OLD.txt", isDirectory: false); // same path, other case: re-created

        string file = IndexDelta.PathFor(_index);
        delta.Save(file);
        IndexDelta read = IndexDelta.Parse(File.ReadAllText(file));

        Assert.Equal(3, read.Count);
        Assert.Equal(0, read.RemovedCount);
        Assert.Equal(
            [(@"C:\a\new.txt", false), (@"C:\a\folder", true), (@"C:\a\OLD.txt", false)],
            read.Added().ToArray());
    }

    [Fact]
    public void Save_OfAnEmptyDeltaDeletesTheFile()
    {
        string file = IndexDelta.PathFor(_index);
        File.WriteAllText(file, "glide-delta 1\n-\tC:\\x\n");

        new IndexDelta().Save(file);

        Assert.False(File.Exists(file));
    }

    [Fact]
    public void SearchMany_ShowsAddedFilesAndHidesRemovedOnes()
    {
        WriteIndex(@"C:\Users\me\Downloads\download.jpeg", @"C:\Users\me\Documents\report.md");

        var delta = new IndexDelta();
        delta.Remove(@"C:\Users\me\Downloads\download.jpeg");
        delta.Add(@"C:\Users\me\Downloads\download.jpg", isDirectory: false);
        delta.Save(IndexDelta.PathFor(_index));

        string[] found = [.. IndexSearchSource.SearchMany([_index], "download", 10).Select(r => r.Entry.Path)];

        Assert.Equal([@"C:\Users\me\Downloads\download.jpg"], found);
    }

    [Fact]
    public void SearchMany_DoesNotListAPathTwiceWhenTheIndexAlreadyHasIt()
    {
        WriteIndex(@"C:\notes\plan.txt");

        var delta = new IndexDelta();
        delta.Add(@"C:\notes\plan.txt", isDirectory: false);
        delta.Save(IndexDelta.PathFor(_index));

        Assert.Single(IndexSearchSource.SearchMany([_index], "plan", 10));
    }

    [Fact]
    public void SearchMany_AppliesConstraintsToAddedPaths()
    {
        WriteIndex(@"C:\x\other.txt");

        var delta = new IndexDelta();
        delta.Add(@"C:\x\budget.xlsx", isDirectory: false);
        delta.Add(@"C:\x\budget", isDirectory: true);
        delta.Save(IndexDelta.PathFor(_index));

        var foldersOnly = new SearchConstraints(foldersOnly: true, filesOnly: false, extensions: null, scope: null);
        string[] found = [.. IndexSearchSource.SearchMany([_index], "budget", 10, foldersOnly).Select(r => r.Entry.Path)];

        Assert.Equal([@"C:\x\budget"], found);
    }

    [Fact]
    public void SearchMany_PicksUpADeltaWrittenAfterAnEarlierSearch()
    {
        WriteIndex(@"C:\x\alpha.txt");
        Assert.Empty(IndexSearchSource.SearchMany([_index], "brandnew", 10));

        var delta = new IndexDelta();
        delta.Add(@"C:\x\brandnew.txt", isDirectory: false);
        delta.Save(IndexDelta.PathFor(_index));

        Assert.Single(IndexSearchSource.SearchMany([_index], "brandnew", 10));
    }

    [Fact]
    public void Recorder_TurnsJournalRecordsIntoChanges()
    {
        var recorder = new IndexDeltaRecorder(id => id == 40 ? @"C:\Users\me\Downloads" : null);

        Assert.True(recorder.Apply(new UsnEntry(1, 40, 0, "a.crdownload", UsnEntry.ReasonFileCreate)));
        Assert.True(recorder.Apply(new UsnEntry(1, 40, 0, "a.crdownload", UsnEntry.ReasonRenameOldName)));
        Assert.True(recorder.Apply(new UsnEntry(1, 40, 0, "a.zip", UsnEntry.ReasonRenameNewName)));

        Assert.True(recorder.Delta.IsRemoved(@"C:\Users\me\Downloads\a.crdownload"));
        Assert.Equal([(@"C:\Users\me\Downloads\a.zip", false)], recorder.Delta.Added().ToArray());
        Assert.False(recorder.NeedsRebuild);
    }

    [Fact]
    public void Recorder_TreatsCreateAndDeleteInOneRecordAsGone()
    {
        var recorder = new IndexDeltaRecorder(_ => @"C:\t");

        recorder.Apply(new UsnEntry(1, 40, 0, "x.tmp", UsnEntry.ReasonFileCreate | UsnEntry.ReasonFileDelete));

        Assert.True(recorder.Delta.IsRemoved(@"C:\t\x.tmp"));
    }

    [Fact]
    public void Recorder_AsksForARebuildWhenAFolderMovesOrAParentIsGone()
    {
        var moved = new IndexDeltaRecorder(_ => @"C:\");
        moved.Apply(new UsnEntry(7, 5, UsnEntry.DirectoryAttribute, "Projects", UsnEntry.ReasonRenameOldName));
        Assert.True(moved.NeedsRebuild);
        Assert.True(moved.Delta.IsRemoved(@"C:\Projects"));

        // A parent no removal record explains: a rebuild, after a batch of grace.
        var orphan = new IndexDeltaRecorder(_ => null);
        Assert.False(orphan.Apply(new UsnEntry(8, 99, 0, "lost.txt", UsnEntry.ReasonFileCreate)));
        orphan.EndBatch();
        Assert.False(orphan.NeedsRebuild);
        orphan.EndBatch();
        Assert.True(orphan.NeedsRebuild);

        moved.Reset();
        Assert.False(moved.NeedsRebuild);
        Assert.Equal(0, moved.Delta.Count);
    }

    [Fact]
    public void Recorder_RecordsADeletedFolderAsATreeInsteadOfAskingForARebuild()
    {
        var recorder = new IndexDeltaRecorder(id => id == 40 ? @"C:\work" : null);

        Assert.True(recorder.Apply(new UsnEntry(7, 40, UsnEntry.DirectoryAttribute, "build", UsnEntry.ReasonFileDelete)));
        recorder.EndBatch();

        Assert.False(recorder.NeedsRebuild);
        Assert.True(recorder.Delta.Hides(@"C:\work\build"));
        Assert.True(recorder.Delta.Hides(@"C:\work\BUILD\obj\a.dll"));
        Assert.False(recorder.Delta.Hides(@"C:\work\build2\a.dll"));
        Assert.Empty(recorder.Delta.Added());
    }

    [Fact]
    public void Recorder_AccountsForRecordsWhoseFolderWasDeletedBeforeThePoll()
    {
        // A tree deleted bottom up between two polls: by the time the records
        // are read, only the top folder's parent can still be found.
        var recorder = new IndexDeltaRecorder(id => id == 40 ? @"C:\work" : null);

        Assert.False(recorder.Apply(new UsnEntry(30, 8, 0, "a.obj", UsnEntry.ReasonFileDelete)));
        Assert.False(recorder.Apply(new UsnEntry(8, 7, UsnEntry.DirectoryAttribute, "obj", UsnEntry.ReasonFileDelete)));
        recorder.EndBatch();
        Assert.True(recorder.Apply(new UsnEntry(7, 40, UsnEntry.DirectoryAttribute, "build", UsnEntry.ReasonFileDelete)));
        recorder.EndBatch();
        recorder.EndBatch();

        Assert.False(recorder.NeedsRebuild);
        Assert.True(recorder.Delta.Hides(@"C:\work\build\obj\a.obj"));
    }

    [Fact]
    public void Recorder_StillAsksForARebuildWhenAFolderIsRenamed()
    {
        var recorder = new IndexDeltaRecorder(_ => @"C:\work");

        recorder.Apply(new UsnEntry(7, 40, UsnEntry.DirectoryAttribute, "build", UsnEntry.ReasonRenameOldName));

        Assert.True(recorder.NeedsRebuild);

        // The old paths go at once, a folder sent to the Recycle Bin included;
        // the new ones wait for the rebuild.
        Assert.True(recorder.Delta.Hides(@"C:\work\build\report.txt"));
    }

    [Fact]
    public void Recorder_AsksForARebuildOnceTooManyFoldersAreDeleted()
    {
        var recorder = new IndexDeltaRecorder(_ => @"C:\work");

        for (ulong id = 0; id <= IndexDeltaRecorder.MaxRemovedTrees; id++)
        {
            recorder.Apply(new UsnEntry(100 + id, 40, UsnEntry.DirectoryAttribute, "d" + id, UsnEntry.ReasonFileDelete));
        }

        Assert.True(recorder.NeedsRebuild);
    }

    [Fact]
    public void Tree_DropsOnlyTheChangesMadeBelowItBeforeIt()
    {
        var delta = new IndexDelta();
        delta.Add(@"C:\work\build\a\old.txt", isDirectory: false);
        delta.Add(@"C:\work\build-two\keep.txt", isDirectory: false);
        delta.RemoveTree(@"C:\work\build\a");
        delta.RemoveTree(@"C:\work\build");
        delta.Add(@"C:\work\build\fresh.txt", isDirectory: false);

        Assert.Equal([(@"C:\work\build-two\keep.txt", false), (@"C:\work\build\fresh.txt", false)], delta.Added().ToArray());
        Assert.Equal(1, delta.RemovedTreeCount);
        Assert.True(delta.Hides(@"C:\work\build\a\old.txt"));
    }

    [Fact]
    public void Tree_DropsChangesBelowItInAnyLetterCase()
    {
        var delta = new IndexDelta();
        delta.Add(@"C:\Work\Build\Deep\Ärger.txt", isDirectory: false);
        delta.Add(@"C:\Work\Builder.txt", isDirectory: false);
        delta.Add(@"D:\Work\Build\kept.txt", isDirectory: false);
        Assert.Equal(3, delta.Added().Count);

        delta.RemoveTree(@"c:\WORK\build");

        Assert.Equal([(@"C:\Work\Builder.txt", false), (@"D:\Work\Build\kept.txt", false)], delta.Added().ToArray());
    }

    [Fact]
    public void Tree_DeletingABigTreeBottomUpStaysLinear()
    {
        // node_modules: thousands of folders, each reported deleted on its own.
        var delta = new IndexDelta();
        for (int i = 0; i < 20_000; i++)
        {
            delta.Add($@"C:\app\node_modules\p{i % 3000}\f{i}.js", isDirectory: false);
        }

        var clock = System.Diagnostics.Stopwatch.StartNew();
        for (int i = 0; i < 3000; i++)
        {
            delta.RemoveTree($@"C:\app\node_modules\p{i}");
        }

        delta.RemoveTree(@"C:\app\node_modules");
        Assert.Empty(delta.Added());
        clock.Stop();

        Assert.Equal(2, delta.Count); // the folder and its tree entry
        Assert.True(clock.ElapsedMilliseconds < 2000, $"took {clock.ElapsedMilliseconds} ms");
    }

    [Fact]
    public void SearchMany_ReadsPastADeletedFolderFullOfMatches()
    {
        string[] paths = [.. Enumerable.Range(0, 3000).Select(i => $@"C:\gone\report{i}.txt"), @"C:\kept\report.txt"];
        WriteIndex(paths);

        var delta = new IndexDelta();
        delta.RemoveTree(@"C:\gone");
        delta.Save(IndexDelta.PathFor(_index));

        string[] found = [.. IndexSearchSource.SearchMany([_index], "report", 10).Select(r => r.Entry.Path)];

        Assert.Equal([@"C:\kept\report.txt"], found);
    }

    [Fact]
    public void Tree_RoundTripsAndLetsAFolderMadeAgainShowItsNewFiles()
    {
        var delta = new IndexDelta();
        delta.Add(@"C:\work\build\old.txt", isDirectory: false);
        delta.RemoveTree(@"C:\work\build");
        delta.Add(@"C:\work\build", isDirectory: true);
        delta.Add(@"C:\work\build\new.txt", isDirectory: false);

        string file = IndexDelta.PathFor(_index);
        delta.Save(file);
        IndexDelta read = IndexDelta.Parse(File.ReadAllText(file));

        Assert.Equal(1, read.RemovedTreeCount);
        Assert.True(read.Hides(@"C:\work\build\old.txt"));
        Assert.Equal([(@"C:\work\build", true), (@"C:\work\build\new.txt", false)], read.Added().ToArray());
    }

    [Fact]
    public void Parse_StillReadsTheFirstFormat()
    {
        IndexDelta read = IndexDelta.Parse("glide-delta 1\n-\tC:\\x.txt\n+\tf\tC:\\y.txt\n");

        Assert.True(read.IsRemoved(@"C:\x.txt"));
        Assert.Equal([(@"C:\y.txt", false)], read.Added().ToArray());
    }

    [Fact]
    public void SearchMany_HidesIndexEntriesBelowADeletedFolder()
    {
        WriteIndex(@"C:\work\build\report.txt", @"C:\work\docs\report.txt");

        var delta = new IndexDelta();
        delta.RemoveTree(@"C:\work\build");
        delta.Save(IndexDelta.PathFor(_index));

        string[] found = [.. IndexSearchSource.SearchMany([_index], "report", 10).Select(r => r.Entry.Path)];

        Assert.Equal([@"C:\work\docs\report.txt"], found);
    }

    [Fact]
    public void Recorder_IgnoresRecordsThatChangeNoName()
    {
        var recorder = new IndexDeltaRecorder(_ => @"C:\");

        Assert.False(recorder.Apply(new UsnEntry(1, 5, 0, "data.db", Reason: 0x1 /* DATA_OVERWRITE */)));
        Assert.Equal(0, recorder.Delta.Count);
    }

    [Fact]
    public void Parser_ReadsTheReason()
    {
        byte[] encoded = Encoding.Unicode.GetBytes("a.txt");
        int length = (UsnRecordParser.V2HeaderSize + encoded.Length + 7) & ~7;
        byte[] record = new byte[length];
        BinaryPrimitives.WriteInt32LittleEndian(record, length);
        BinaryPrimitives.WriteUInt16LittleEndian(record.AsSpan(4), 2);
        BinaryPrimitives.WriteUInt64LittleEndian(record.AsSpan(8), 11);
        BinaryPrimitives.WriteUInt64LittleEndian(record.AsSpan(16), 5);
        BinaryPrimitives.WriteUInt32LittleEndian(record.AsSpan(40), UsnEntry.ReasonRenameNewName);
        BinaryPrimitives.WriteUInt16LittleEndian(record.AsSpan(56), (ushort)encoded.Length);
        BinaryPrimitives.WriteUInt16LittleEndian(record.AsSpan(58), UsnRecordParser.V2HeaderSize);
        encoded.CopyTo(record, UsnRecordParser.V2HeaderSize);

        int offset = 0;
        Assert.True(UsnRecordParser.TryRead(record, ref offset, out UsnEntry entry));
        Assert.True(entry.IsAddition);
        Assert.False(entry.IsRemoval);
    }
}
