using System.Diagnostics;
using System.Diagnostics.CodeAnalysis;
using System.Runtime.InteropServices;
using Glide.App.Automation;
using Glide.App.Win32;
using Glide.Core.Search;
using Glide.Core.Settings;
using Glide.Core.Ui;

namespace Glide.App.Ui;

/// <summary>
/// The Options window, laid out after Listary's: a page list on the left
/// (General, Appearance, Hotkey, File Search, Priorities, Web Search,
/// Commands, Integration, About) and OK / Cancel / Apply at the bottom.
///
/// It edits a copy of the settings. Apply saves the copy, writes the startup
/// entry and hands it to the launcher, which re-registers the shortcut,
/// re-themes, and turns hooks and the tray icon on or off without a restart.
///
/// Drawn with GDI under a custom title bar. Text boxes are native EDIT
/// controls colored for the theme, because typing, selection and IME are
/// not worth reimplementing. The window exists only while it is open.
/// </summary>
internal sealed unsafe partial class SettingsWindow : IDescribed
{
    private const string ClassName = "Glide.Options";
    private const int WindowWidth = 800;
    private const int WindowHeight = 580;
    private const int TitleHeight = 40;
    private const int SidebarWidth = 196;
    private const int FooterHeight = 60;
    private const int ContentPad = 28;

    private const uint WmNcCalcSize = 0x0083;
    private const uint WmNcHitTest = 0x0084;
    private const uint WmCtlColorEdit = 0x0133;
    private const uint WmSetFont = 0x0030;
    private const uint WmClose = 0x0010;
    private const uint EnChange = 0x0300;
    private const int HtClient = 1;
    private const int HtCaption = 2;
    private const int SizeMinimized = 1;
    private const int SpiSetWorkArea = 0x002F;

    private static SettingsWindow? s_instance;
    private static readonly NativeMethods.WndProc WindowProcDelegate = WindowProc;
    private static bool s_classRegistered;

    private readonly SearchWindow _owner;
    private readonly AppSettings _draft;
    private bool _autoStart;
    private Palette _palette;

    private IntPtr _hwnd;

    // The scaling of its screen, or the largest at which all of it fits there.
    private int _dpi = 96;
    private int _screenDpi = 96;
    private bool _isDragged;
    private bool _isMinimized;
    private Page _page = Page.General;
    private readonly List<Control> _controls = [];
    private readonly Dictionary<IntPtr, Action<string>> _edits = [];
    private Target? _hover;

    // Where the button of the mouse went down. It counts as a click when it
    // comes up there too.
    private Target? _pressed;
    private HotkeyField? _recording;
    private string? _status;
    private bool _statusIsError;
    private bool _trackingMouse;

    // What the wheel turned that is not a whole row yet.
    private int _wheel;

    private readonly Place _filterPlace = new();
    private readonly Place _sitePlace = new();
    private readonly Place _commandPlace = new();

    private IntPtr _fontTitle;
    private IntPtr _fontSection;
    private IntPtr _fontBody;
    private IntPtr _fontSmall;
    private IntPtr _fontGlyph;
    private IntPtr _fontGlyphSmall;
    private IntPtr _brushBackground;
    private IntPtr _brushSurface;
    private IntPtr _brushDim;
    private IntPtr _brushRaised;
    private IntPtr _brushBorder;
    private IntPtr _brushAccent;
    private IntPtr _logo;

    private IntPtr _backDc;
    private IntPtr _backBitmap;
    private IntPtr _previousBitmap;
    private int _backWidth;
    private int _backHeight;

    private enum Page
    {
        General,
        Appearance,
        Window,
        Hotkey,
        FileSearch,
        Priorities,
        WebSearch,
        Commands,
        Integration,
        About,
    }

    private enum TitleButton
    {
        None,
        Minimize,
        Close,
    }

    /// <summary>
    /// What is under the pointer: a button of the title bar, a page, a control,
    /// or a part of one that has several places to click.
    /// </summary>
    private readonly record struct Target(TitleButton Button, int Page, Control? Control, int Part)
    {
        public static Target Of(TitleButton button) => new(button, -1, null, -1);

        public static Target Of(int page) => new(TitleButton.None, page, null, -1);

        public static Target Of(Control control, int part) => new(TitleButton.None, -1, control, part);
    }

    /// <summary>Where a list is: the row that is chosen, -1 without any, and the first one in view.</summary>
    private sealed class Place
    {
        public int Chosen { get; set; }

        public int First { get; set; }

        /// <summary>Brings the chosen row into view, with no empty rows below the last one.</summary>
        public void Reveal(int visible, int count)
        {
            Chosen = Math.Clamp(Chosen, count == 0 ? -1 : 0, count - 1);
            First = ListScroll.Scroll(ListScroll.Reveal(First, Chosen, visible), 0, visible, count);
        }
    }

    private static readonly (Page Page, string Glyph, string Label)[] Pages =
    [
        (Page.General, "", "General"),
        (Page.Appearance, "", "Appearance"),
        (Page.Window, "", "Window"),
        (Page.Hotkey, "", "Hotkey"),
        (Page.FileSearch, "", "File Search"),
        (Page.Priorities, "", "Priorities"),
        (Page.WebSearch, "", "Web Search"),
        (Page.Commands, "", "Commands"),
        (Page.Integration, "", "Integration"),
        (Page.About, "", "About"),
    ];

    private SettingsWindow(SearchWindow owner)
    {
        _owner = owner;
        _draft = SettingsManager.Clone(owner.CurrentSettings);
        _autoStart = AutoStart.IsEnabled();
        _palette = Palette.For(IsDark(_draft.Theme), _draft.Accent);
        _automation = new AutomationHost(this);
    }

    public static void Show(SearchWindow owner)
    {
        if (s_instance is not null && s_instance._hwnd != IntPtr.Zero)
        {
            NativeMethods.ShowWindow(s_instance._hwnd, SwRestore);
            NativeMethods.SetForegroundWindow(s_instance._hwnd);
            return;
        }

        var window = new SettingsWindow(owner);
        s_instance = window;
        window.Create();
        window.BuildPage();
        NativeMethods.ShowWindow(window._hwnd, NativeMethods.SwShow);
        NativeMethods.SetForegroundWindow(window._hwnd);
    }

    // ------------------------------------------------------------------
    // Window

    private void Create()
    {
        IntPtr instance = NativeMethods.GetModuleHandleW(null);

        if (!s_classRegistered)
        {
            var windowClass = new NativeMethods.WndClassEx
            {
                Size = (uint)Marshal.SizeOf<NativeMethods.WndClassEx>(),
                WndProc = Marshal.GetFunctionPointerForDelegate(WindowProcDelegate),
                Instance = instance,
                Cursor = NativeMethods.LoadCursorW(IntPtr.Zero, (IntPtr)NativeMethods.IdcArrow),
                Icon = UiNative.LoadAppIcon(32),
                IconSmall = UiNative.LoadAppIcon(16),
                ClassName = ClassName,
            };

            NativeMethods.RegisterClassExW(ref windowClass);
            s_classRegistered = true;
        }

        // A captioned window keeps the DWM shadow, snap and taskbar button;
        // WM_NCCALCSIZE then gives the whole window to the client area, where
        // the title bar is drawn.
        const int Style = WsCaption | WsSysMenu | WsMinimizeBox | WsClipChildren;
        _hwnd = NativeMethods.CreateWindowExW(WsExAppWindow, ClassName, "Glide Options", Style, 0, 0, 100, 100, IntPtr.Zero, IntPtr.Zero, instance, IntPtr.Zero);

        Box screen = SearchWindow.ToBox(SearchWindow.WorkAreaOf(IntPtr.Zero));
        _screenDpi = SearchWindow.DpiOf(IntPtr.Zero);
        _dpi = WindowGeometry.FitDpi(screen, WindowWidth, WindowHeight, _screenDpi);

        CreateResources();
        UiNative.StyleWindow(_hwnd, _palette);
        MoveTo(
            screen.Left + ((screen.Width - Scale(WindowWidth)) / 2),
            screen.Top + ((screen.Height - Scale(WindowHeight)) / 2));
    }

    private void MoveTo(int left, int top) => NativeMethods.SetWindowPos(
        _hwnd,
        IntPtr.Zero,
        left,
        top,
        Scale(WindowWidth),
        Scale(WindowHeight),
        NativeMethods.SwpNoZOrder | NativeMethods.SwpNoActivate | SwpFrameChanged);

    /// <summary>
    /// Takes over the scaling of its screen, as far as all of it still fits
    /// there. <paramref name="near"/> is where Windows would have it, and
    /// nothing if that is where it is. Returns whether anything changed.
    /// </summary>
    private bool SetDpi(int screenDpi, NativeMethods.Rect? near)
    {
        Box screen = SearchWindow.ToBox(SearchWindow.WorkAreaOf(_hwnd));
        int dpi = WindowGeometry.FitDpi(screen, WindowWidth, WindowHeight, screenDpi);

        if ((_screenDpi, _dpi) == (screenDpi, dpi))
        {
            return false;
        }

        // Everything that moves has another place now.
        StopMoving();

        // The text boxes have the old fonts until they are made anew.
        IntPtr[] oldFonts = Fonts;
        (_screenDpi, _dpi) = (screenDpi, dpi);
        CreateFonts();

        if (near is not NativeMethods.Rect area)
        {
            UiNative.GetWindowRect(_hwnd, out area);
        }

        int left = area.Left + ((area.Width - Scale(WindowWidth)) / 2);
        int top = area.Top;

        if (!_isDragged)
        {
            left = WindowGeometry.ClampX(screen, left, Scale(WindowWidth));
            top = WindowGeometry.ClampTop(screen, top, Scale(WindowHeight));
        }

        MoveTo(left, top);
        BuildAgain();
        DeleteAll(oldFonts);
        return true;
    }

    /// <summary>It may be on another screen now, or have more or less room on this one.</summary>
    private void LookAtScreen()
    {
        if (!SetDpi(SearchWindow.DpiOf(_hwnd), null))
        {
            // The picture on the Window page is of the screen.
            NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
        }
    }

    private void CreateResources()
    {
        CreateFonts();
        CreateBrushes();
    }

    private IntPtr[] Fonts => [_fontTitle, _fontSection, _fontBody, _fontSmall, _fontGlyph, _fontGlyphSmall];

    /// <summary>The fonts, and the logo of the title bar.</summary>
    private void CreateFonts()
    {
        string text = UiNative.TextFontFace(display: false);
        _fontTitle = CreateFont(15, NativeMethods.FwSemiBold, UiNative.TextFontFace(display: true));
        _fontSection = CreateFont(10.5, NativeMethods.FwSemiBold, text);
        _fontBody = CreateFont(10, NativeMethods.FwNormal, text);
        _fontSmall = CreateFont(9, NativeMethods.FwNormal, text);
        _fontGlyph = CreateFont(11, NativeMethods.FwNormal, UiNative.IconFontFace);
        _fontGlyphSmall = CreateFont(8, NativeMethods.FwNormal, UiNative.IconFontFace);

        DestroyLogo();
        _logo = UiNative.LoadAppIcon(Scale(16));
    }

    private void DestroyLogo()
    {
        if (_logo != IntPtr.Zero)
        {
            UiNative.DestroyIcon(_logo);
        }
    }

