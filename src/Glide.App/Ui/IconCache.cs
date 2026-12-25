using System.Runtime.InteropServices;
using Glide.Core;

namespace Glide.App.Ui;

/// <summary>
/// Shell icons for the rows on screen: large ones in the launcher, small ones
/// in the bars. Most files share one icon per
/// extension, looked up from the extension alone without touching the disk;
/// only programs and shortcuts, whose icon lives inside the file, are read
/// from the file itself. The cache is emptied whenever it passes a few dozen
/// icons, so it never holds more than a screenful or two.
/// </summary>
internal sealed unsafe class IconCache : IDisposable
{
    private const int MaxIcons = 48;
    private const uint ShgfiIcon = 0x000000100;
    private const uint ShgfiLargeIcon = 0x000000000;
    private const uint ShgfiSmallIcon = 0x000000001;
    private const uint ShgfiUseFileAttributes = 0x000000010;
    private const uint FileAttributeNormal = 0x80;
    private const uint FileAttributeDirectory = 0x10;

    private static readonly HashSet<string> OwnIconExtensions = new(StringComparer.OrdinalIgnoreCase)
    {
        ".exe", ".lnk", ".ico", ".url", ".appref-ms", ".msc", ".cpl", ".scr",
    };

    /// <summary>Set unless a warm-up is still waiting for its first icon.</summary>
    private static readonly ManualResetEventSlim FirstIconDone = new(initialState: true);

    private readonly Dictionary<string, IntPtr> _icons = new(StringComparer.OrdinalIgnoreCase);
    private bool _waitedForWarmUp;

    /// <summary>Zero when the shell has no icon.</summary>
    public IntPtr Get(string path, bool isDirectory, bool isLarge)
    {
        (string key, string lookup, bool fromFile) = KeyFor(path, isDirectory);
        key = isLarge ? "<large>" + key : key;

        if (_icons.TryGetValue(key, out IntPtr cached))
        {
            return cached;
        }

        if (_icons.Count >= MaxIcons)
        {
            Clear();
        }

        // While the shell gets ready for one thread, it tells another that all
        // went well and hands it no icon. The limit is for a shell that hangs.
        if (!_waitedForWarmUp)
        {
            _waitedForWarmUp = true;
            _ = FirstIconDone.Wait(TimeSpan.FromSeconds(1));
        }

        var info = default(ShFileInfo);
        uint flags = ShgfiIcon | (isLarge ? ShgfiLargeIcon : ShgfiSmallIcon) | (fromFile ? 0 : ShgfiUseFileAttributes);
        uint attributes = isDirectory ? FileAttributeDirectory : FileAttributeNormal;

        IntPtr icon = SHGetFileInfoW(lookup, attributes, &info, (uint)sizeof(ShFileInfo), flags) != IntPtr.Zero
            ? info.Icon
            : IntPtr.Zero;

        _icons[key] = icon;
        return icon;
    }

    public void Clear()
    {
        foreach (IntPtr icon in _icons.Values)
        {
            if (icon != IntPtr.Zero)
            {
                UiNative.DestroyIcon(icon);
            }
        }

        _icons.Clear();
    }

    public void Dispose() => Clear();

    /// <summary>
    /// The shell's first icon lookup in a process loads its image lists and
    /// icon handlers, which took most of the first paint (65 ms of 76 ms with
    /// a warm disk, more after a cold boot) while the window already showed.
    /// Doing that once on a background thread at startup leaves only the
    /// per-icon cost for the first time the window opens. The icons made here
    /// are those of the launcher and are thrown away; the cache itself stays on
    /// the UI thread.
    /// </summary>
    public static void WarmUp(IReadOnlyList<string> paths)
    {
        // Only local fixed drives: an icon read from a file on a disconnected
        // share or a removed USB drive can wait for seconds.
        string[] sample = [.. paths.Where(HistoryStore.IsOnFixedDrive).Take(VisibleWarmUp)];

        FirstIconDone.Reset();

        var thread = new Thread(() =>
        {
            int initialized = CoInitializeEx(IntPtr.Zero, CoinitApartmentThreaded);

            try
            {
                var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

                // One extension lookup even with no history, so the image list is up.
                foreach (string path in sample.Prepend("file.txt"))
                {
                    (string key, string lookup, bool fromFile) = KeyFor(path, path.EndsWith('\\'));
                    if (!seen.Add(key))
                    {
                        continue;
                    }

                    var info = default(ShFileInfo);
                    uint flags = ShgfiIcon | ShgfiLargeIcon | (fromFile ? 0 : ShgfiUseFileAttributes);
                    uint attributes = path.EndsWith('\\') ? FileAttributeDirectory : FileAttributeNormal;

                    if (SHGetFileInfoW(lookup, attributes, &info, (uint)sizeof(ShFileInfo), flags) != IntPtr.Zero &&
                        info.Icon != IntPtr.Zero)
                    {
                        UiNative.DestroyIcon(info.Icon);
                    }

                    FirstIconDone.Set();
                }
            }
            catch (Exception ex)
            {
                // Only a head start: a failure here must not take the app down.
                AppLog.Write($"icon warm-up failed: {ex.Message}");
            }
            finally
            {
                FirstIconDone.Set();

                if (initialized >= 0)
                {
                    CoUninitialize();
                }
            }

            // What the lookups paged in goes back to the standby list; the
            // one-time setup they did stays done.
            _ = SetProcessWorkingSetSize(GetCurrentProcess(), -1, -1);
        })
        {
            IsBackground = true,
            Priority = ThreadPriority.BelowNormal,
            Name = "Icon warm-up",
        };

        if (OperatingSystem.IsWindows())
        {
            thread.SetApartmentState(ApartmentState.STA);
        }

        thread.Start();
    }

    /// <summary>About one screen of rows: what the first open paints.</summary>
    private const int VisibleWarmUp = 10;

    private const uint CoinitApartmentThreaded = 0x2;

    [DllImport("ole32.dll")]
    private static extern int CoInitializeEx(IntPtr reserved, uint flags);

    [DllImport("ole32.dll")]
    private static extern void CoUninitialize();

    [DllImport("kernel32.dll")]
    private static extern IntPtr GetCurrentProcess();

    [DllImport("kernel32.dll")]
    private static extern bool SetProcessWorkingSetSize(IntPtr process, nint minimum, nint maximum);

    private static (string Key, string Lookup, bool FromFile) KeyFor(string path, bool isDirectory)
    {
        bool network = path.StartsWith(@"\\", StringComparison.Ordinal);

        // Drive roots show the drive's own icon.
        if (path.Length <= 3 && path.Length >= 2 && path[1] == ':')
        {
            return (path, path.Length == 2 ? path + "\\" : path, true);
        }

        if (isDirectory)
        {
            return ("<folder>", "folder", false);
        }

        string extension = Path.GetExtension(path);

        if (!network && OwnIconExtensions.Contains(extension))
        {
            return (path, path, true);
        }

        string key = extension.Length == 0 ? "<file>" : extension;
        return (key, "file" + extension, false);
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct ShFileInfo
    {
        public IntPtr Icon;
        public int IconIndex;
        public uint Attributes;
        public fixed char DisplayName[260];
        public fixed char TypeName[80];
    }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr SHGetFileInfoW(string path, uint attributes, ShFileInfo* info, uint size, uint flags);
}
