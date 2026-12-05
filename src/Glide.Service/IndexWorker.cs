using System.Diagnostics;
using Glide.Core.Index;
using Glide.Core.Index.Usn;
using Glide.Core.Snapshot;

namespace Glide.Service;

/// <summary>
/// Keeps one index file per fixed NTFS volume up to date.
///
/// The journal is read every second. A file or folder that is created,
/// deleted or renamed goes into the volume's delta file right away, which
/// searches lay over the index, so it shows up within about a second. The
/// index itself is rebuilt only when the delta cannot say what changed (a
/// folder renamed or deleted moves everything below it, or a parent that can
/// no longer be found) or when the delta has grown large; the rebuild folds
/// the delta in and deletes it.
/// </summary>
internal sealed class IndexWorker
{
    private static readonly TimeSpan PollInterval = TimeSpan.FromSeconds(1);
    private const int MaxDeltaEntries = 5000;
    private static readonly TimeSpan QuietPeriod = TimeSpan.FromSeconds(3);
    private static readonly TimeSpan MaxDelay = TimeSpan.FromSeconds(15);
    private static readonly TimeSpan RetryDelay = TimeSpan.FromSeconds(30);

    // Between rebuilds, counted from the end of the last one. A rebuild of a
    // system drive takes about ten seconds of CPU and reads the whole MFT
    // twice; the delta answers searches in the meantime. The gap is at least a
    // minute and at least six times as long as the last rebuild took, and
    // doubles, up to ten minutes, while one rebuild follows another as soon as
    // it is allowed: a disk that stays busy gets a rebuild less often.
    private static readonly TimeSpan MinRebuildInterval = TimeSpan.FromSeconds(60);
    private static readonly TimeSpan MaxRebuildInterval = TimeSpan.FromMinutes(10);
    private const int RebuildCostFactor = 6;

    // A rebuild that starts within this of being allowed counts as back to back.
    private static readonly TimeSpan BackToBackSlack = TimeSpan.FromSeconds(30);

    // The delta file is written at most this often; searches see changes that
    // much later, and a busy disk does not cost a file write every second.
    private static readonly TimeSpan SaveInterval = TimeSpan.FromSeconds(2);

