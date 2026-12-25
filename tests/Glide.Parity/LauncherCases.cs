using System.Globalization;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using Glide.Core;
using Glide.Core.Search;
using Glide.Core.Settings;
using Glide.Core.Snapshot;
using Glide.Core.Text;
using Glide.Core.Ui;

namespace Glide.Parity;

/// <summary>
/// What the launcher works out without a window: C#'s answers over invented
/// input, for the Rust tests to replay.
/// </summary>
internal static class LauncherCases
{
    private static readonly JsonSerializerOptions Readable = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    private static readonly string[] Expressions =
    [
        "2+3", "2+3*4", "(2+3)*4", "10/4", "-3+1", "-(2+3)", "1.5*2", "= 7  -  2 ", "=abc", "=", "", "report", "2 3", "1..2", "(1+2", "2+", "5.", "=.5", "=.",
        "1/0", "1/0 nonsense", "(1/(2-2))", "-1/3", "1/3", "2/3*3", "0.1+0.2", "1/7000", "1/70000", "123456789012*10", "999999999999", "999999999999.5", "1000000000000",
        "123456789*123456789", "-0", "--5", "-(-(2))", "1e5", "12,5", "3\t*\t4", "3\u00a0+ 1", "٣+1", "(((((1)))))", "100000000*100000000*100000000", "1/3000000000000", "8-", "=(", "=2+2=4",
        "99999999999999999999", "0.000012345678901234567", "1234567.891", "5e", "(2)(3)", "=-", "7 / 2 / 2", "7 - 2 - 2", "2*-3",
    ];

    private static readonly string[] CommandQueries =
        ["set", "SETTINGS", "glide", "exit", "quit", "win set", "set win", "recycle bin", "trash", "pc", "this", "ecycle", "s", "", "  ", "set zz", "config", "drives computer", "área", "ÁREA note", "notes"];

    private static readonly string[] Specs =
    [
        "Ctrl+Shift+Alt+/", "ctrl+g", "CONTROL+ALT+Space", "Win+F12", "windows + z", "Ctrl+", "Ctrl", "", "+", "Ctrl++", "Shift+a", "Hyper+a", "Ctrl+é", "Ctrl+?", "Ctrl+~", "Alt+OEM_5",
        "Ctrl+\\", "Ctrl+'", "Ctrl+[", "Ctrl+]", "Ctrl+;", "Ctrl+=", "Ctrl+,", "Ctrl+-", "Ctrl+.", "Ctrl+`", "Ctrl+Del", "Ctrl+Insert", "Ctrl+Home", "Ctrl+End", "Ctrl+PgUp", "Ctrl+PageDown",
        "Ctrl+Up", "Ctrl+down", "Ctrl+Left", "Ctrl+Right", "Ctrl+Esc", "Ctrl+Tab", "Ctrl+Back", "Ctrl+Return", "Ctrl+0", "Ctrl+9", "Ctrl+F1", "Ctrl+F13", "Ctrl+10", "Shift+Ctrl+Win+Alt+Q", "Ctrl+Ctrl+Q",
    ];