    private void CreateBrushes()
    {
        _brushBackground = Brush(_palette.Background);
        _brushSurface = Brush(_palette.Surface);
        _brushDim = Brush(_palette.Dim);
        _brushRaised = Brush(_palette.Raised);
        _brushBorder = Brush(_palette.Border);
        _brushAccent = Brush(_palette.Accent);
    }

    private void DeleteBrushes() =>
        DeleteAll([_brushBackground, _brushSurface, _brushRaised, _brushBorder, _brushAccent, _brushDim]);

    private static void DeleteAll(IntPtr[] objects)
    {
        foreach (IntPtr item in objects)
        {
            if (item != IntPtr.Zero)
            {
                NativeMethods.DeleteObject(item);
            }
        }
    }

    private void DestroyResources()
    {
        if (_backDc != IntPtr.Zero)
        {
            if (_backBitmap != IntPtr.Zero)
            {
                NativeMethods.SelectObject(_backDc, _previousBitmap);
                NativeMethods.DeleteObject(_backBitmap);
                _backBitmap = IntPtr.Zero;
            }

            NativeMethods.DeleteDC(_backDc);
            _backDc = IntPtr.Zero;
        }

        DeleteBrushes();
        DeleteAll(Fonts);
        DestroyLogo();
    }

    /// <summary>Switches colors when the theme is changed on the Appearance page.</summary>
    private void Retheme()
    {
        Palette next = Palette.For(IsDark(_draft.Theme), _draft.Accent);
        if (next == _palette)
        {
            return;
        }

        _palette = next;
        DeleteBrushes();
        CreateBrushes();
        UiNative.StyleWindow(_hwnd, _palette);
        BuildPage();
    }

    private static IntPtr WindowProc(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam)
    {
        SettingsWindow? window = s_instance;
        if (window is not null && window._hwnd == hwnd)
        {
            if (window._automation.Handle(message, wParam, lParam) is IntPtr answer)
            {
                return answer;
            }

            IntPtr result = window.HandleMessage(message, wParam, lParam);
            window._automation.LookAgain(message);
            return result;
        }

        return NativeMethods.DefWindowProcW(hwnd, message, wParam, lParam);
    }

    private IntPtr HandleMessage(uint message, IntPtr wParam, IntPtr lParam)
    {
        switch (message)
        {
            case WmNcCalcSize when wParam != IntPtr.Zero:
                // The whole window is client area; the title bar is ours.
                return IntPtr.Zero;

            case WmNcHitTest:
                return HitTest(lParam);

            case NativeMethods.WmPaint:
                Paint();
                return IntPtr.Zero;

            case NativeMethods.WmEraseBkgnd:
                return 1;

            case NativeMethods.WmMouseMove:
                if (!OnDrag(X(lParam), Y(lParam)))
                {
                    OnMouseMove(X(lParam), Y(lParam));
                }

                return IntPtr.Zero;

            case NativeMethods.WmMouseLeave:
                _trackingMouse = false;
                SetHover(null);
                return IntPtr.Zero;

            case NativeMethods.WmMouseWheel:
                NativeMethods.Point turnedAt = FromScreen(lParam);
                OnWheel((short)((wParam.ToInt64() >> 16) & 0xFFFF), turnedAt.X, turnedAt.Y);
                return IntPtr.Zero;

            case NativeMethods.WmLButtonDown:
                OnPress(X(lParam), Y(lParam));
                return IntPtr.Zero;

            case NativeMethods.WmLButtonUp:
                OnRelease(X(lParam), Y(lParam));
                return IntPtr.Zero;

            case WmCaptureChanged when lParam != _hwnd:
                // The button comes up in another window, or not at all.
                LetGo();
                NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
                return IntPtr.Zero;

            case WmSetCursor when (lParam.ToInt64() & 0xFFFF) == HtClient && OnSetCursor():
                return 1;

            case NativeMethods.WmDpiChanged or NativeMethods.WmSettingChange when _isMinimized:
                // Minimized it has no size. It looks at its screen when it is back.
                return IntPtr.Zero;

            case NativeMethods.WmDpiChanged:
                SetDpi((int)(wParam.ToInt64() & 0xFFFF), SearchWindow.SuggestedArea(lParam));
                return IntPtr.Zero;

            case NativeMethods.WmSettingChange when wParam == SpiSetWorkArea:
                // So it is after a change of resolution, or when the taskbar moves.
                LookAtScreen();
                return IntPtr.Zero;

            case NativeMethods.WmSize when wParam == SizeMinimized:
                _isMinimized = true;
                return IntPtr.Zero;

            case NativeMethods.WmSize when _isMinimized:
                _isMinimized = false;
                LookAtScreen();
                return IntPtr.Zero;

            case NativeMethods.WmEnterSizeMove:
                _isDragged = true;
                return IntPtr.Zero;

            case NativeMethods.WmExitSizeMove:
                _isDragged = false;
                LookAtScreen();
                return IntPtr.Zero;

            case NativeMethods.WmTimer when wParam == MovingTimerId:
                GoOnMoving(Stopwatch.GetTimestamp());
                return IntPtr.Zero;

            case NativeMethods.WmKeyDown or NativeMethods.WmSysKeyDown when _recording is HotkeyField field:
                // The one that asked for a shortcut may still be down.
                if (!IsRepeat(lParam))
                {
                    Record(field, (uint)wParam);
                }

                return IntPtr.Zero;

            case NativeMethods.WmChar or NativeMethods.WmSysChar when _recording is not null:
                return IntPtr.Zero;

            case WmSetFocus when !IsChild(_hwnd, wParam):
                // Back from another window. A text box had it, which Windows forgets.
                PassFocus();
                return IntPtr.Zero;

            case NativeMethods.WmCommand:
                long notification = ((long)wParam >> 16) & 0xFFFF;
                if (notification == EnChange && _edits.TryGetValue(lParam, out Action<string>? setter))
                {
                    setter(GetText(lParam));
                }
                else if (notification is EnSetFocus or EnKillFocus && _edits.ContainsKey(lParam))
                {
                    _focusedEdit = notification == EnSetFocus ? lParam : IntPtr.Zero;

                    if (Typing is TextFrame frame)
                    {
                        FocusClicked(frame);
                    }

                    NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
                }

                return IntPtr.Zero;

            case WmCtlColorEdit:
                // Fields are wells: the page background inside a framed box.
                SetTextColor(wParam, Palette.ToColorRef(_palette.Ink));
                SetBkColor(wParam, Palette.ToColorRef(_palette.Background));
                return _brushBackground;

            case WmClose:
                Close();
                return IntPtr.Zero;

            case NativeMethods.WmDestroy:
                DestroyResources();
                if (s_instance == this)
                {
                    s_instance = null;
                }

                return IntPtr.Zero;
        }

        return NativeMethods.DefWindowProcW(_hwnd, message, wParam, lParam);
    }

    private NativeMethods.Point FromScreen(IntPtr lParam)
    {
        var point = new NativeMethods.Point { X = X(lParam), Y = Y(lParam) };
        ScreenToClient(_hwnd, ref point);
        return point;
    }

    private IntPtr HitTest(IntPtr lParam)
    {
        NativeMethods.Point point = FromScreen(lParam);

        if (point.Y >= 0 && point.Y < Scale(TitleHeight) && TitleButtonAt(point.X, point.Y) == TitleButton.None)
        {
            return HtCaption;
        }

        return HtClient;
    }

    private void Close()
    {
        _recording = null;

        // _hwnd must still match while the window is destroyed: WindowProc routes
        // WM_DESTROY here only then, and that is where the GDI objects are freed.
        NativeMethods.DestroyWindow(_hwnd);
        _hwnd = IntPtr.Zero;
        s_instance = null;
    }

    // ------------------------------------------------------------------
    // Applying

    /// <summary>
    /// Saves the draft and makes it live. The launcher may refuse the main
    /// shortcut when another program owns it; the page then says so and the
    /// draft keeps the user's choice for another try.
    /// </summary>
    private bool Apply()
    {
        AppSettings settings = SettingsManager.Validate(SettingsManager.Clone(_draft));
        string? error = _owner.ApplySettings(settings);

        SettingsManager.Save(SettingsManager.Clone(_owner.CurrentSettings));
        bool startupOk = AutoStart.Set(_autoStart, Environment.ProcessPath ?? "glide.exe");

        if (error is not null)
        {
            // It is the first one on its page.
            if (_controls.Find(control => control is HotkeyField) is HotkeyField field)
            {
                Refuse(field);
            }

            SetStatus(error + " Pick another shortcut.", isError: true);
            return false;
        }

        if (!startupOk)
        {
            SetStatus("Settings saved, but Windows refused the startup entry.", isError: true);
            return false;
        }

        SetStatus("Settings saved and applied.", isError: false);
        return true;
    }

    private void Accept()
    {
        if (Apply())
        {
            Close();
        }
    }

    private void SetStatus(string text, bool isError)
    {
        _status = text;
        _statuses++;
        _statusIsError = isError;
        NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
    }

    // ------------------------------------------------------------------
    // Pages

    private int ContentLeft => Scale(SidebarWidth) + Scale(ContentPad);

    private int ContentRight
    {
        get
        {
            NativeMethods.GetClientRect(_hwnd, out NativeMethods.Rect client);
            return client.Width - Scale(ContentPad);
        }
    }

    private void BuildPage()
    {
        IntPtr[] oldEdits = [.. _edits.Keys];
        _isBuilt = false;
        _edits.Clear();
        _focusedEdit = IntPtr.Zero;
        _controls.Clear();
        _hover = null;
        _recording = null;
        ForgetRefusal();
        LetGo();

        var layout = new Layout(this, ContentLeft, Scale(TitleHeight) + Scale(22), ContentRight);

        switch (_page)
        {
            case Page.General:
                BuildGeneral(layout);
                break;
            case Page.Appearance:
                BuildAppearance(layout);
                break;
            case Page.Window:
                BuildWindow(layout);
                break;
            case Page.Hotkey:
                BuildHotkey(layout);
                break;
            case Page.FileSearch:
                BuildFileSearch(layout);
                break;
            case Page.Priorities:
                BuildPriorities(layout);
                break;
            case Page.WebSearch:
                BuildWebSearch(layout);
                break;
            case Page.Commands:
                BuildCommands(layout);
                break;
            case Page.Integration:
                BuildIntegration(layout);
                break;
            case Page.About:
                BuildAbout(layout);
                break;
        }

        layout.EndGroup();
        BuildFooter();
        _isBuilt = true;
        KeepFocus();

        foreach (IntPtr edit in oldEdits)
        {
            NativeMethods.DestroyWindow(edit);
        }

        NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
    }

    private void BuildGeneral(Layout layout)
    {
        layout.Title("General");
        layout.Check("Start Glide when Windows starts", () => _autoStart, v => _autoStart = v);
        layout.Check("Show Glide in the notification area", () => _draft.ShowTrayIcon, v => _draft.ShowTrayIcon = v);
        layout.Check("Hide the search window when it loses focus", () => _draft.HideWhenLosingFocus, v => _draft.HideWhenLosingFocus = v);

        layout.Section("Open folder with");
        layout.Note("Leave the program empty to open folders in File Explorer. %1 stands for the folder.");
        layout.Text("Program", () => _draft.OpenFolderWith.Path, v => _draft.OpenFolderWith.Path = v);
        layout.Text("Arguments", () => _draft.OpenFolderWith.Arguments, v => _draft.OpenFolderWith.Arguments = v);
    }