    public static string IndexDirectory { get; } =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.CommonApplicationData), "Glide");

    public static string IndexPathFor(string letter) =>
        Path.Combine(IndexDirectory, $"index-{letter.ToLowerInvariant()}.gidx");

    public void Run(CancellationToken token)
    {
        Directory.CreateDirectory(IndexDirectory);

        // A clean stop always writes "stopped" last. Anything else means the
        // previous run was killed or crashed without a trace; say so, so the
        // gap in the log is not mistaken for a quiet day.
        string? previous = Log.LastLine();
        if (previous is not null && !previous.EndsWith(" stopped", StringComparison.Ordinal))
        {
            Log.Write($"the previous run ended without stopping cleanly; its last line was: {previous}");
        }

        Log.Write($"starting; index directory {IndexDirectory}");

        var volumes = new List<VolumeState>();

        foreach (string letter in FixedNtfsVolumes())
        {
            try
            {
                volumes.Add(new VolumeState(letter, UsnVolume.Open(letter)));
            }
            catch (Exception ex)
            {
                Log.Write($"volume {letter}: cannot read the USN journal: {ex.Message}");
            }
        }

        if (volumes.Count == 0)
        {
            Log.Write("no volume could be opened; the service has nothing to index");
            return;
        }

        try
        {
            foreach (VolumeState volume in volumes)
            {
                Rebuild(volume);
            }

            MemoryTrimmer.Trim();

            while (!token.IsCancellationRequested)
            {
                if (token.WaitHandle.WaitOne(PollInterval))
                {
                    break;
                }

                foreach (VolumeState volume in volumes)
                {
                    Poll(volume, token);
                }
            }
        }
        finally
        {
            foreach (VolumeState volume in volumes)
            {
                volume.Volume.Dispose();
            }

            Log.Write("stopped");
        }
    }

    private static void Poll(VolumeState volume, CancellationToken token)
    {
        if (token.IsCancellationRequested)
        {
            return;
        }

        if (Stopwatch.GetTimestamp() < volume.NextAttempt)
        {
            return;
        }

        if (volume.JournalBroken)
        {
            // The last read failed (journal recreated, or the position was
            // purged). Reading again from the same position fails the same way;
            // only a rebuild re-anchors the journal state.
            volume.JournalBroken = false;
            Rebuild(volume);
            return;
        }

        try
        {
            // Only creates, deletes and renames are requested, so data writes to
            // logs and databases never reach this process. The filter then drops
            // records from quiet folders, including this service's own index,
            // delta and log writes. What is left goes into the delta now.
            bool changed = false;
            bool relevant = false;
            ChangeFilter filter = volume.Changes;
            IndexDeltaRecorder recorder = volume.Recorder;
            volume.Journal = volume.Volume.ReadChanges(
                volume.Journal,
                UsnVolume.NameChangeReasons,
                volume.Buffer,
                entry =>
                {
                    if (filter.IsRelevant(entry))
                    {
                        relevant = true;
                        changed |= recorder.Apply(entry);
                    }
                });

            bool wasPending = recorder.NeedsRebuild;
            recorder.EndBatch();

            volume.DeltaDirty |= changed;
            if (volume.DeltaDirty && Stopwatch.GetElapsedTime(volume.LastSave) >= SaveInterval)
            {
                SaveDelta(volume);
            }

            // Only a poll that read something moves the quiet period along: a
            // rebuild that is merely pending must not keep it from ever ending.
            bool raised = recorder.NeedsRebuild && !wasPending;
            if ((relevant || raised) && (recorder.NeedsRebuild || recorder.Delta.Count > MaxDeltaEntries))
            {
                long now = Stopwatch.GetTimestamp();
                volume.FirstChange ??= now;
                volume.LastChange = now;
            }
        }
        catch (Exception ex)
        {
            Log.Write($"{volume.Letter}: reading the journal failed: {ex.Message}");
            volume.JournalBroken = true;
            volume.NextAttempt = Stopwatch.GetTimestamp() + ToTicks(RetryDelay);
            return;
        }

        if (volume.LastChange is not long lastChange || volume.FirstChange is not long firstChange)
        {
            return;
        }

        if (volume.LastRebuild > 0 && Stopwatch.GetElapsedTime(volume.LastRebuild) < volume.RebuildInterval)
        {
            return;
        }

        // Trigger if quiet period reached, OR if max delay elapsed (prevents starvation on busy drives)
        bool quietReached = Stopwatch.GetElapsedTime(lastChange) >= QuietPeriod;
        bool maxDelayReached = Stopwatch.GetElapsedTime(firstChange) >= MaxDelay;

        if (!quietReached && !maxDelayReached)
        {
            return;
        }

        bool backToBack = volume.LastRebuild > 0
            && Stopwatch.GetElapsedTime(volume.LastRebuild) < volume.RebuildInterval + BackToBackSlack;

        Rebuild(volume, backToBack);
    }

    private static void Rebuild(VolumeState volume, bool backToBack = false)
    {
        volume.FirstChange = null;
        volume.LastChange = null;

        string indexPath = IndexPathFor(volume.Letter);
        long start = Stopwatch.GetTimestamp();

        try
        {
            IndexBuildResult result = IndexBuilder.Build(volume.Volume, indexPath, quietIndexDirectory: IndexDirectory);
            volume.Journal = result.Journal;
            volume.Changes = result.Changes;

            // The new index holds everything up to the journal position the
            // build started from; changes after it are read again next poll.
            // A delta file a search holds open is deleted by the next save.
            volume.Recorder.Reset();
            volume.DeltaDirty = !IndexDelta.Delete(IndexDelta.PathFor(indexPath));

            if (result.IndexedEntries == 0)
            {
                Log.Write($"{volume.Letter}: USN journal returned 0 entries; falling back to full directory scan...");
                int scannedEntries = IndexWriter.Write(indexPath, DirectoryScanner.Enumerate(volume.Root, 200_000));
                Log.Write(
                    $"{volume.Letter}: indexed {scannedEntries} entries (full scan) " +
                    $"in {Stopwatch.GetElapsedTime(start).TotalMilliseconds:0} ms");
            }
            else
            {
                Log.Write(
                    $"{volume.Letter}: indexed {result.IndexedEntries} entries " +
                    $"({result.EnumeratedRecords} journal records, {result.ResolvedCandidates} directories, " +
                    $"{result.Changes.QuietCount} quiet) " +
                    $"in {Stopwatch.GetElapsedTime(start).TotalMilliseconds:0} ms");
            }
        }
        catch (Exception ex)
        {
            // Try again after the retry delay, whether or not more changes come.
            long now = Stopwatch.GetTimestamp();
            volume.NextAttempt = now + ToTicks(RetryDelay);
            volume.FirstChange = now;
            volume.LastChange = now;
            Log.Write($"{volume.Letter}: rebuild failed: {ex}");
        }
        finally
        {
            TimeSpan took = Stopwatch.GetElapsedTime(start);
            TimeSpan floor = Max(MinRebuildInterval, took * RebuildCostFactor);
            volume.RebuildInterval = backToBack
                ? Min(MaxRebuildInterval, Max(floor, volume.RebuildInterval * 2))
                : floor;

            volume.LastRebuild = Stopwatch.GetTimestamp();
            MemoryTrimmer.Trim();
        }
    }

    private static TimeSpan Max(TimeSpan a, TimeSpan b) => a > b ? a : b;

    private static TimeSpan Min(TimeSpan a, TimeSpan b) => a < b ? a : b;

    private static void SaveDelta(VolumeState volume)
    {
        volume.LastSave = Stopwatch.GetTimestamp();

        try
        {
            volume.Recorder.Delta.Save(IndexDelta.PathFor(IndexPathFor(volume.Letter)));
            volume.DeltaDirty = false;
            volume.SaveFailing = false;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            // A search holding the file open, most likely. Searches keep the
            // previous delta until a later poll writes it again.
            if (!volume.SaveFailing)
            {
                Log.Write($"{volume.Letter}: writing the delta failed, trying again shortly: {ex.Message}");
            }

            volume.SaveFailing = true;
        }
    }

    private static long ToTicks(TimeSpan span)
    {
        return (long)(span.TotalSeconds * Stopwatch.Frequency);
    }

    private static IEnumerable<string> FixedNtfsVolumes()
    {
        foreach (DriveInfo drive in DriveInfo.GetDrives())
        {
            if (drive.DriveType != DriveType.Fixed || !drive.IsReady)
            {
                continue;
            }

            if (!string.Equals(drive.DriveFormat, "NTFS", StringComparison.OrdinalIgnoreCase))
            {
                continue;
            }

            string? letter = drive.Name.TrimEnd(':', '\\');
            if (letter.Length == 1)
            {
                yield return letter;
            }
        }
    }

    private sealed class VolumeState
    {
        internal VolumeState(string letter, UsnVolume volume)
        {
            Letter = letter;
            Volume = volume;
            Root = volume.Root;
            Recorder = new IndexDeltaRecorder(id => volume.TryGetPathById(id, out string path) ? path : null);
        }

        internal IndexDeltaRecorder Recorder { get; }

        internal string Letter { get; }

        internal string Root { get; }

        internal UsnVolume Volume { get; }

        internal UsnJournalState Journal { get; set; }

        internal long? FirstChange { get; set; }

        internal long? LastChange { get; set; }

        internal long LastRebuild { get; set; }

        internal long NextAttempt { get; set; }

        internal bool JournalBroken { get; set; }

        /// <summary>The delta file is behind the delta; a poll writes it once <see cref="SaveInterval"/> has passed.</summary>
        internal bool DeltaDirty { get; set; }

        internal bool SaveFailing { get; set; }

        internal long LastSave { get; set; }

        internal TimeSpan RebuildInterval { get; set; } = MinRebuildInterval;

        internal ChangeFilter Changes { get; set; } = ChangeFilter.Empty;

        /// <summary>Reused by every poll so the loop allocates nothing per tick.</summary>
        internal byte[] Buffer { get; } = new byte[UsnVolume.ChangeBufferSize];
    }
}