    private static readonly string[] SettingsFiles =
    [
        "{}",
        "null",
        """{ "theme": "dark", "accent": "ROSE", "maxResults": 5, "showTrayIcon": false, "hideWhenLosingFocus": false }""",
        """{ "theme": "Dark", "accent": "pink", "maxResults": 0, "unknown": { "a": [1] } }""",
        """{ "theme": null, "accent": null, "hotkey": null, "fileSearch": null, "integration": null, "searchFilters": null, "webSearches": null, "customCommands": null, "openFolderWith": null, "layout": null, "maxResults": 40 }""",
        """{ "hotkey": { "modifiers": ["Ctrl", "Alt"], "key": "+", "pressAgainHides": false, "disableInFullScreen": false }, "maxResults": -3 }""",
        """{ "hotkey": { "modifiers": null, "key": null }, "integration": { "quickSwitchHotkey": null, "enableQuickSwitch": false, "dialogSearchBar": false } }""",
        """{ "fileSearch": { "hideSystemAndHidden": false, "highPriorityPaths": ["D:\\Área <1> & 'b'", "C:\\写真\\😀"], "normalPriorityPaths": ["%userprofile%\\AppData\\Roaming\\Microsoft\\Windows", "x"], "rarelyUsedPaths": [], "rarelyUsedPatterns": ["^a+$"], "doNotIndexPaths": null } }""",
        """{ "searchFilters": [null, { "keyword": " " }, { "keyword": " log: ", "name": "Logs", "extensions": ["log"], "filesOnly": true }, { "keyword": "x::", "name": null, "extensions": null }], "webSearches": [] }""",
        """{ "webSearches": [null, { "keyword": "x", "name": "X", "url": "https://no-placeholder" }, { "keyword": " so ", "name": " ", "url": "https://so/{query}?a=1&b=\"2\"" }], "searchFilters": [] }""",
        """{ "customCommands": [null, { "title": "", "target": "a" }, { "title": "Notes", "target": "C:\\Notes\\a.txt", "arguments": null }, { "title": "Tab\there", "target": "`x`\u007f\u0001\u001f\r\n", "arguments": "--a \"b\"" }] }""",
        """{ "openFolderWith": { "path": "C:\\Tools\\fm.exe", "arguments": " " }, "layout": { "launcher": { "custom": true, "x": 1.5, "y": -2, "width": 100, "rows": 50 }, "explorerBar": { "x": 0.25, "y": 1, "width": 9000, "rows": 1 }, "dialogBar": null } }""",
        """{ "layout": { "dialogBar": { "custom": true, "x": 0.3333333333333333, "y": 0.1, "width": 640, "rows": 4, "inside": true } }, "openFolderWith": { "path": null, "arguments": "/x \"%1\"" } }""",
        """{ "theme": "light", "theme": "dark" }""",
        "\ufeff{ \"theme\": \"light\" }",
        """{ "theme": """,
        """{ "theme": "dark", }""",
        """{ "maxResults": "5" }""",
        """[1, 2]""",
    ];

    /// <summary>"+" adds a path and "-" removes one.</summary>
    private static readonly string[][] ListSteps =
    [
        [],
        [@"+C:\a.txt", @"+D:\Área\b & c.txt", @"+c:\A.TXT", @"+D:\写真 😀\'d'+e.txt"],
        [@"+C:\a", @"+C:\b", @"-c:\A", @"-C:\missing"],
        [@"+D:\RELATÓRIO", @"+D:\relatório", @"+D:\x", @"-d:\X", @"-D:\Relatório"],
        [.. Enumerable.Range(0, 55).Select(i => $@"+C:\many\{i}"), @"+C:\MANY\30"],
    ];

    private static readonly string[] FolderNames =
    [
        "Reports\\", "reports old\\", "Área\\", "área nova\\", "写真\\", "a\\", "B\\", "c d\\", "report.txt", "Report final.pdf", "annual report.txt", "r-e-p.txt", "zeta.md", "Zeta 2.md", "ZETA.txt",
        "straße.txt", "STRASSE.doc", "Résumé.pdf", "😀 party.txt", "！party.txt", ".hidden-by-name", "no extension", "report", "x.report", "отчёт.docx", "ОТЧЁТ 2.docx",
        "éa.txt", "Ïa.txt", "_x.txt", "𐐨b.txt", "𐐀a.txt", "z_.txt", "zA.txt", "zé.txt", "zÏ.txt", "z𐐨.txt", "z😀.txt", "z！.txt",
    ];

    private static readonly (string Filter, int Limit)[] FolderQueries =
        [("", 100), ("", 5), ("", 0), ("rep", 100), ("REP", 3), ("report", 100), ("report f", 100), (" zeta ", 100), ("área", 100), ("ÁR", 100), ("party", 100), ("отч", 100), ("写", 100), ("zz", 100), ("a", 4)];