    private void BuildAppearance(Layout layout)
    {
        layout.Title("Appearance");
        layout.Section("Theme");

        string[] themes = ["system", "light", "dark"];
        string[] labels = ["Use the Windows setting", "Light", "Dark"];

        for (int i = 0; i < themes.Length; i++)
        {
            string theme = themes[i];
            layout.Radio(labels[i], () => _draft.Theme == theme, () =>
            {
                _draft.Theme = theme;
                Retheme();
            });
        }

        layout.Section("Accent color");
        layout.Swatches(() => _draft.Accent, name =>
        {
            _draft.Accent = name;
            Retheme();
        });

        layout.Note("The size and place of the search window and the bars are on the Window page.");
    }

    // The Window page edits one of the three windows at a time.
    private WindowKind _windowTab;

    private static readonly string[] Tabs = ["Search window", "Explorer bar", "Dialog bar"];

    private WindowPlacement TabPlacement => _windowTab switch
    {
        WindowKind.ExplorerBar => _draft.Layout.ExplorerBar,
        WindowKind.DialogBar => _draft.Layout.DialogBar,
        _ => _draft.Layout.Launcher,
    };

    private void BuildWindow(Layout layout)
    {
        layout.Title("Window");
        layout.Custom(new Segments(this, Tabs, () => (int)_windowTab, i =>
        {
            _windowTab = (WindowKind)i;
            BuildPage();
        }), Scale(34));

        var preview = new LayoutPreview(this);
        layout.Custom(preview, Scale(250));

        // Align buttons, Reset, the dialog's under/inside switch and the size.
        (int left, int top, int right) = layout.Reserve(Scale(32));
        int size = Scale(30);
        int x = left;

        void Align(AlignGlyph glyph, double? alignX, double? alignY)
        {
            _controls.Add(new AlignButton(this, glyph, () => preview.IsAligned(alignX, alignY), () => preview.Align(alignX, alignY))
            {
                Bounds = Rect(x, top + Scale(1), x + size, top + Scale(1) + size),
            });
            x += size + Scale(2);
        }

        Align(AlignGlyph.Left, 0, null);
        Align(AlignGlyph.Center, 0.5, null);
        Align(AlignGlyph.Right, 1, null);
        x += Scale(8);
        Align(AlignGlyph.Top, null, 0);
        Align(AlignGlyph.Middle, null, 0.5);
        Align(AlignGlyph.Bottom, null, 1);
        x += Scale(8);

        _controls.Add(new Button(this, "Reset", preview.Reset, primary: false) { Bounds = Rect(x, top, x + Scale(52), top + Scale(32)) });
        x += Scale(60);

        if (_windowTab == WindowKind.DialogBar)
        {
            WindowPlacement dialog = _draft.Layout.DialogBar;
            _controls.Add(new Toggle(this, "Under the dialog", () => !dialog.Inside, () => dialog.Inside = !dialog.Inside) { Bounds = Rect(x, top, x + Scale(116), top + Scale(32)) });
            x += Scale(124);
        }

        _controls.Add(new Readout(this, preview.Describe) { Bounds = Rect(x, top, right, top + Scale(32)) });

        layout.Note(_windowTab switch
        {
            WindowKind.ExplorerBar => "The bar sits inside the Explorer window and follows it. Drag it to place it and its edges to size it, or use the arrow keys, with Shift for the size.",
            WindowKind.DialogBar => "The bar attaches under the Open/Save dialog, or inside it over the file list, and follows it. Drag it to place it and its edges to size it, or use the arrow keys, with Shift for the size.",
            _ => "Drag the window to place it and its edges to size it, or use the arrow keys, with Shift for the size. Its place is a share of the screen, so it still fits at another resolution.",
        });

        (left, top, right) = layout.Reserve(Scale(28));
        WindowPlacement? lastMove = _owner.LastMove(_windowTab);
        _controls.Add(new Button(this, "Use where it was last moved", () => preview.UseLastMove(lastMove), primary: false)
        {
            Bounds = Rect(left, top, left + Scale(210), top + Scale(28)),
            IsEnabled = lastMove is not null,
        });
        _controls.Add(new Label(this, "Drag or Alt+arrows: moved until Glide closes.", LabelStyle.Line)
        {
            Bounds = Rect(left + Scale(222), top, right, top + Scale(28)),
        });
    }

    /// <summary>The work area of the monitor Options is on, in pixels at 100% scaling.</summary>
    private Box LogicalWorkArea()
    {
        NativeMethods.Rect screen = SearchWindow.WorkAreaOf(_hwnd);
        return new Box(0, 0, Math.Max(800, screen.Width * 96 / _screenDpi), Math.Max(500, screen.Height * 96 / _screenDpi));
    }

    private void BuildHotkey(Layout layout)
    {
        layout.Title("Hotkey");
        layout.Hotkey(
            "Show Glide",
            () => Describe(_draft.Hotkey),
            spec =>
            {
                if (HotkeyParser.TryParseSpec(spec, out HotkeySettings parsed))
                {
                    _draft.Hotkey.Modifiers = parsed.Modifiers;
                    _draft.Hotkey.Key = parsed.Key;
                }
            });

        layout.Button("Reset to default", () =>
        {
            var defaults = new HotkeySettings();
            _draft.Hotkey.Modifiers = defaults.Modifiers;
            _draft.Hotkey.Key = defaults.Key;
        });

        layout.Choice(
            "Pressing it while Glide is open",
            ["Hides Glide", "Keeps Glide open"],
            () => _draft.Hotkey.PressAgainHides ? 0 : 1,
            i => _draft.Hotkey.PressAgainHides = i == 0);

        layout.Check("Ignore the hotkey while a full-screen app is in front", () => _draft.Hotkey.DisableInFullScreen, v => _draft.Hotkey.DisableInFullScreen = v);

        layout.Section("Quick Switch");
        layout.Hotkey(
            "Jump a dialog to the Explorer folder",
            () => _draft.Integration.QuickSwitchHotkey,
            spec => _draft.Integration.QuickSwitchHotkey = spec);
        layout.Note("Registered only while an Open or Save dialog is in front, so the keys keep their meaning everywhere else.");

        layout.Section("In the search window");
        layout.Note("Enter open  ·  Ctrl+Enter open folder  ·  Shift+Enter copy path  ·  Ctrl+1…9 open a top result  ·  Tab browse into a folder  ·  F2 actions  ·  Alt+arrows move the window  ·  Esc hide");
    }

    private void BuildFileSearch(Layout layout)
    {
        layout.Title("File Search");
        layout.Section("Search filters");
        layout.Note("Type a keyword with a colon, such as doc: report, to search one kind of file.");

        const int Rows = 4;
        List<SearchFilterSettings> filters = [.. _draft.SearchFilters];
        int chosen = _filterPlace.Chosen = Math.Min(_filterPlace.Chosen, filters.Count - 1);

        void Store() => _draft.SearchFilters = [.. filters];

        layout.List(
            [("Keyword", 0.18), ("Name", 0.27), ("Finds", 0.55)],
            filters.Count,
            (row, column) => column switch
            {
                0 => filters[row].Keyword + ":",
                1 => filters[row].Name,
                _ => filters[row].FoldersOnly ? "folders"
                    : filters[row].Extensions.Length == 0 ? "files"
                    : string.Join(", ", filters[row].Extensions),
            },
            _filterPlace,
            Rows);

        layout.ListButtons(
            filters,
            _filterPlace,
            Rows,
            () => new SearchFilterSettings { Keyword = "new", Name = "New filter", Extensions = ["txt"] },
            hasOrder: true,
            Store);

        if (chosen >= 0)
        {
            SearchFilterSettings filter = filters[chosen];
            layout.TextPair(
                ("Keyword", () => filter.Keyword, v => filter.Keyword = v.Trim().TrimEnd(':')),
                ("Name", () => filter.Name, v => filter.Name = v));
            layout.Text(
                "Extensions",
                () => string.Join(", ", filter.Extensions),
                v => filter.Extensions = v.Split([',', ';', ' '], StringSplitOptions.RemoveEmptyEntries).Select(e => e.TrimStart('.').ToLowerInvariant()).ToArray());
            layout.Choice(
                "Finds",
                ["Files and folders", "Files only", "Folders only"],
                () => filter.FoldersOnly ? 2 : filter.FilesOnly ? 1 : 0,
                i =>
                {
                    filter.FilesOnly = i == 1;
                    filter.FoldersOnly = i == 2;
                });
        }

        layout.Check("Hide system and hidden files when browsing a folder", () => _draft.FileSearch.HideSystemAndHidden, v => _draft.FileSearch.HideSystemAndHidden = v);
    }

    private void BuildPriorities(Layout layout)
    {
        layout.Title("Priorities");
        layout.Note("One folder per line. Environment variables such as %USERPROFILE% work.");

        layout.MultilineText("High priority: listed first", () => Lines(_draft.FileSearch.HighPriorityPaths), v => _draft.FileSearch.HighPriorityPaths = SplitLines(v), lines: 3);
        layout.MultilineText("Low priority: listed last", () => Lines(_draft.FileSearch.RarelyUsedPaths), v => _draft.FileSearch.RarelyUsedPaths = SplitLines(v), lines: 4);
        layout.MultilineText("Never shown", () => Lines(_draft.FileSearch.DoNotIndexPaths), v => _draft.FileSearch.DoNotIndexPaths = SplitLines(v), lines: 3);
    }

    private void BuildWebSearch(Layout layout)
    {
        layout.Title("Web Search");
        layout.Note("Type the keyword, a space and your search: gg weather. {query} in the URL is replaced by your search. The first site is also offered when nothing on disk matches.");

        const int Rows = 6;
        List<WebSearchSettings> sites = [.. _draft.WebSearches];
        int chosen = _sitePlace.Chosen = Math.Min(_sitePlace.Chosen, sites.Count - 1);

        void Store() => _draft.WebSearches = [.. sites];

        layout.List(
            [("Keyword", 0.16), ("Name", 0.24), ("URL", 0.60)],
            sites.Count,
            (row, column) => column switch
            {
                0 => sites[row].Keyword,
                1 => sites[row].Name,
                _ => sites[row].Url,
            },
            _sitePlace,
            Rows);

        layout.ListButtons(
            sites,
            _sitePlace,
            Rows,
            () => new WebSearchSettings { Keyword = "new", Name = "New site", Url = "https://example.com/search?q={query}" },
            hasOrder: true,
            Store);

        if (chosen >= 0)
        {
            WebSearchSettings site = sites[chosen];
            layout.TextPair(
                ("Keyword", () => site.Keyword, v => site.Keyword = v.Trim()),
                ("Name", () => site.Name, v => site.Name = v));
            layout.Text("URL", () => site.Url, v => site.Url = v.Trim());
        }
    }

    private void BuildCommands(Layout layout)
    {
        layout.Title("Commands");
        layout.Note("Built in: " + string.Join(", ", CommandCatalog.BuiltIn.Select(c => c.Title)) + ". Type a few letters of a name to run it.");

        layout.Section("Your commands");
        const int Rows = 5;
        List<CustomCommandSettings> commands = [.. _draft.CustomCommands];
        int chosen = _commandPlace.Chosen = Math.Min(_commandPlace.Chosen, commands.Count - 1);

        void Store() => _draft.CustomCommands = [.. commands];

        layout.List(
            [("Name", 0.28), ("Program, file or URL", 0.47), ("Arguments", 0.25)],
            commands.Count,
            (row, column) => column switch
            {
                0 => commands[row].Title,
                1 => commands[row].Target,
                _ => commands[row].Arguments,
            },
            _commandPlace,
            Rows);

        layout.ListButtons(
            commands,
            _commandPlace,
            Rows,
            () => new CustomCommandSettings { Title = "Notepad", Target = "notepad.exe" },
            hasOrder: false,
            Store);

        if (chosen >= 0)
        {
            CustomCommandSettings command = commands[chosen];
            layout.Text("Name", () => command.Title, v => command.Title = v);
            layout.Text("Program, file or URL", () => command.Target, v => command.Target = v.Trim());
            layout.Text("Arguments", () => command.Arguments, v => command.Arguments = v);
        }
    }

    private void BuildIntegration(Layout layout)
    {
        layout.Title("Integration");

        layout.Section("File Explorer");
        layout.Check("Type in a folder to search", () => _draft.Integration.ExplorerTypeToSearch, v => _draft.Integration.ExplorerTypeToSearch = v);
        layout.Note("A search bar opens inside the window; a folder you pick opens in that same window.");

        layout.Section("Open and Save dialogs");
        layout.Check("Keep a search bar under the dialog while it is open", () => _draft.Integration.DialogSearchBar, v => _draft.Integration.DialogSearchBar = v);
        layout.Check("Type in the file list to search", () => _draft.Integration.DialogTypeToSearch, v => _draft.Integration.DialogTypeToSearch = v);
        layout.Check("Send the chosen file or folder to the dialog", () => _draft.Integration.EnableFileDialogIntegration, v => _draft.Integration.EnableFileDialogIntegration = v);
        layout.Check("Quick Switch to the folder open in Explorer (shortcut on the Hotkey page)", () => _draft.Integration.EnableQuickSwitch, v => _draft.Integration.EnableQuickSwitch = v);
        layout.Note("Glide drives Explorer and dialogs from outside; nothing is loaded into other programs.");
    }

    private void BuildAbout(Layout layout)
    {
        layout.Title("Glide");
        string version = typeof(SettingsWindow).Assembly.GetName().Version?.ToString(3) ?? "0.6";
        layout.Note($"Version {version}. A file search launcher in one small native process.");

        (double workingSet, double privateBytes) = MemoryUse();
        layout.Note($"Using {workingSet:0.0} MB of memory right now ({privateBytes:0.0} MB private).");

        layout.Section("Files");
        layout.Button("Open settings folder", () => NativeMethods.ShellExecuteW(IntPtr.Zero, "open", SettingsManager.SettingsDirectory, null, null, NativeMethods.SwShow));
        layout.Button("Open index folder", () => NativeMethods.ShellExecuteW(IntPtr.Zero, "open", Glide.App.Search.IndexLocator.Directory, null, null, NativeMethods.SwShow));
    }

    /// <summary>In the order of the Tab key; the last one is at the right.</summary>
    private void BuildFooter()
    {
        NativeMethods.GetClientRect(_hwnd, out NativeMethods.Rect client);
        int buttonWidth = Scale(96);
        int height = Scale(32);
        int top = client.Height - Scale(FooterHeight) + ((Scale(FooterHeight) - height) / 2);
        int right = client.Width - Scale(ContentPad);

        void Put(int fromRight, string text, Action click, bool primary)
        {
            int end = right - (fromRight * (buttonWidth + Scale(8)));
            _controls.Add(new Button(this, text, click, primary) { Bounds = Rect(end - buttonWidth, top, end, top + height) });
        }

        Put(2, "OK", Accept, primary: true);
        Put(1, "Cancel", Close, primary: false);
        Put(0, "Apply", () => Apply(), primary: false);
    }

    private static string Lines(string[] values) => string.Join("\r\n", values);

    private static string[] SplitLines(string text) =>
        text.Split(['\r', '\n'], StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);

    private static string Describe(HotkeySettings hotkey) =>
        HotkeyParser.TryParse(hotkey, out uint mods, out uint vk) ? HotkeyParser.ToSpec(mods, vk) : string.Join("+", hotkey.Modifiers.Append(hotkey.Key));

    // ------------------------------------------------------------------
    // Input

    private void OnMouseMove(int x, int y)
    {
        if (!_trackingMouse)
        {
            var track = new NativeMethods.TrackMouseEventStructure
            {
                cbSize = (uint)Marshal.SizeOf<NativeMethods.TrackMouseEventStructure>(),
                dwFlags = NativeMethods.TmeLeave,
                hwndTrack = _hwnd,
            };
            NativeMethods.TrackMouseEvent(ref track);
            _trackingMouse = true;
        }

        SetHover(TargetAt(x, y));
    }

    /// <summary><paramref name="turned"/> is 120 for a notch away from the user, and less for a touchpad.</summary>
    private void OnWheel(int turned, int x, int y)
    {
        const int Notch = 120;
        const int Rows = 3;

        if (ControlAt(x, y) is ListTable list)
        {
            _wheel -= turned * Rows;
            list.Scroll(_wheel / Notch);
            _wheel %= Notch;

            // Another row is under the pointer now.
            OnMouseMove(x, y);
        }
    }

    private void SetHover(Target? target)
    {
        if (target != _hover)
        {
            _hover = target;
            NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
        }
    }

    /// <summary>What the pointer does with a thing. While the button is down on one, the others do not answer.</summary>
    private Touch TouchOf(Target target)
    {
        if (_hover != target)
        {
            return Touch.None;
        }

        return _pressed is null ? Touch.Hovered : _pressed == target ? Touch.Pressed : Touch.None;
    }

    private void OnClick(Target target)
    {
        switch (target.Button)
        {
            case TitleButton.Close:
                Close();
                return;
            case TitleButton.Minimize:
                NativeMethods.ShowWindow(_hwnd, SwMinimize);
                return;
        }

        if (target.Page >= 0)
        {
            GoTo(target.Page);
            return;
        }

        target.Control?.Click(target.Part);
    }

    private Target? TargetAt(int x, int y)
    {
        // The pointer may be let go of anywhere.
        NativeMethods.GetClientRect(_hwnd, out NativeMethods.Rect client);
        if (!Contains(client, x, y))
        {
            return null;
        }

        if (TitleButtonAt(x, y) is var button and not TitleButton.None)
        {
            return Target.Of(button);
        }

        if (NavIndexAt(x, y) is var page and >= 0)
        {
            return Target.Of(page);
        }

        return ControlAt(x, y) is Control control ? Target.Of(control, control.PartAt(x, y)) : null;
    }

    /// <summary>A key for the field that is waiting for a shortcut.</summary>
    private void Record(HotkeyField field, uint vk)
    {
        ForgetRefusal();

        switch (vk)
        {
            case 0x1B: // Escape cancels
                _recording = null;
                NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
                return;

            case 0x10 or 0x11 or 0x12 or 0x5B or 0x5C or 0xA0 or 0xA1 or 0xA2 or 0xA3 or 0xA4 or 0xA5:
                // A modifier alone: keep waiting for the key.
                return;
        }

        uint mods = 0;
        if (IsHeld(NativeMethods.VkControl))
        {
            mods |= HotkeyModifiers.Control;
        }

        if (IsHeld(NativeMethods.VkShift))
        {
            mods |= HotkeyModifiers.Shift;
        }

        if (IsHeld(NativeMethods.VkMenu))
        {
            mods |= HotkeyModifiers.Alt;
        }

        if (IsHeld(0x5B) || IsHeld(0x5C))
        {
            mods |= HotkeyModifiers.Win;
        }

        // A global shortcut needs a modifier, except the function keys, and
        // only keys that survive a save and reload are accepted.
        bool functionKey = vk is >= 0x70 and <= 0x7B;
        string spec = HotkeyParser.ToSpec(mods, vk);

        if ((mods == 0 && !functionKey) ||
            !HotkeyParser.TryParseSpec(spec, out HotkeySettings parsed) ||
            !HotkeyParser.TryParse(parsed, out uint checkMods, out uint checkVk) ||
            checkMods != mods || checkVk != vk)
        {
            Refuse(field);
            SetStatus("That combination cannot be a shortcut. Hold Ctrl, Alt, Shift or Win with a letter, digit, F-key, Space or /.", isError: true);
            return;
        }

        field.Set(spec);
        _recording = null;
        _status = null;
        NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
    }

    private Control? ControlAt(int x, int y)
    {
        foreach (Control control in _controls)
        {
            if (control.Enabled && Contains(control.Bounds, x, y))
            {
                return control;
            }
        }

        return null;
    }

    private static bool Contains(NativeMethods.Rect rect, int x, int y) =>
        x >= rect.Left && x < rect.Right && y >= rect.Top && y < rect.Bottom;

    private int NavIndexAt(int x, int y)
    {
        if (x >= Scale(SidebarWidth) || y < Scale(TitleHeight) + Scale(12))
        {
            return -1;
        }

        int index = (y - Scale(TitleHeight) - Scale(12)) / Scale(38);
        return index >= 0 && index < Pages.Length ? index : -1;
    }

    private TitleButton TitleButtonAt(int x, int y)
    {
        NativeMethods.GetClientRect(_hwnd, out NativeMethods.Rect client);
        if (y < 0 || y >= Scale(TitleHeight))
        {
            return TitleButton.None;
        }

        int width = Scale(46);
        if (x >= client.Width - width)
        {
            return TitleButton.Close;
        }

        return x >= client.Width - (2 * width) ? TitleButton.Minimize : TitleButton.None;
    }

    // ------------------------------------------------------------------
    // Painting

    private void Paint()
    {
        NativeMethods.BeginPaint(_hwnd, out NativeMethods.PaintStruct paint);
        NativeMethods.GetClientRect(_hwnd, out NativeMethods.Rect client);
        EnsureBackBuffer(paint.Hdc, client.Width, client.Height);
        IntPtr dc = _backDc;

        // Only what reaches into the part that is asked for.
        NativeMethods.Rect part = paint.Paint;
        int saved = NativeMethods.SaveDC(dc);
        NativeMethods.IntersectClipRect(dc, part.Left, part.Top, part.Right, part.Bottom);
        NativeMethods.SelectObject(dc, _fontBody);

        Fill(dc, 0, 0, client.Width, client.Height, _brushBackground);

        // The page sits on a Surface panel set into the window, rounded at
        // its top-left corner; its other corners run past the window edges.
        int panelLeft = Scale(SidebarWidth);
        int panelTop = Scale(TitleHeight);
        int overhang = Scale(20);
        UiNative.FillRounded(dc, panelLeft, panelTop, client.Width + overhang, client.Height + overhang, Scale(10), _brushBorder);
        UiNative.FillRounded(dc, panelLeft + Scale(1), panelTop + Scale(1), client.Width + overhang, client.Height + overhang, Scale(9), _brushSurface);
        NativeMethods.SetBkMode(dc, NativeMethods.Transparent);

        if (part.Top < panelTop)
        {
            PaintTitleBar(dc, client.Width);
        }

        if (part.Left < panelLeft)
        {
            PaintNavigation(dc);
        }

        foreach (Control control in _controls)
        {
            if (control.Bounds.Overlaps(part))
            {
                control.Paint(dc);
            }
        }

        // Footer rule and status line.
        int footerTop = client.Height - Scale(FooterHeight);
        Fill(dc, Scale(SidebarWidth), footerTop, client.Width, footerTop + Scale(1), _brushBorder);

        if (_showsFocus && FocusLine() is (NativeMethods.Rect area, int radius))
        {
            UiNative.DrawRing(dc, area, radius, Scale(2), LineColor(Focused, _palette.Accent));
        }

        if (_status is not null)
        {
            NativeMethods.SelectObject(dc, _fontSmall);
            SetColor(dc, _statusIsError ? _palette.Warning : _palette.Accent);
            var rect = Rect(ContentLeft, footerTop + Scale(6), client.Width - Scale(350), client.Height - Scale(2));
            NativeMethods.DrawTextW(dc, _status, _status.Length, ref rect, NativeMethods.DtLeft | DtWordBreak | NativeMethods.DtNoPrefix);
        }

        NativeMethods.RestoreDC(dc, saved);
        NativeMethods.BitBlt(paint.Hdc, 0, 0, client.Width, client.Height, dc, 0, 0, NativeMethods.Srccopy);
        NativeMethods.EndPaint(_hwnd, ref paint);
    }