    public static void Write(string path)
    {
        string scratch = Path.Combine(Path.GetTempPath(), "glide-parity-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(scratch);

        try
        {
            var random = new Random(20261223);
            using var text = new StreamWriter(path, append: false, new UTF8Encoding(false)) { NewLine = "\n" };

            text.WriteLine("{");
            Section(text, "calculator", Expressions, query => new { query, answer = Answer(query) });
            Section(text, "commands", CommandQueries, query => new { query, titles = CommandCatalog.Match(query, Commands()).Select(command => command.Title) });
            Section(text, "shortcuts", Specs, Shortcut);
            Section(text, "palettes", new[] { false, true }, dark => new { dark, colors = Palette.Of(dark).All, touched = Palette.Of(dark).All.Select(color => new[] { Palette.Of(dark).Shaded(color, Touch.Hovered), Palette.Of(dark).Shaded(color, Touch.Pressed) }) });
            Section(text, "mixes", Enumerable.Range(0, 60), _ => Mix(random));
            Section(text, "placements", Enumerable.Range(0, 150), i => Placement(random, i));
            Section(text, "editor", Enumerable.Range(0, 60), _ => Edits(random));
            Section(text, "settings", SettingsFiles, file => new { file, saved = Resave(scratch, file) });
            Section(text, "lists", ListSteps, steps => new { steps, saved = Replay(scratch, steps) });
            text.WriteLine($"\"names\": {Json(FolderNames)},");
            Section(text, "folder", Listings(scratch), listing => listing);
            string[] lines = Lines(random);
            text.WriteLine($"\"lines\": {Json(lines)},");
            Section(text, "slides", Enumerable.Range(0, 27), i => Slide(i * 10));
            var covers = new Random(20261224);
            Section(text, "covers", Enumerable.Range(0, 40), _ => Cover(covers));
            Section(text, "flashes", Enumerable.Range(0, 95), i => Flash(i * 20));
            Section(text, "refusals", Enumerable.Range(0, 60), i => Refuse(i < 30 ? i * 10 : 2850 + ((i - 30) * 15)));
            var other = new Random(20261224);
            Section(text, "scrolls", Enumerable.Range(0, 120), _ => Scroll(other));
            Section(text, "scalings", Enumerable.Range(0, 60), _ => Scaling(other));
            var readings = new Random(20261225);
            Section(text, "readings", Enumerable.Range(0, 300), _ => Read(readings));
            Section(text, "follows", Enumerable.Range(0, 18), i => Follow(i * 10));
            Section(text, "checks", Enumerable.Range(0, 38), i => Check(i * 10));
            Section(text, "store", StoreQueries, query => Found(lines, query.Query, query.Limit), last: true);
            text.WriteLine("}");
        }
        finally
        {
            Directory.Delete(scratch, recursive: true);
        }
    }

    /// <summary>What the window shows for a query, worked out as SearchWindow does.</summary>
    private static string? Answer(string query)
    {
        if (query.Length == 0 || !(query[0] is '=' or '-' or '(' || char.IsDigit(query[0])))
        {
            return null;
        }

        ReadOnlySpan<char> expression = query[0] == '=' ? query.AsSpan(1).Trim() : query.AsSpan().Trim();
        if (!Calculator.TryEvaluate(expression, out double value))
        {
            return null;
        }

        return double.IsNaN(value) ? "Cannot divide by zero"
            : value == Math.Floor(value) && Math.Abs(value) < 1e12 ? ((long)value).ToString(CultureInfo.InvariantCulture)
            : value.ToString("G15", CultureInfo.InvariantCulture);
    }

    private static List<LauncherCommand> Commands() =>
        [.. CommandCatalog.BuiltIn, new LauncherCommand("Área Notes", @"C:\Notes", [], "")];

    private static object Shortcut(string spec)
    {
        bool isSpec = HotkeyParser.TryParseSpec(spec, out HotkeySettings settings);
        bool isShortcut = HotkeyParser.TryParse(settings, out uint modifiers, out uint key) && isSpec;
        return new { spec, modifiers = isShortcut ? modifiers : 0, key = isShortcut ? key : 0, name = isShortcut ? HotkeyParser.ToSpec(modifiers, key) : null };
    }

    private static object Mix(Random random)
    {
        int over = random.Next(0x1000000);
        int under = random.Next(0x1000000);
        double amount = random.Next(0, 21) / 20.0;
        return new { over, under, amount, mixed = Palette.Mix(over, under, amount) };
    }

    private static object Placement(Random random, int i)
    {
        Box room = Box.At(random.Next(-2000, 2000), random.Next(-500, 500), random.Next(300, 3000), random.Next(200, 2000));
        int width = i % 10 == 0 ? room.Width : random.Next(200, 1600);
        int height = i % 15 == 0 ? room.Height : random.Next(50, 900);
        var spot = new WindowPlacement { Custom = random.Next(3) > 0, X = random.Next(0, 9) / 8.0, Y = random.Next(0, 9) / 8.0 };
        int gap = random.Next(0, 20);
        int at = random.Next(-3000, 4000);
        Box launcher = WindowGeometry.Launcher(room, spot, width, height);
        (double x, double y) = WindowGeometry.Capture(room, launcher);

        return new
        {
            room = Sides(room),
            width,
            height,
            custom = spot.Custom,
            spot = new[] { spot.X, spot.Y },
            gap,
            at,
            launcher = Sides(launcher),
            inside = Sides(WindowGeometry.Inside(room, spot, width, height)),
            below = Sides(WindowGeometry.Below(room, spot, width, height, gap)),
            captured = new[] { x, y },
            inputAtBottom = WindowGeometry.InputAtBottom(spot),
            rows = WindowGeometry.FitRows(room.Height, height, gap, 3, 9),
            clamped = new[] { WindowGeometry.ClampX(room, at, width), WindowGeometry.ClampTop(room, at, height), WindowGeometry.ClampBottom(room, at, height) },
        };
    }

    private static object Slide(int elapsed) =>
        new { elapsed, right = Motion.Slide(-20, 1980, elapsed), up = Motion.Slide(342, 38, elapsed) };

    private static object Follow(int elapsed) =>
        new { elapsed, right = Motion.Follow(-20, 1980, elapsed), up = Motion.Follow(342, 38, elapsed) };

    /// <summary>In thousandths: from rest, and from somewhere on the way.</summary>
    private static object Check(int elapsed)
    {
        int[] Show(Tick from, bool isOn)
        {
            Tick tick = Motion.Check(from, isOn, elapsed);
            return [Thousandths(tick.Fill), Thousandths(tick.Mark)];
        }

        var between = new Tick(0.7, 0.3);
        return new
        {
            elapsed,
            on = Show(Tick.AtRest(false), true),
            off = Show(Tick.AtRest(true), false),
            onAgain = Show(between, true),
            offAgain = Show(between, false),
            times = new[] { Motion.CheckMs(true), Motion.CheckMs(false) },
        };
    }

    private static object Cover(Random random)
    {
        int size = random.Next(20, 200);
        int place = random.Next(-50, 500);
        int marker = place + random.Next(-size * 5 / 4, size * 5 / 4);
        return new { marker, place, size, share = Thousandths(Motion.Cover(marker, place, size)) };
    }

    /// <summary>In thousandths, with movement and without.</summary>
    private static object Flash(int elapsed)
    {
        object? Show(bool isMoving) => Motion.Flash(elapsed, isMoving) is Swap swap
            ? new object[] { swap.IsNew, Thousandths(swap.Shift), Thousandths(swap.Strength), Motion.FlashWait(elapsed, isMoving), Motion.FlashAgain(elapsed, isMoving) }
            : null;
        return new { elapsed, moving = Show(true), still = Show(false) };
    }

    private static object Refuse(int elapsed)
    {
        int[]? Show(bool isMoving) => Motion.Refuse(elapsed, isMoving) is Refusal refusal
            ? [Thousandths(refusal.Shift), Thousandths(refusal.Color), Motion.RefusalWait(elapsed, isMoving)]
            : null;
        return new { elapsed, moving = Show(true), still = Show(false) };
    }

    private static int Thousandths(double value) => (int)Math.Round(value * 1000);

    /// <summary>A step through a line of text, as a screen reader asks for it.</summary>
    private static object Read(Random random)
    {
        string[] pieces = ["a", "b", "7", "_", " ", " ", "-", ".", "é", "😀", "写"];
        string text = string.Concat(Enumerable.Range(0, random.Next(0, 12)).Select(_ => pieces[random.Next(pieces.Length)]));
        int[] places = [.. Enumerable.Range(0, text.Length + 1).Where(at => at == 0 || at == text.Length || !char.IsLowSurrogate(text[at]))];
        int one = places[random.Next(places.Length)];
        int two = random.Next(3) == 0 ? one : places[random.Next(places.Length)];
        (int start, int end) = (Math.Min(one, two), Math.Max(one, two));
        var unit = (TextUnit)random.Next(3);
        int count = random.Next(-4, 5);
        (int Start, int End) around = Reading.Around(text, start, unit);
        (int At, int Made) step = Reading.Step(text, start, unit, count);
        (int Start, int End, int Made) moved = Reading.Move(text, start, end, unit, count);

        return new
        {
            text,
            start,
            end,
            unit = (int)unit,
            count,
            around = new[] { around.Start, around.End },
            step = new[] { step.At, step.Made },
            moved = new[] { moved.Start, moved.End, moved.Made },
        };
    }

    private static object Scroll(Random random)
    {
        int visible = random.Next(1, 10);
        int count = random.Next(0, 40);
        int first = random.Next(0, 45);
        int at = random.Next(0, 45);
        int by = random.Next(-12, 13);
        int track = random.Next(20, 500);
        (int Offset, int Height)? thumb = ListScroll.Thumb(track, 24, first, visible, count);

        return new
        {
            visible,
            count,
            first,
            at,
            by,
            track,
            revealed = ListScroll.Reveal(first, at, visible),
            scrolled = ListScroll.Scroll(first, by, visible, count),
            thumb = thumb is null ? null : new[] { thumb.Value.Offset, thumb.Value.Height },
        };
    }

    private static object Scaling(Random random)
    {
        Box work = Box.At(random.Next(-2000, 2000), random.Next(-500, 500), random.Next(600, 4000), random.Next(400, 2400));
        int dpi = 96 + (random.Next(0, 9) * 24);
        return new { work = Sides(work), dpi, fitted = WindowGeometry.FitDpi(work, 800, 580, dpi) };
    }

    private static int[] Sides(Box box) => [box.Left, box.Top, box.Right, box.Bottom];

    /// <summary>Random keys pressed in a text box of 24 units, with its state after each.</summary>
    private static object Edits(Random random)
    {
        string[] pieces = ["a", "B7", " ", "  ", "_x", "...", "é", "写真", "😀", "😀😀", "foo bar", "C:\\a b\\", "\u00a0", "½", "a longer piece of text than fits"];
        var editor = new LineEditor(24);
        var steps = new List<object>();

        for (int i = 0; i < 40; i++)
        {
            string key = random.Next(12) switch
            {
                0 or 1 or 2 or 3 => "insert",
                4 => "back",
                5 => "delete",
                6 => "move",
                7 => "to",
                8 => "home",
                9 => "end",
                10 => "word",
                _ => random.Next(4) == 0 ? "set" : "all",
            };
            string piece = key is "insert" or "set" ? pieces[random.Next(pieces.Length)] : "";
            int number = key switch { "move" => random.Next(2) == 0 ? -1 : 1, "to" or "word" => random.Next(-2, 28), _ => 0 };
            bool byWord = random.Next(2) == 0;
            bool extend = random.Next(2) == 0;
            bool changed = false;

            switch (key)
            {
                case "insert": changed = editor.Insert(piece); break;
                case "back": changed = editor.DeleteBackward(byWord); break;
                case "delete": changed = editor.DeleteForward(byWord); break;
                case "move": editor.Move(number, byWord, extend); break;
                case "to": editor.MoveTo(number, extend); break;
                case "home": editor.Home(extend); break;
                case "end": editor.End(extend); break;
                case "word": editor.SelectWordAt(number); break;
                case "set": editor.SetText(piece); break;
                default: editor.SelectAll(); break;
            }

            steps.Add(new object[] { key, piece, number, byWord, extend, changed, editor.Text, editor.Caret, editor.Anchor, editor.SelectedText });
        }

        return steps;
    }

    /// <summary>The file after loading and saving it, and whether a copy of a broken one was kept.</summary>
    private static object Resave(string scratch, string content)
    {
        string file = Path.Combine(scratch, "settings.json");
        File.WriteAllText(file, content, new UTF8Encoding(false));
        TextWriter errors = Console.Error;
        Console.SetError(TextWriter.Null);
        AppSettings settings = SettingsManager.Load(file);
        Console.SetError(errors);

        bool broken = File.Exists(file + ".bad");
        File.Delete(file + ".bad");
        SettingsManager.Save(settings, file);
        return new { broken, file = File.ReadAllText(file) };
    }

    private static string? Replay(string scratch, string[] steps)
    {
        string bookmarks = Path.Combine(scratch, "bookmarks.json");
        string history = Path.Combine(scratch, "history.json");
        File.Delete(bookmarks);
        File.Delete(history);
        var a = new BookmarkStore(bookmarks);
        var b = new HistoryStore(history);

        foreach (string step in steps)
        {
            if (step[0] == '+')
            {
                a.Add(step[1..]);
                b.Add(step[1..]);
            }
            else
            {
                a.Remove(step[1..]);
                b.Remove(step[1..]);
            }
        }

        string? saved = File.Exists(history) ? File.ReadAllText(history) : null;
        return saved == (File.Exists(bookmarks) ? File.ReadAllText(bookmarks) : null)
            ? saved
            : throw new InvalidOperationException("Bookmarks and history keep their lists differently.");
    }

    private static IEnumerable<object> Listings(string scratch)
    {
        string folder = Path.Combine(scratch, "folder");
        Directory.CreateDirectory(folder);

        foreach (string name in FolderNames)
        {
            if (name.EndsWith('\\'))
            {
                Directory.CreateDirectory(Path.Combine(folder, name));
            }
            else
            {
                File.WriteAllText(Path.Combine(folder, name), "");
            }
        }

        return FolderQueries.Select(query => new
        {
            filter = query.Filter,
            limit = query.Limit,
            rows = FolderBrowser.List(folder, query.Filter, query.Limit)
                .Select(row => new object[] { Path.GetRelativePath(folder, row.Entry.Path), row.Score, row.Entry.IsDirectory, row.NamePositions }),
        });
    }

    private static readonly (string Query, int Limit)[] StoreQueries =
        [("", 6), ("report", 12), ("REPORT 2", 100), ("rep área", 20), ("área", 20), ("photos img", 20), ("d budget", 5), ("写", 20), ("zzz", 20), ("report", 0), ("c:", 4)];

    /// <summary>A list of paths as a snapshot file holds it, with the lines a reader has to skip.</summary>
    private static string[] Lines(Random random)
    {
        string[] folders = [@"C:\Projects\Report 2025", @"D:\Photos\Área", @"D:\Work\budget", @"C:\写真", "E:/mixed/slashes"];
        string[] names = ["report", "Report final", "IMG_0412", "budget 2", "Área notes", "readme", "写真 1", "r e p o r t"];
        string[] ends = [".txt", ".pdf", ".jpg", "", @"\", "/"];
        IEnumerable<string> paths = Enumerable.Range(0, 200).Select(i =>
            $@"{folders[random.Next(folders.Length)]}\{names[random.Next(names.Length)]}{(random.Next(3) == 0 ? "" : $" {i}")}{ends[random.Next(ends.Length)]}");
        return ["# a comment", "", "   ", @"C:\", "D:/", @"  C:\spaced out\report.txt  ", @"C:\Users\\", .. paths];
    }

    private static object Found(string[] lines, string query, int limit)
    {
        PriorityEvaluator.Initialize(new FileSearchPriorities());
        return new
        {
            query,
            limit,
            rows = EntryStore.FromLines(lines).Search(query, limit)
                .Select(row => new object[] { row.Entry.Path, row.Score, row.Entry.IsDirectory, row.NamePositions }),
        };
    }

    private static void Section<T>(TextWriter text, string name, IEnumerable<T> inputs, Func<T, object> describe, bool last = false)
    {
        text.WriteLine($"\"{name}\": [");
        text.WriteLine(string.Join(",\n", inputs.Select(input => Json(describe(input)))));
        text.WriteLine(last ? "]" : "],");
    }

    private static string Json(object value) => JsonSerializer.Serialize(value, Readable);
}