    private void PaintTitleBar(IntPtr dc, int width)
    {
        int height = Scale(TitleHeight);

        if (_logo != IntPtr.Zero)
        {
            int size = Scale(16);
            UiNative.DrawIconEx(dc, Scale(14), (height - size) / 2, _logo, size, size, 0, IntPtr.Zero, 0x0003);
        }

        NativeMethods.SelectObject(dc, _fontSmall);
        SetColor(dc, _palette.Ink);
        DrawText(dc, "Glide Options", Scale(40), 0, width / 2, height);

        int buttonWidth = Scale(46);
        PaintTitleButton(dc, width - buttonWidth, buttonWidth, height, "", TitleButton.Close);
        PaintTitleButton(dc, width - (2 * buttonWidth), buttonWidth, height, "", TitleButton.Minimize);
    }

    private void PaintTitleButton(IntPtr dc, int left, int width, int height, string glyph, TitleButton button)
    {
        const int CloseRed = 0xC42B1C;
        (int ground, int color) = (button, TouchOf(Target.Of(button))) switch
        {
            (TitleButton.Close, Touch.Hovered) => (CloseRed, 0xFFFFFF),
            (TitleButton.Close, Touch.Pressed) => (AccentPresets.Mix(0xFFFFFF, CloseRed, 0.1), 0xFFFFFF),
            (_, Touch touch) => (_palette.Shaded(_palette.Background, touch), _palette.Ink),
        };

        FillBox(dc, left, 0, left + width, height, ground);
        NativeMethods.SelectObject(dc, _fontGlyphSmall);
        SetColor(dc, color);
        DrawCentered(dc, glyph, left, 0, left + width, height);
    }

    /// <summary>A page in the list on the left.</summary>
    private NativeMethods.Rect PageArea(int number)
    {
        int edge = Scale(8);
        int gap = Scale(2);
        int height = Scale(38);
        int top = Scale(TitleHeight) + Scale(12) + (number * height);
        return Rect(edge, top + gap, Scale(SidebarWidth) - edge, top + height - gap);
    }

    private void PaintNavigation(IntPtr dc)
    {
        NativeMethods.Rect marker = PageMarker();
        int touched = Enumerable.Range(0, Pages.Length).FirstOrDefault(i => TouchOf(Target.Of(i)) != Touch.None, -1);

        // At rest the marker covers all of its row.
        if (touched >= 0 && PageArea(touched) is var under && under.Top != marker.Top)
        {
            int color = _palette.Shaded(_palette.Background, TouchOf(Target.Of(touched)));
            FillRoundedBox(dc, under.Left, under.Top, under.Right, under.Bottom, Scale(6), color);
        }

        int ground = _palette.Shaded(_palette.Selection, TouchOf(Target.Of(PageNumber)));
        FillRoundedBox(dc, marker.Left, marker.Top, marker.Right, marker.Bottom, Scale(6), ground);

        int gap = Scale(11) - Scale(2);
        UiNative.FillRounded(dc, marker.Left, marker.Top + gap, marker.Left + Scale(3), marker.Bottom - gap, Scale(2), _brushAccent);

        for (int i = 0; i < Pages.Length; i++)
        {
            NativeMethods.Rect row = PageArea(i);
            double share = Motion.Cover(marker.Top, row.Top, row.Height);

            NativeMethods.SelectObject(dc, _fontGlyph);
            SetColor(dc, AccentPresets.Mix(_palette.Accent, _palette.Dim, share));
            DrawCentered(dc, Pages[i].Glyph, row.Left + Scale(10), row.Top, row.Left + Scale(32), row.Bottom);

            NativeMethods.SelectObject(dc, _fontBody);
            SetColor(dc, AccentPresets.Mix(_palette.Ink, _palette.Dim, i == touched ? 1 : share));
            DrawText(dc, Pages[i].Label, row.Left + Scale(42), row.Top, row.Right, row.Bottom);
        }
    }

    private void EnsureBackBuffer(IntPtr hdc, int width, int height)
    {
        if (_backDc != IntPtr.Zero && _backWidth == width && _backHeight == height)
        {
            return;
        }

        if (_backDc == IntPtr.Zero)
        {
            _backDc = NativeMethods.CreateCompatibleDC(hdc);
        }

        if (_backBitmap != IntPtr.Zero)
        {
            NativeMethods.SelectObject(_backDc, _previousBitmap);
            NativeMethods.DeleteObject(_backBitmap);
        }

        _backBitmap = NativeMethods.CreateCompatibleBitmap(hdc, Math.Max(1, width), Math.Max(1, height));
        _previousBitmap = NativeMethods.SelectObject(_backDc, _backBitmap);
        _backWidth = width;
        _backHeight = height;
    }

    // ------------------------------------------------------------------
    // Helpers

    private static void Fill(IntPtr dc, int left, int top, int right, int bottom, IntPtr brush)
    {
        var rect = new NativeMethods.Rect { Left = left, Top = top, Right = right, Bottom = bottom };
        NativeMethods.FillRect(dc, ref rect, brush);
    }

    private static void SetColor(IntPtr dc, int rgb) => NativeMethods.SetTextColor(dc, Palette.ToColorRef(rgb));

    private static void DrawText(IntPtr dc, string text, int left, int top, int right, int bottom)
    {
        if (text.Length == 0 || right <= left)
        {
            return;
        }

        var rect = new NativeMethods.Rect { Left = left, Top = top, Right = right, Bottom = bottom };
        NativeMethods.DrawTextW(dc, text, text.Length, ref rect, NativeMethods.DtLeft | NativeMethods.DtVCenter | NativeMethods.DtSingleLine | NativeMethods.DtNoPrefix | NativeMethods.DtEndEllipsis);
    }

    private static void DrawCentered(IntPtr dc, string text, int left, int top, int right, int bottom)
    {
        var rect = new NativeMethods.Rect { Left = left, Top = top, Right = right, Bottom = bottom };
        NativeMethods.DrawTextW(dc, text, text.Length, ref rect, NativeMethods.DtCenter | NativeMethods.DtVCenter | NativeMethods.DtSingleLine | NativeMethods.DtNoPrefix);
    }

    private static NativeMethods.Rect Rect(int left, int top, int right, int bottom) =>
        new() { Left = left, Top = top, Right = right, Bottom = bottom };

    private static IntPtr Brush(int rgb) => NativeMethods.CreateSolidBrush(Palette.ToColorRef(rgb));

    private IntPtr CreateFont(double points, int weight, string face) =>
        NativeMethods.CreateFontW(-(int)Math.Round(points * _dpi / 72.0), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face);

    private int Scale(int value) => (int)Math.Round(value * _dpi / 96.0);

    private static int X(IntPtr lParam) => (short)(lParam.ToInt64() & 0xFFFF);

    private static int Y(IntPtr lParam) => (short)((lParam.ToInt64() >> 16) & 0xFFFF);

    private static string GetText(IntPtr hwnd)
    {
        int length = GetWindowTextLengthW(hwnd);
        if (length <= 0)
        {
            return string.Empty;
        }

        char[] buffer = new char[length + 1];
        fixed (char* pointer = buffer)
        {
            int read = GetWindowTextW(hwnd, pointer, buffer.Length);
            return new string(pointer, 0, read);
        }
    }

    private static bool IsDark(string theme) =>
        theme == "dark" || (theme == "system" && SystemUsesDarkMode());

    [SuppressMessage("Interoperability", "CA1416:Validate platform compatibility", Justification = "Windows only.")]
    private static bool SystemUsesDarkMode()
    {
        try
        {
            using var key = Microsoft.Win32.Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
            return key?.GetValue("AppsUseLightTheme") is int value && value == 0;
        }
        catch (Exception ex) when (ex is System.Security.SecurityException or UnauthorizedAccessException or IOException)
        {
            return false;
        }
    }

    private static (double WorkingSetMb, double PrivateMb) MemoryUse()
    {
        var counters = new ProcessMemoryCounters { Size = (uint)sizeof(ProcessMemoryCounters) };
        if (!GetProcessMemoryInfo(GetCurrentProcess(), &counters, counters.Size))
        {
            return (0, 0);
        }

        return (counters.WorkingSetSize / 1048576.0, counters.PrivateUsage / 1048576.0);
    }

    /// <summary>Creates a themed native text box as a child of the window.</summary>
    private IntPtr CreateEdit(NativeMethods.Rect bounds, string text, bool multiline, Action<string> setter)
    {
        int style = multiline
            ? WsChild | WsVisible | WsTabStop | WsVScroll | EsMultiline | EsAutoVScroll | EsWantReturn
            : WsChild | WsVisible | WsTabStop | EsAutoHScroll;

        IntPtr edit = NativeMethods.CreateWindowExW(0, "EDIT", text, style, bounds.Left, bounds.Top, bounds.Right - bounds.Left, bounds.Bottom - bounds.Top, _hwnd, IntPtr.Zero, NativeMethods.GetModuleHandleW(null), IntPtr.Zero);
        if (edit == IntPtr.Zero)
        {
            return IntPtr.Zero;
        }

        NativeMethods.SendMessageW(edit, WmSetFont, _fontBody, 1);
        SetWindowTheme(edit, _palette.IsDark ? "DarkMode_Explorer" : "Explorer", null);
        _edits[edit] = setter;
        return edit;
    }

    // The edit control that has the keyboard, for the focus ring on its frame.
    private IntPtr _focusedEdit;

    private const int EnSetFocus = 0x0100;
    private const int EnKillFocus = 0x0200;

    private int MeasureNote(string text, int width)
    {
        IntPtr dc = GetDC(_hwnd);
        IntPtr old = NativeMethods.SelectObject(dc, _fontSmall);
        var rect = new NativeMethods.Rect { Left = 0, Top = 0, Right = width, Bottom = 0 };
        NativeMethods.DrawTextW(dc, text, text.Length, ref rect, NativeMethods.DtLeft | DtWordBreak | NativeMethods.DtNoPrefix | DtCalcRect);
        NativeMethods.SelectObject(dc, old);
        ReleaseDC(_hwnd, dc);
        return rect.Bottom;
    }

    // ------------------------------------------------------------------
    // Controls

    private abstract partial class Control(SettingsWindow owner)
    {
        protected SettingsWindow Owner { get; } = owner;

        public NativeMethods.Rect Bounds { get; set; }

        public virtual bool Enabled => true;

        protected Touch TouchOf(int part = -1) => Owner.TouchOf(Target.Of(this, part));

        public abstract void Paint(IntPtr dc);

        /// <summary>The row, tab or color at a place in a control that has several; otherwise -1.</summary>
        public virtual int PartAt(int x, int y) => -1;

        public virtual void Click(int part)
        {
        }

        /// <summary>Whether the keyboard can go here.</summary>
        public virtual bool IsStop => Enabled;

        /// <summary>Whether the arrows and not Tab lead from here to the other.</summary>
        public virtual bool SharesStopWith(Control other) => false;

        /// <summary>Whether it stands for those it shares a stop with.</summary>
        public virtual bool IsChosen => false;

        /// <summary>Whether Enter does here what Space does. Elsewhere it is OK.</summary>
        public virtual bool TakesEnter => false;

        /// <summary>Follows an arrow, Home, End, Page Up or Page Down. False when it means nothing here.</summary>
        public virtual bool Lead(int key, bool isShifted) => false;

        /// <summary>
        /// The line around it while it has the keyboard, and how round its corners
        /// are. With a gap, because it would not show on a button of its color.
        /// </summary>
        public virtual (NativeMethods.Rect Area, int Radius)? FocusLine() =>
            (Around(Bounds, Owner.Scale(4), Owner.Scale(4)), Owner.Scale(9));
    }

    /// <summary>A rounded box with an outline, drawn as one box in another.</summary>
    private static void Framed(IntPtr dc, int left, int top, int right, int bottom, int radius, int edge, int outline, int inside)
    {
        FillRoundedBox(dc, left, top, right, bottom, radius, outline);
        FillRoundedBox(dc, left + edge, top + edge, right - edge, bottom - edge, Math.Max(1, radius - edge), inside);
    }

    /// <summary>
    /// The box of something to type in or to choose from. Its color is close to
    /// that of what it lies on, so the line has to show where it is.
    /// </summary>
    private void Boxed(IntPtr dc, int left, int top, int right, int bottom, Touch touch) =>
        Framed(dc, left, top, right, bottom, Scale(5), Scale(1), _palette.Dim, _palette.Shaded(_palette.Background, touch));

    /// <summary>The box after the label of a choice or a shortcut.</summary>
    private NativeMethods.Rect FieldArea(NativeMethods.Rect bounds, int left, int width) =>
        Rect(left, bounds.Top + Scale(2), Math.Min(bounds.Right, left + Scale(width)), bounds.Bottom - Scale(2));

    private enum LabelStyle
    {
        /// <summary>The name of the page.</summary>
        Title,

        /// <summary>The name of what follows on it.</summary>
        Section,

        /// <summary>An explanation, of as many lines as it takes.</summary>
        Note,
        Line,
    }

    private sealed partial class Label(SettingsWindow owner, string text, LabelStyle style) : Control(owner)
    {
        public override bool Enabled => false;

        public override void Paint(IntPtr dc)
        {
            (IntPtr font, int color) = style switch
            {
                LabelStyle.Title => (Owner._fontTitle, Owner._palette.Ink),
                LabelStyle.Section => (Owner._fontSection, Owner._palette.Ink),
                _ => (Owner._fontSmall, Owner._palette.Dim),
            };
            NativeMethods.SelectObject(dc, font);
            SetColor(dc, color);
            var rect = Bounds;
            uint flags = style == LabelStyle.Note
                ? NativeMethods.DtLeft | DtWordBreak | NativeMethods.DtNoPrefix
                : NativeMethods.DtLeft | NativeMethods.DtVCenter | NativeMethods.DtSingleLine | NativeMethods.DtNoPrefix | NativeMethods.DtEndEllipsis;
            NativeMethods.DrawTextW(dc, text, text.Length, ref rect, flags);
        }
    }

    private sealed partial class Check(SettingsWindow owner, string text, Func<bool> get, Action<bool> set, bool radio) : Control(owner)
    {
        public override void Paint(IntPtr dc)
        {
            int size = Owner.Scale(18);
            int top = Bounds.Top + ((Bounds.Bottom - Bounds.Top - size) / 2);
            int radius = radio ? size / 2 : Owner.Scale(4);
            Palette colors = Owner._palette;
            Touch touch = TouchOf();

            if (get())
            {
                FillRoundedBox(dc, Bounds.Left, top, Bounds.Left + size, top + size, radius, colors.Shaded(colors.Accent, touch));

                if (radio)
                {
                    int dot = Owner.Scale(6);
                    int dotLeft = Bounds.Left + ((size - dot) / 2);
                    int dotTop = top + ((size - dot) / 2);
                    UiNative.FillRounded(dc, dotLeft, dotTop, dotLeft + dot, dotTop + dot, dot / 2, Owner._brushBackground);
                }
                else
                {
                    NativeMethods.SelectObject(dc, Owner._fontGlyphSmall);
                    SetColor(dc, Owner._palette.OnAccent);
                    DrawCentered(dc, "", Bounds.Left, top, Bounds.Left + size, top + size);
                }
            }
            else
            {
                int outline = touch == Touch.None ? colors.Dim : colors.Accent;
                Framed(dc, Bounds.Left, top, Bounds.Left + size, top + size, radius, Owner.Scale(1), outline, colors.Shaded(colors.Background, touch));
            }

            NativeMethods.SelectObject(dc, Owner._fontBody);
            SetColor(dc, Owner._palette.Ink);
            DrawText(dc, text, Bounds.Left + size + Owner.Scale(10), Bounds.Top, Bounds.Right, Bounds.Bottom);
        }

        public override void Click(int part)
        {
            set(radio || !get());
        }

        private bool IsRadio => radio;

        public override bool SharesStopWith(Control other) => radio && other is Check { IsRadio: true };

        public override bool IsChosen => radio && get();

        public override bool Lead(int key, bool isShifted)
        {
            if (!radio || !Owner.LeadInGroup(key))
            {
                return false;
            }

            Owner.Focused?.Click(-1);
            return true;
        }

        public override (NativeMethods.Rect Area, int Radius)? FocusLine() =>
            (Around(Bounds, Owner.Scale(8), -Owner.Scale(3)), Owner.Scale(6));
    }

    private sealed partial class Button(SettingsWindow owner, string text, Action click, bool primary) : Control(owner)
    {
        public bool IsEnabled { get; init; } = true;

        public override bool Enabled => IsEnabled;

        public override void Paint(IntPtr dc)
        {
            int ground = Owner._palette.Shaded(primary ? Owner._palette.Accent : Owner._palette.Raised, TouchOf());
            FillRoundedBox(dc, Bounds.Left, Bounds.Top, Bounds.Right, Bounds.Bottom, Owner.Scale(5), ground);

            NativeMethods.SelectObject(dc, Owner._fontBody);
            SetColor(dc, primary ? Owner._palette.OnAccent : IsEnabled ? Owner._palette.Ink : Owner._palette.Placeholder);
            DrawCentered(dc, text, Bounds.Left, Bounds.Top, Bounds.Right, Bounds.Bottom);
        }

        public override void Click(int part) => click();

        public override bool TakesEnter => true;
    }

    /// <summary>
    /// The accent presets as a row of circles in the current theme's values,
    /// the chosen one ringed, with its name after the row.
    /// </summary>
    private sealed partial class Swatches(SettingsWindow owner, Func<string> get, Action<string> set) : Control(owner)
    {
        private int Size => Owner.Scale(24);

        private int Pitch => Size + Owner.Scale(12);

        private int Left => Bounds.Left + Owner.Scale(5);

        private int Chosen
        {
            get
            {
                string current = AccentPresets.Find(get()).Name;
                int at = 0;

                while (AccentPresets.All[at].Name != current)
                {
                    at++;
                }

                return at;
            }
        }

        public override void Paint(IntPtr dc)
        {
            string current = AccentPresets.Find(get()).Name;
            int top = Bounds.Top + ((Bounds.Bottom - Bounds.Top - Size) / 2);
            int ring = Owner.Scale(5);
            int gap = Owner.Scale(3);
            string label = string.Empty;

            for (int i = 0; i < AccentPresets.All.Count; i++)
            {
                AccentPreset preset = AccentPresets.All[i];
                int left = Left + (i * Pitch);

                bool chosen = preset.Name == current;
                Touch touch = TouchOf(i);

                if (chosen)
                {
                    label = preset.Label;
                }

                if (chosen || touch != Touch.None)
                {
                    int color = chosen || touch == Touch.Pressed ? Owner._palette.Ink : Owner._palette.Dim;
                    FillRoundedBox(dc, left - ring, top - ring, left + Size + ring, top + Size + ring, (Size / 2) + ring, color);
                    UiNative.FillRounded(dc, left - gap, top - gap, left + Size + gap, top + Size + gap, (Size / 2) + gap, Owner._brushSurface);
                }

                IntPtr fill = NativeMethods.CreateSolidBrush(Palette.ToColorRef(Owner._palette.IsDark ? preset.Dark : preset.Light));
                UiNative.FillRounded(dc, left, top, left + Size, top + Size, Size / 2, fill);
                NativeMethods.DeleteObject(fill);
            }

            NativeMethods.SelectObject(dc, Owner._fontBody);
            SetColor(dc, Owner._palette.Dim);
            int textLeft = Left + (AccentPresets.All.Count * Pitch) + Owner.Scale(6);
            DrawText(dc, label, textLeft, Bounds.Top, Bounds.Right, Bounds.Bottom);
        }

        public override int PartAt(int x, int y)
        {
            int offset = x - Left + Owner.Scale(6);
            return offset >= 0 && offset / Pitch < AccentPresets.All.Count ? offset / Pitch : -1;
        }

        public override void Click(int part)
        {
            if (part >= 0)
            {
                set(AccentPresets.All[part].Name);
            }
        }

        public override bool Lead(int key, bool isShifted)
        {
            if (Led(key, Chosen, AccentPresets.All.Count) is not int to)
            {
                return false;
            }

            Click(to);
            return true;
        }

        /// <summary>Around all circles, as far from them as from a button.</summary>
        public override (NativeMethods.Rect Area, int Radius)? FocusLine()
        {
            int edge = Owner.Scale(9);
            int top = Bounds.Top + ((Bounds.Bottom - Bounds.Top - Size) / 2);
            int right = Left + ((AccentPresets.All.Count - 1) * Pitch) + Size;
            return (Around(SettingsWindow.Rect(Left, top, right, top + Size), edge, edge), (Size / 2) + edge);
        }
    }

    /// <summary>A label and a value box; clicking opens the choices as a menu.</summary>
    private sealed partial class Choice(SettingsWindow owner, string label, string[] options, Func<int> get, Action<int> set, int boxLeft) : Control(owner)
    {
        private NativeMethods.Rect Box => Owner.FieldArea(Bounds, boxLeft, 260);

        public override void Paint(IntPtr dc)
        {
            NativeMethods.SelectObject(dc, Owner._fontBody);
            SetColor(dc, Owner._palette.Ink);
            DrawText(dc, label, Bounds.Left, Bounds.Top, boxLeft - Owner.Scale(12), Bounds.Bottom);

            NativeMethods.Rect box = Box;
            int right = box.Right;
            Owner.Boxed(dc, box.Left, box.Top, right, box.Bottom, TouchOf());
            int index = Math.Clamp(get(), 0, options.Length - 1);
            DrawText(dc, options[index], boxLeft + Owner.Scale(12), Bounds.Top, right - Owner.Scale(30), Bounds.Bottom);

            NativeMethods.SelectObject(dc, Owner._fontGlyphSmall);
            SetColor(dc, Owner._palette.Dim);
            DrawCentered(dc, "", right - Owner.Scale(30), Bounds.Top, right - Owner.Scale(6), Bounds.Bottom);
        }

        public override void Click(int part)
        {
            IntPtr menu = NativeMethods.CreatePopupMenu();
            for (int i = 0; i < options.Length; i++)
            {
                NativeMethods.AppendMenuW(menu, NativeMethods.MfString | (i == get() ? NativeMethods.MfChecked : 0), (UIntPtr)(i + 1), options[i]);
            }

            var point = new NativeMethods.Point { X = boxLeft, Y = Bounds.Bottom };
            ClientToScreen(Owner._hwnd, ref point);
            int picked = NativeMethods.TrackPopupMenuEx(menu, NativeMethods.TpmRetcmd | NativeMethods.TpmNonotify | NativeMethods.TpmLeftAlign, point.X, point.Y, Owner._hwnd, IntPtr.Zero);
            NativeMethods.DestroyMenu(menu);

            if (picked > 0)
            {
                set(picked - 1);
                Owner.BuildPage();
            }
        }

        public override bool TakesEnter => true;

        public override bool Lead(int key, bool isShifted)
        {
            int here = get();

            if (Led(key, here, options.Length) is not int to)
            {
                return false;
            }

            if (to != here)
            {
                set(to);
                Owner.BuildPage();
            }

            return true;
        }

        public override (NativeMethods.Rect Area, int Radius)? FocusLine() => (Box, Owner.Scale(5));
    }

    /// <summary>Shows a shortcut; clicked, it waits for the next key combination.</summary>
    private sealed partial class HotkeyField(SettingsWindow owner, string label, Func<string> get, Action<string> set, int boxLeft) : Control(owner)
    {
        public void Set(string spec) => set(spec);

        /// <summary>It is beside its place while it shakes.</summary>
        private NativeMethods.Rect Box
        {
            get
            {
                NativeMethods.Rect place = Owner.FieldArea(Bounds, boxLeft, 320);
                int shift = (int)Math.Round((Owner.RefusalOf(this)?.Shift ?? 0) * Owner._dpi / 96.0);
                return Rect(place.Left + shift, place.Top, place.Right + shift, place.Bottom);
            }
        }

        public override void Paint(IntPtr dc)
        {
            Palette palette = Owner._palette;
            bool recording = Owner._recording == this;
            NativeMethods.Rect box = Box;

            NativeMethods.SelectObject(dc, Owner._fontBody);
            SetColor(dc, palette.Ink);
            DrawText(dc, label, Bounds.Left, Bounds.Top, boxLeft - Owner.Scale(12), Bounds.Bottom);

            int line = Owner.LineColor(this, recording ? palette.Accent : palette.Dim);
            int ground = recording ? palette.AccentSoft : palette.Shaded(palette.Background, TouchOf());
            Framed(dc, box.Left, box.Top, box.Right, box.Bottom, Owner.Scale(5), Owner.Scale(1), line, ground);

            SetColor(dc, recording ? palette.Accent : palette.Ink);
            string text = recording ? "Press the new shortcut…   Esc cancels" : get();
            DrawText(dc, text, box.Left + Owner.Scale(12), Bounds.Top, box.Right - Owner.Scale(8), Bounds.Bottom);
        }

        public override void Click(int part)
        {
            Owner._recording = this;
        }

        public override bool TakesEnter => true;

        public override (NativeMethods.Rect Area, int Radius)? FocusLine() => (Box, Owner.Scale(5));
    }

    /// <summary>A table with a selected row; selecting rebuilds the page to show the row's fields.</summary>
    private sealed partial class ListTable(
        SettingsWindow owner,
        (string Header, double Share)[] columns,
        int count,
        Func<int, int, string> cell,
        Place place,
        int rows) : Control(owner)
    {
        private const string IfEmpty = "Nothing yet. Add one below.";

        private int RowHeight => Owner.Scale(28);

        /// <summary>Moves the rows, with the same one chosen.</summary>
        public void Scroll(int by)
        {
            place.First = ListScroll.Scroll(place.First, by, rows, count);
            NativeMethods.InvalidateRect(Owner._hwnd, IntPtr.Zero, false);
        }

        public override void Paint(IntPtr dc)
        {
            Palette colors = Owner._palette;
            Framed(dc, Bounds.Left, Bounds.Top, Bounds.Right, Bounds.Bottom, Owner.Scale(6), Owner.Scale(1), colors.Dim, colors.Background);

            // The mark of a long list takes a little from the end of its rows.
            (int Offset, int Height)? mark = ListScroll.Thumb(RowHeight * rows, Owner.Scale(24), place.First, rows, count);
            int right = Bounds.Right - (mark is null ? 0 : Owner.Scale(6));
            int textRight = right - Owner.Scale(12);

            int width = Bounds.Right - Bounds.Left - Owner.Scale(16);
            int top = Bounds.Top;

            NativeMethods.SelectObject(dc, Owner._fontSmall);
            SetColor(dc, Owner._palette.Dim);
            int x = Bounds.Left + Owner.Scale(12);
            foreach ((string header, double share) in columns)
            {
                int columnWidth = (int)(width * share);
                DrawText(dc, header, x, top, Math.Min(x + columnWidth - Owner.Scale(8), textRight), top + RowHeight);
                x += columnWidth;
            }

            Fill(dc, Bounds.Left + Owner.Scale(6), top + RowHeight, Bounds.Right - Owner.Scale(6), top + RowHeight + Owner.Scale(1), Owner._brushBorder);
            top += RowHeight + Owner.Scale(2);

            if (mark is (int offset, int height))
            {
                int markRight = Bounds.Right - Owner.Scale(4);
                FillRoundedBox(dc, markRight - Owner.Scale(3), top + offset, markRight, top + offset + height, Owner.Scale(2), colors.Placeholder);
            }

            NativeMethods.SelectObject(dc, Owner._fontBody);

            for (int row = place.First; row < Math.Min(count, place.First + rows); row++, top += RowHeight)
            {
                bool chosen = row == place.Chosen;
                Touch touch = TouchOf(row);

                if (chosen || touch != Touch.None)
                {
                    int ground = colors.Shaded(chosen ? colors.Selection : colors.Background, touch);
                    FillRoundedBox(dc, Bounds.Left + Owner.Scale(4), top, right - Owner.Scale(4), top + RowHeight, Owner.Scale(4), ground);
                }

                if (chosen)
                {
                    UiNative.FillRounded(dc, Bounds.Left + Owner.Scale(6), top + Owner.Scale(8), Bounds.Left + Owner.Scale(9), top + RowHeight - Owner.Scale(8), Owner.Scale(1), Owner._brushAccent);
                }

                x = Bounds.Left + Owner.Scale(12);
                for (int column = 0; column < columns.Length; column++)
                {
                    int columnWidth = (int)(width * columns[column].Share);
                    SetColor(dc, column == 0 || touch != Touch.None ? colors.Ink : colors.Dim);
                    DrawText(dc, cell(row, column), x, top, Math.Min(x + columnWidth - Owner.Scale(8), textRight), top + RowHeight);
                    x += columnWidth;
                }
            }

            if (count == 0)
            {
                SetColor(dc, colors.Dim);
                DrawText(dc, IfEmpty, Bounds.Left + Owner.Scale(12), top, Bounds.Right, top + RowHeight);
            }
        }

        public override int PartAt(int x, int y)
        {
            int offset = y - Bounds.Top - RowHeight - Owner.Scale(2);
            int row = place.First + (offset / RowHeight);
            return offset >= 0 && offset / RowHeight < rows && row < count ? row : -1;
        }

        public override void Click(int part)
        {
            if (part >= 0 && part != place.Chosen)
            {
                place.Chosen = part;
                Owner.BuildPage();
            }
        }

        public override bool Lead(int key, bool isShifted)
        {
            if (key is NativeMethods.VkLeft or NativeMethods.VkRight || Led(key, place.Chosen, count, rows) is not int row)
            {
                return false;
            }

            if (count > 0)
            {
                place.First = ListScroll.Reveal(place.First, row, rows);
                Click(row);
            }

            return true;
        }

        public override (NativeMethods.Rect Area, int Radius)? FocusLine() => (Bounds, Owner.Scale(6));
    }

    /// <summary>The panel behind a run of check, radio and text rows.</summary>
    private sealed partial class Group(SettingsWindow owner) : Control(owner)
    {
        public List<int> Dividers { get; } = [];

        public override bool Enabled => false;

        public override void Paint(IntPtr dc)
        {
            int radius = Owner.Scale(8);
            int edge = Owner.Scale(1);
            UiNative.FillRounded(dc, Bounds.Left, Bounds.Top, Bounds.Right, Bounds.Bottom, radius, Owner._brushBorder);
            UiNative.FillRounded(dc, Bounds.Left + edge, Bounds.Top + edge, Bounds.Right - edge, Bounds.Bottom - edge, radius - edge, Owner._brushRaised);

            foreach (int y in Dividers)
            {
                Fill(dc, Bounds.Left + edge, y, Bounds.Right - edge, y + edge, Owner._brushBorder);
            }
        }
    }

    /// <summary>The label and the rounded frame drawn behind a native text box.</summary>
    private sealed partial class TextFrame(SettingsWindow owner, string label, int boxLeft, int boxTop) : Control(owner)
    {
        /// <summary>The edit control drawn inside the box; its focus lights the ring.</summary>
        public IntPtr Edit { get; set; }

        /// <summary>A box of several lines has its label above it.</summary>
        public bool HasLines => boxTop > Bounds.Top;

        public override bool Enabled => false;

        public override bool IsStop => true;

        /// <summary>None, as the box draws one of its own.</summary>
        public override (NativeMethods.Rect Area, int Radius)? FocusLine() => null;

        public override void Paint(IntPtr dc)
        {
            NativeMethods.SelectObject(dc, Owner._fontBody);
            SetColor(dc, Owner._palette.Ink);
            if (HasLines)
            {
                DrawText(dc, label, Bounds.Left, Bounds.Top, Bounds.Right, boxTop);
            }
            else
            {
                DrawText(dc, label, Bounds.Left, Bounds.Top, boxLeft - Owner.Scale(12), Bounds.Bottom);
            }

            int boxTopEdge = boxTop + Owner.Scale(2);
            int boxBottom = Bounds.Bottom - Owner.Scale(2);

            // The field with the keyboard gets a 2 px accent ring, the only
            // sign of focus a native edit gives here otherwise is its caret.
            if (Edit != IntPtr.Zero && Edit == Owner._focusedEdit)
            {
                Framed(dc, boxLeft, boxTopEdge, Bounds.Right, boxBottom, Owner.Scale(6), Owner.Scale(2), Owner._palette.Accent, Owner._palette.Background);
                return;
            }

            Owner.Boxed(dc, boxLeft, boxTopEdge, Bounds.Right, boxBottom, Touch.None);
        }
    }

    /// <summary>Places controls top to bottom down the content column.</summary>
    private sealed class Layout(SettingsWindow owner, int left, int top, int right)
    {
        private int _y = top;

        // Field rows sit in panels, so the field column moves in by the panel
        // inset. The longest label just fits, also at 125%.
        private int FieldLeft => left + Inset + owner.Scale(236);

        private int Row => owner.Scale(34);

        private int Gap => owner.Scale(6);

        public void Title(string text)
        {
            EndGroup();
            Add(new Label(owner, text, LabelStyle.Title), owner.Scale(34));
            _y += owner.Scale(4);
        }

        public void Section(string text)
        {
            EndGroup();
            _y += owner.Scale(10);
            Add(new Label(owner, text, LabelStyle.Section), owner.Scale(24));
        }

        public void Note(string text)
        {
            EndGroup();
            int height = owner.MeasureNote(text, right - left) + owner.Scale(2);
            Add(new Label(owner, text, LabelStyle.Note), height);
        }

        // Consecutive check, radio and text rows share one bordered panel, one
        // row each with a hairline between, so related settings read as a set.
        private Group? _group;
        private int _groupTop;

        private int Inset => owner.Scale(16);

        // No taller than a Row plus the Gap the rows had before panels, so pages
        // do not grow into the footer.
        private int GroupRow => owner.Scale(38);

        /// <summary>Starts a panel, or a new row in the open one; returns the row's top.</summary>
        private int GroupRowTop()
        {
            if (_group is null)
            {
                _group = new Group(owner);
                owner._controls.Add(_group);
                _groupTop = _y;
            }
            else
            {
                _group.Dividers.Add(_y);
            }

            int rowTop = _y;
            _y += GroupRow;
            return rowTop;
        }

        /// <summary>Closes the open panel, if any. Every non-row control calls this first.</summary>
        public void EndGroup()
        {
            if (_group is null)
            {
                return;
            }

            _group.Bounds = SettingsWindow.Rect(left, _groupTop, right, _y);
            _group = null;
            _y += Gap;
        }

        public void Check(string text, Func<bool> get, Action<bool> set) =>
            AddRow(new Check(owner, text, get, set, radio: false));

        public void Radio(string text, Func<bool> get, Action select) =>
            AddRow(new Check(owner, text, get, _ => select(), radio: true));

        private void AddRow(Control control)
        {
            int rowTop = GroupRowTop();
            control.Bounds = SettingsWindow.Rect(left + Inset, rowTop, right - Inset, rowTop + GroupRow);
            owner._controls.Add(control);
        }

        public void Swatches(Func<string> get, Action<string> set)
        {
            EndGroup();
            Add(new Swatches(owner, get, set), owner.Scale(44));
        }

        public void Choice(string label, string[] options, Func<int> get, Action<int> set) =>
            AddFieldRow(new Choice(owner, label, options, get, set, FieldLeft));

        public void Hotkey(string label, Func<string> get, Action<string> set) =>
            AddFieldRow(new HotkeyField(owner, label, get, set, FieldLeft));

        /// <summary>A Row-tall control centred in a panel row, lined up with the text fields.</summary>
        private void AddFieldRow(Control control)
        {
            int rowTop = GroupRowTop();
            int top = rowTop + ((GroupRow - Row) / 2);
            control.Bounds = SettingsWindow.Rect(left + Inset, top, right - Inset, top + Row);
            owner._controls.Add(control);
        }

        public void Button(string text, Action click)
        {
            EndGroup();
            int width = owner.Scale(Math.Max(120, (text.Length * 8) + 32));
            owner._controls.Add(new Button(owner, text, click, primary: false)
            {
                Bounds = SettingsWindow.Rect(left, _y, left + width, _y + owner.Scale(30)),
            });
            _y += owner.Scale(30) + Gap + owner.Scale(2);
        }

        public void Text(string label, Func<string> get, Action<string> set)
        {
            // The field is a Row tall, centred in the panel row.
            int rowTop = GroupRowTop();
            int top = rowTop + ((GroupRow - Row) / 2);
            var frame = new TextFrame(owner, label, FieldLeft, top) { Bounds = SettingsWindow.Rect(left + Inset, top, right - Inset, top + Row) };
            owner._controls.Add(frame);

            int pad = owner.Scale(10);
            int textHeight = owner.Scale(20);
            int textTop = top + ((Row - textHeight) / 2);
            frame.Edit = owner.CreateEdit(SettingsWindow.Rect(FieldLeft + pad, textTop, right - Inset - pad, textTop + textHeight), get(), multiline: false, set);
        }

        /// <summary>Two short text boxes on one line.</summary>
        public void TextPair((string Label, Func<string> Get, Action<string> Set) first, (string Label, Func<string> Get, Action<string> Set) second)
        {
            // A panel row like the single fields, so the boxes line up with them.
            int rowTop = GroupRowTop();
            int top = rowTop + ((GroupRow - Row) / 2);
            int l = left + Inset;
            int r = right - Inset;
            int middle = (l + r) / 2;
            int labelWidth = owner.Scale(76);
            int pad = owner.Scale(10);
            int textHeight = owner.Scale(20);
            int textTop = top + ((Row - textHeight) / 2);

            var firstFrame = new TextFrame(owner, first.Label, l + labelWidth, top) { Bounds = SettingsWindow.Rect(l, top, middle - owner.Scale(10), top + Row) };
            owner._controls.Add(firstFrame);
            firstFrame.Edit = owner.CreateEdit(SettingsWindow.Rect(l + labelWidth + pad, textTop, middle - owner.Scale(10) - pad, textTop + textHeight), first.Get(), multiline: false, first.Set);

            var secondFrame = new TextFrame(owner, second.Label, middle + owner.Scale(10) + labelWidth, top) { Bounds = SettingsWindow.Rect(middle + owner.Scale(10), top, r, top + Row) };
            owner._controls.Add(secondFrame);
            secondFrame.Edit = owner.CreateEdit(SettingsWindow.Rect(middle + owner.Scale(10) + labelWidth + pad, textTop, r - pad, textTop + textHeight), second.Get(), multiline: false, second.Set);
        }

        public void MultilineText(string label, Func<string> get, Action<string> set, int lines)
        {
            EndGroup();
            int labelHeight = owner.Scale(26);
            int boxHeight = (lines * owner.Scale(18)) + owner.Scale(16);
            var frame = new TextFrame(owner, label, left, _y + labelHeight) { Bounds = SettingsWindow.Rect(left, _y, right, _y + labelHeight + boxHeight) };
            owner._controls.Add(frame);

            frame.Edit = owner.CreateEdit(
                SettingsWindow.Rect(left + owner.Scale(10), _y + labelHeight + owner.Scale(8), right - owner.Scale(4), _y + labelHeight + boxHeight - owner.Scale(8)),
                get(),
                multiline: true,
                set);
            _y += labelHeight + boxHeight + Gap;
        }

        public void List((string Header, double Share)[] columns, int count, Func<int, int, string> cell, Place place, int rows)
        {
            EndGroup();
            int height = (owner.Scale(28) * (rows + 1)) + owner.Scale(8);
            Add(new ListTable(owner, columns, count, cell, place, rows), height);
        }

        /// <summary>The buttons that change a list, and move its entries where the order means something.</summary>
        public void ListButtons<T>(List<T> items, Place place, int rows, Func<T> sample, bool hasOrder, Action store)
        {
            int at = place.Chosen;

            EndGroup();
            int x = left;
            int width = owner.Scale(92);
            int height = owner.Scale(28);

            // Each says which entry is chosen afterwards.
            void Put(string text, bool isEnabled, Func<int> change)
            {
                owner._controls.Add(new Button(
                    owner,
                    text,
                    () =>
                    {
                        place.Chosen = change();
                        place.Reveal(rows, items.Count);
                        store();
                        owner.BuildPage();
                    },
                    primary: false)
                {
                    Bounds = SettingsWindow.Rect(x, _y, x + width, _y + height),
                    IsEnabled = isEnabled,
                });
                x += width + owner.Scale(6);
            }

            int Move(int to)
            {
                (items[at], items[to]) = (items[to], items[at]);
                return to;
            }

            Put("Add", true, () =>
            {
                items.Add(sample());
                return items.Count - 1;
            });
            Put("Remove", at >= 0, () =>
            {
                items.RemoveAt(at);
                return at;
            });

            // Without an entry to move, there are no buttons for it.
            if (hasOrder && items.Count > 1)
            {
                Put("Move up", at > 0, () => Move(at - 1));
                Put("Move down", at + 1 < items.Count, () => Move(at + 1));
            }

            _y += height + Gap + owner.Scale(4);
        }

        /// <summary>A control of its own height across the column.</summary>
        public void Custom(Control control, int height)
        {
            EndGroup();
            Add(control, height);
        }

        /// <summary>A strip of the column for controls the page places itself.</summary>
        public (int Left, int Top, int Right) Reserve(int height)
        {
            EndGroup();
            int stripTop = _y;
            _y += height + Gap;
            return (left, stripTop, right);
        }

        private void Add(Control control, int height)
        {
            control.Bounds = SettingsWindow.Rect(left, _y, right, _y + height);
            owner._controls.Add(control);
            _y += height + Gap;
        }
    }

    // ------------------------------------------------------------------
    // Native

    private const int WsCaption = 0x00C00000;
    private const int WsSysMenu = 0x00080000;
    private const int WsMinimizeBox = 0x00020000;
    private const int WsClipChildren = 0x02000000;
    private const int WsChild = 0x40000000;
    private const int WsVisible = 0x10000000;
    private const int WsTabStop = 0x00010000;
    private const int WsVScroll = 0x00200000;
    private const int WsExAppWindow = 0x00040000;
    private const int EsMultiline = 0x0004;
    private const int EsAutoVScroll = 0x0040;
    private const int EsAutoHScroll = 0x0080;
    private const int EsWantReturn = 0x1000;
    private const int SwMinimize = 6;
    private const int SwRestore = 9;
    private const int SwpFrameChanged = 0x0020;
    private const uint DtWordBreak = 0x0010;
    private const uint DtCalcRect = 0x0400;

    [StructLayout(LayoutKind.Sequential)]
    private struct ProcessMemoryCounters
    {
        public uint Size;
        public uint PageFaultCount;
        public nuint PeakWorkingSetSize;
        public nuint WorkingSetSize;
        public nuint QuotaPeakPagedPoolUsage;
        public nuint QuotaPagedPoolUsage;
        public nuint QuotaPeakNonPagedPoolUsage;
        public nuint QuotaNonPagedPoolUsage;
        public nuint PagefileUsage;
        public nuint PeakPagefileUsage;
        public nuint PrivateUsage;
    }

    [DllImport("psapi.dll")]
    private static extern bool GetProcessMemoryInfo(IntPtr process, ProcessMemoryCounters* counters, uint size);

    [DllImport("kernel32.dll")]
    private static extern IntPtr GetCurrentProcess();

    [DllImport("uxtheme.dll", CharSet = CharSet.Unicode)]
    private static extern int SetWindowTheme(IntPtr hwnd, string? subAppName, string? subIdList);

    [DllImport("gdi32.dll")]
    private static extern int SetTextColor(IntPtr dc, int color);

    [DllImport("gdi32.dll")]
    private static extern int SetBkColor(IntPtr dc, int color);

    [DllImport("user32.dll")]
    private static extern bool ScreenToClient(IntPtr hwnd, ref NativeMethods.Point point);

    [DllImport("user32.dll")]
    private static extern bool ClientToScreen(IntPtr hwnd, ref NativeMethods.Point point);

    [DllImport("user32.dll")]
    private static extern short GetKeyState(int key);

    [DllImport("user32.dll")]
    private static extern IntPtr GetDC(IntPtr hwnd);

    [DllImport("user32.dll")]
    private static extern int ReleaseDC(IntPtr hwnd, IntPtr dc);

    [DllImport("user32.dll")]
    private static extern int GetWindowTextLengthW(IntPtr hwnd);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetWindowTextW(IntPtr hwnd, char* buffer, int capacity);
}
