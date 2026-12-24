using Glide.App.Win32;
using Glide.Core.Settings;
using Glide.Core.Ui;

namespace Glide.App.Ui;

/// <summary>
/// The Window page's own controls: tabs for the three windows, a picture of
/// the window on a mock screen, Explorer window or Open dialog that is
/// dragged and resized to place it, and align buttons. Plain GDI fills,
/// painted only while Options is open.
/// </summary>
internal sealed unsafe partial class SettingsWindow
{
    private const int IdcSizeWe = 32644;
    private const int IdcSizeNs = 32645;
    private const int IdcSizeAll = 32646;
    private const uint WmSetCursor = 0x0020;
    private const uint WmCaptureChanged = 0x0215;

    // The picture being dragged, between button down and up.
    private LayoutPreview? _dragged;

    private enum AlignGlyph
    {
        Left,
        Center,
        Right,
        Top,
        Middle,
        Bottom,
    }

    private void OnPress(int x, int y)
    {
        Target? target = TargetAt(x, y);
        _dragged = target?.Control is LayoutPreview preview && preview.Press(x, y) ? preview : null;
        _pressed = _dragged is null ? target : null;
        _hover = target;
        _recording = null;
        _showsFocus = false;
        ForgetRefusal();

        if (target is Target { Button: TitleButton.None } clicked)
        {
            FocusClicked(clicked.Control);
        }

        // Takes the keyboard away from a text box.
        NativeMethods.SetFocus(_hwnd);
        NativeMethods.SetCapture(_hwnd);
        NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
    }

    private bool OnDrag(int x, int y)
    {
        if (_dragged is null)
        {
            return false;
        }

        _dragged.Drag(x, y);
        NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
        return true;
    }

    private void OnRelease(int x, int y)
    {
        Target? pressed = _pressed;
        LetGo();
        NativeMethods.ReleaseCapture();

        if (pressed is Target target && target == TargetAt(x, y))
        {
            OnClick(target);
        }

        // The click may have closed the window, or put something else under the
        // pointer.
        if (_hwnd != IntPtr.Zero)
        {
            _hover = TargetAt(x, y);
            NativeMethods.InvalidateRect(_hwnd, IntPtr.Zero, false);
        }
    }

    private void LetGo()
    {
        _dragged?.Release();
        _dragged = null;
        _pressed = null;
    }

    /// <summary>The resize and move pointers over the picture's window.</summary>
    private bool OnSetCursor()
    {
        NativeMethods.GetCursorPos(out NativeMethods.Point point);
        ScreenToClient(_hwnd, ref point);

        LayoutPreview? preview = _dragged ?? ControlAt(point.X, point.Y) as LayoutPreview;
        int cursor = preview?.CursorAt(point.X, point.Y) ?? 0;
        if (cursor == 0)
        {
            return false;
        }

        SetCursor(NativeMethods.LoadCursorW(IntPtr.Zero, cursor));
        return true;
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern IntPtr SetCursor(IntPtr cursor);

    private static void FillBox(IntPtr dc, int left, int top, int right, int bottom, int rgb)
    {
        IntPtr brush = Brush(rgb);
        Fill(dc, left, top, right, bottom, brush);
        NativeMethods.DeleteObject(brush);
    }

    private static void FillRoundedBox(IntPtr dc, int left, int top, int right, int bottom, int radius, int rgb)
    {
        IntPtr brush = Brush(rgb);
        UiNative.FillRounded(dc, left, top, right, bottom, radius, brush);
        NativeMethods.DeleteObject(brush);
    }

    /// <summary>Equal segments, the chosen one raised: a tab strip.</summary>
    private sealed partial class Segments(SettingsWindow owner, string[] labels, Func<int> get, Action<int> set) : Control(owner)
    {
        private int Pad => Owner.Scale(3);

        private int SegmentWidth => (Bounds.Width - (2 * Pad)) / labels.Length;

        private NativeMethods.Rect Area(int number)
        {
            int left = Bounds.Left + Pad + (number * SegmentWidth);
            return Rect(left, Bounds.Top + Pad, left + SegmentWidth, Bounds.Bottom - Pad);
        }

        /// <summary>What marks the chosen one.</summary>
        private NativeMethods.Rect Marker()
        {
            NativeMethods.Rect place = Area(get());
            int left = Owner.MarkerAt(Owner._tabSlide, place.Left);
            return Rect(left, place.Top, left + place.Width, place.Bottom);
        }

        public override void Paint(IntPtr dc)
        {
            Palette palette = Owner._palette;
            Framed(dc, Bounds.Left, Bounds.Top, Bounds.Right, Bounds.Bottom, Owner.Scale(8), Owner.Scale(1), palette.Border, palette.Background);

            void Lit(NativeMethods.Rect area, int ground, Touch touch) =>
                FillRoundedBox(dc, area.Left, area.Top, area.Right, area.Bottom, Owner.Scale(6), palette.Shaded(ground, touch));

            NativeMethods.Rect marker = Marker();

            // At rest the marker covers all of its segment.
            for (int i = 0; i < labels.Length; i++)
            {
                if (TouchOf(i) != Touch.None && Area(i).Left != marker.Left)
                {
                    Lit(Area(i), palette.Background, TouchOf(i));
                }
            }

            Lit(marker, palette.Raised, TouchOf(get()));

            for (int i = 0; i < labels.Length; i++)
            {
                NativeMethods.Rect area = Area(i);
                double share = TouchOf(i) != Touch.None ? 1 : Motion.Cover(marker.Left, area.Left, area.Width);
                NativeMethods.SelectObject(dc, i == get() ? Owner._fontSection : Owner._fontBody);
                SetColor(dc, AccentPresets.Mix(palette.Ink, palette.Dim, share));
                DrawCentered(dc, labels[i], area.Left, area.Top, area.Right, area.Bottom);
            }
        }

        public override int PartAt(int x, int y) =>
            Math.Clamp((x - Bounds.Left - Pad) / Math.Max(1, SegmentWidth), 0, labels.Length - 1);

        public override void Click(int part)
        {
            if (part >= 0 && part != get())
            {
                NativeMethods.Rect marker = Marker();
                set(part);
                Owner.SlideTab(marker);
            }
        }

        public override bool Lead(int key, bool isShifted)
        {
            if (Led(key, get(), labels.Length) is not int to)
            {
                return false;
            }

            Click(to);
            return true;
        }

        public override (NativeMethods.Rect Area, int Radius)? FocusLine() => (Bounds, Owner.Scale(8));
    }

    /// <summary>A square button with an alignment icon, lit while the window sits that way.</summary>
    private sealed partial class AlignButton(SettingsWindow owner, AlignGlyph glyph, Func<bool> active, Action click) : Control(owner)
    {
        public override void Paint(IntPtr dc)
        {
            bool on = active();
            int ground = Owner._palette.Shaded(on ? Owner._palette.AccentSoft : Owner._palette.Raised, TouchOf());
            FillRoundedBox(dc, Bounds.Left, Bounds.Top, Bounds.Right, Bounds.Bottom, Owner.Scale(5), ground);

            // A 16-unit icon: the edge as a thin line, two bars against it.
            int unit = Math.Max(1, Owner.Scale(16)) ;
            int left = Bounds.Left + ((Bounds.Width - unit) / 2);
            int top = Bounds.Top + ((Bounds.Height - unit) / 2);
            int line = on ? Owner._palette.Accent : Owner._palette.Dim;
            int bars = on ? Owner._palette.Accent : Owner._palette.Ink;

            void Part(int x1, int y1, int x2, int y2, int rgb) =>
                FillBox(dc, left + (x1 * unit / 16), top + (y1 * unit / 16), left + (x2 * unit / 16), top + (y2 * unit / 16), rgb);

            switch (glyph)
            {
                case AlignGlyph.Left:
                    Part(0, 0, 2, 16, line);
                    Part(3, 3, 14, 7, bars);
                    Part(3, 9, 10, 13, bars);
                    break;
                case AlignGlyph.Center:
                    Part(7, 0, 9, 16, line);
                    Part(2, 3, 14, 7, bars);
                    Part(4, 9, 12, 13, bars);
                    break;
                case AlignGlyph.Right:
                    Part(14, 0, 16, 16, line);
                    Part(2, 3, 13, 7, bars);
                    Part(6, 9, 13, 13, bars);
                    break;
                case AlignGlyph.Top:
                    Part(0, 0, 16, 2, line);
                    Part(3, 3, 7, 14, bars);
                    Part(9, 3, 13, 10, bars);
                    break;
                case AlignGlyph.Middle:
                    Part(0, 7, 16, 9, line);
                    Part(3, 2, 7, 14, bars);
                    Part(9, 4, 13, 12, bars);
                    break;
                case AlignGlyph.Bottom:
                    Part(0, 14, 16, 16, line);
                    Part(3, 2, 7, 13, bars);
                    Part(9, 6, 13, 13, bars);
                    break;
            }
        }

        public override void Click(int part) => click();

        public override bool SharesStopWith(Control other) => other is AlignButton;

        public override bool TakesEnter => true;

        public override bool Lead(int key, bool isShifted) => Owner.LeadInGroup(key);

        /// <summary>At its edge, as there is no room between these.</summary>
        public override (NativeMethods.Rect Area, int Radius)? FocusLine() => (Bounds, Owner.Scale(5));
    }

    /// <summary>A button that stays lit while its setting is on.</summary>
    private sealed partial class Toggle(SettingsWindow owner, string text, Func<bool> on, Action flip) : Control(owner)
    {
        public override void Paint(IntPtr dc)
        {
            bool lit = on();
            Palette colors = Owner._palette;
            Touch touch = TouchOf();

            if (lit)
            {
                Framed(dc, Bounds.Left, Bounds.Top, Bounds.Right, Bounds.Bottom, Owner.Scale(5), Owner.Scale(1), colors.Accent, colors.Shaded(colors.AccentSoft, touch));
            }
            else
            {
                FillRoundedBox(dc, Bounds.Left, Bounds.Top, Bounds.Right, Bounds.Bottom, Owner.Scale(5), colors.Shaded(colors.Raised, touch));
            }

            NativeMethods.SelectObject(dc, Owner._fontBody);
            SetColor(dc, lit && touch == Touch.None ? colors.Accent : colors.Ink);
            DrawCentered(dc, text, Bounds.Left, Bounds.Top, Bounds.Right, Bounds.Bottom);
        }

        public override void Click(int part) => flip();

        public override bool TakesEnter => true;
    }

    /// <summary>A line of small text, right-aligned, read again at every paint.</summary>
    private sealed partial class Readout(SettingsWindow owner, Func<string> text) : Control(owner)
    {
        public override bool Enabled => false;

        public override void Paint(IntPtr dc)
        {
            string value = text();
            NativeMethods.SelectObject(dc, Owner._fontSmall);
            SetColor(dc, Owner._palette.Dim);
            var rect = Bounds;
            NativeMethods.DrawTextW(dc, value, value.Length, ref rect, NativeMethods.DtRight | NativeMethods.DtVCenter | NativeMethods.DtSingleLine | NativeMethods.DtNoPrefix | NativeMethods.DtEndEllipsis);
        }
    }

    /// <summary>
    /// The chosen window drawn where its settings put it, on a mock of what
    /// it opens over. It is placed with the same arithmetic the windows use,
    /// in pixels at 100% scaling, then shrunk to fit the picture. Dragging
    /// it sets a custom spot; its side handles set the width and the handle
    /// at the end of its list the rows.
    /// </summary>
    private sealed partial class LayoutPreview(SettingsWindow owner) : Control(owner)
    {
        private enum Grip
        {
            None,
            Move,
            Left,
            Right,
            Rows,
        }

        private readonly record struct Scene(
            Box Area,
            Box Window,
            Box Room,
            Box Bar,
            bool InputAtBottom,
            bool Below,
            int Header,
            int Fixed,
            int RowHeight,
            int Rows,
            double Scale,
            double OriginX,
            double OriginY);

        // Explorer and the dialog as drawn, in pixels at 100% scaling.
        private static readonly Box Explorer = new(0, 0, 1100, 700);
        private static readonly Box Dialog = new(0, 0, 860, 520);

        private const int Guide = 0xF472B6;

        private Grip _grip;
        private int _grabX;
        private int _grabY;

        private WindowPlacement Placement => Owner.TabPlacement;

        private WindowKind Kind => Owner._windowTab;

        private static Box BarRoom(Box window) => window.Inset(14, 130, 14, 32);

        // A dialog's name box and buttons run along its bottom; the bar stays above them.
        private static Box DialogRoom(Box dialog) => BarRoom(dialog) with { Bottom = dialog.Bottom - 88 };

        private static int Limit(WindowPlacement placement, int rows) =>
            placement.Rows > 0 ? Math.Min(rows, placement.Rows) : rows;

        private Scene Build()
        {
            WindowPlacement p = Placement;
            Box area;
            Box window;
            Box room;
            Box bar;
            bool atBottom = false;
            bool below = false;
            int header;
            int fixedHeight;
            int rowHeight;
            int rows;

            switch (Kind)
            {
                case WindowKind.ExplorerBar:
                    area = window = Explorer;
                    room = BarRoom(window);
                    header = 38;
                    rowHeight = 30;
                    fixedHeight = 38 + 8 + 1;
                    rows = Limit(p, WindowGeometry.FitRows(room.Height, fixedHeight, rowHeight, 3, 9));
                    bar = WindowGeometry.Inside(room, p, Math.Min(p.Width > 0 ? p.Width : 440, room.Width), fixedHeight + (rows * rowHeight));
                    atBottom = WindowGeometry.InputAtBottom(p);
                    break;

                case WindowKind.DialogBar:
                    window = Dialog;
                    header = 38;
                    rowHeight = 30;
                    fixedHeight = 38 + 8 + 1;

                    // Tall enough for a full bar under the dialog, so the
                    // picture does not jump between under and inside.
                    area = new Box(0, 0, Dialog.Width, Dialog.Bottom + 2 + fixedHeight + (9 * rowHeight));

                    if (!p.Inside)
                    {
                        room = window;
                        rows = Limit(p, 9);
                        bar = WindowGeometry.Below(window, p, Math.Min(p.Width > 0 ? p.Width : 480, window.Width), fixedHeight + (rows * rowHeight), 2);
                        below = true;
                    }
                    else
                    {
                        room = DialogRoom(window);
                        rows = Limit(p, WindowGeometry.FitRows(room.Height, fixedHeight, rowHeight, 3, 9));
                        bar = WindowGeometry.Inside(room, p, Math.Min(p.Width > 0 ? p.Width : 344, room.Width), fixedHeight + (rows * rowHeight));
                        atBottom = WindowGeometry.InputAtBottom(p);
                    }

                    break;

                default:
                    area = window = room = Owner.LogicalWorkArea();
                    header = 54;
                    rowHeight = 50;
                    fixedHeight = 54 + 12 + 1 + 34;
                    rows = WindowGeometry.FitRows(area.Height, fixedHeight, rowHeight, 1, Math.Clamp(Owner._draft.MaxResults, 1, 9));
                    int width = Math.Min(p.Width > 0 ? p.Width : WindowLayoutSettings.DefaultLauncherWidth, area.Width - 40);
                    bar = WindowGeometry.Launcher(area, p, width, fixedHeight + (rows * rowHeight));
                    break;
            }

            int pad = Owner.Scale(14);
            double scale = Math.Min((Bounds.Width - (2 * pad)) / (double)area.Width, (Bounds.Height - (2 * pad)) / (double)area.Height);
            double originX = Bounds.Left + ((Bounds.Width - (area.Width * scale)) / 2);
            double originY = Bounds.Top + ((Bounds.Height - (area.Height * scale)) / 2);

            return new Scene(area, window, room, bar, atBottom, below, header, fixedHeight, rowHeight, rows, scale, originX, originY);
        }

        private static int MapX(Scene s, double x) => (int)Math.Round(s.OriginX + (x * s.Scale));

        private static int MapY(Scene s, double y) => (int)Math.Round(s.OriginY + (y * s.Scale));

        private static NativeMethods.Rect Map(Scene s, Box box) =>
            SettingsWindow.Rect(MapX(s, box.Left), MapY(s, box.Top), MapX(s, box.Right), MapY(s, box.Bottom));

        /// <summary>Fills a box given in the window's own pixels at 100%, offset by the window's place.</summary>
        private static void Part(IntPtr dc, Scene s, Box within, int x1, int y1, int x2, int y2, int rgb) =>
            FillBox(dc, MapX(s, within.Left + x1), MapY(s, within.Top + y1), Math.Max(MapX(s, within.Left + x1) + 1, MapX(s, within.Left + x2)), Math.Max(MapY(s, within.Top + y1) + 1, MapY(s, within.Top + y2)), rgb);

        public override void Paint(IntPtr dc)
        {
            int edge = Owner.Scale(1);
            UiNative.FillRounded(dc, Bounds.Left, Bounds.Top, Bounds.Right, Bounds.Bottom, Owner.Scale(8), Owner._brushBorder);
            UiNative.FillRounded(dc, Bounds.Left + edge, Bounds.Top + edge, Bounds.Right - edge, Bounds.Bottom - edge, Owner.Scale(7), Owner._brushBackground);

            int saved = NativeMethods.SaveDC(dc);
            NativeMethods.IntersectClipRect(dc, Bounds.Left + edge, Bounds.Top + edge, Bounds.Right - edge, Bounds.Bottom - edge);

            Scene s = Build();
            switch (Kind)
            {
                case WindowKind.ExplorerBar:
                    PaintExplorer(dc, s);
                    break;
                case WindowKind.DialogBar:
                    PaintDialog(dc, s);
                    break;
                default:
                    PaintScreen(dc, s);
                    break;
            }

            if (_grip == Grip.Move)
            {
                PaintGuides(dc, s);
            }

            PaintBar(dc, s);
            PaintSizeChip(dc, s);

            NativeMethods.RestoreDC(dc, saved);
        }

        private void PaintScreen(IntPtr dc, Scene s)
        {
            Box a = s.Area;
            Part(dc, s, a, 0, 0, a.Width, a.Height, 0x1F2A3A);
            Part(dc, s, a, a.Width * 8 / 100, a.Height * 28 / 100, a.Width * 46 / 100, a.Height * 78 / 100, 0x2A3446);
            Part(dc, s, a, a.Width * 58 / 100, a.Height * 46 / 100, a.Width * 92 / 100, a.Height * 88 / 100, 0x2A3446);

            int taskbar = Math.Max(24, a.Height * 45 / 1000);
            Part(dc, s, a, 0, a.Height - taskbar, a.Width, a.Height, 0x202020);
            Part(dc, s, a, (a.Width / 2) - 90, a.Height - (taskbar * 2 / 3), (a.Width / 2) + 90, a.Height - (taskbar / 3), 0x4A4A55);
        }

        private (int Window, int Chrome, int Pane, int Line, int Field) MockColors() =>
            Owner._palette.IsDark
                ? (0x1C1C1C, 0x2B2B2B, 0x242424, 0x4A4A4A, 0x333333)
                : (0xFAFAFA, 0xE6EAF0, 0xF1F1F1, 0xC4C4C4, 0xE6E6E6);

        private static readonly int[] FileColors = [0xF2C14E, 0xF2C14E, 0x7FA7E8, 0x7FA7E8, 0xE57373, 0x7FA7E8, 0xF2C14E, 0x7FA7E8, 0x7FA7E8, 0xE57373, 0x7FA7E8, 0xF2C14E];

        private static readonly int[] LineLengths = [260, 200, 320, 240, 180, 290, 220, 300, 170, 250, 280, 210];

        private void PaintExplorer(IntPtr dc, Scene s)
        {
            (int window, int chrome, int pane, int line, int field) = MockColors();
            Box w = s.Window;
            int radius = Math.Max(2, (int)(8 * s.Scale));
            NativeMethods.Rect frame = Map(s, w);
            FillRoundedBox(dc, frame.Left, frame.Top, frame.Right, frame.Bottom, radius, window);

            Part(dc, s, w, 0, 0, w.Width, 44, chrome);
            Part(dc, s, w, 10, 10, 210, 44, window);
            Part(dc, s, w, 150, 54, 840, 82, field);
            Part(dc, s, w, 860, 54, w.Width - 16, 82, field);
            Part(dc, s, w, 0, 90, w.Width, 124, pane);
            Part(dc, s, w, 0, 124, 220, w.Height - 32, pane);

            for (int i = 0; i < 6; i++)
            {
                Part(dc, s, w, 24, 146 + (i * 32), 24 + 90 + ((i * 37) % 60), 156 + (i * 32), line);
            }

            for (int i = 0; i * 34 < 440; i++)
            {
                int y = 146 + (i * 34);
                Part(dc, s, w, 250, y, 270, y + 16, FileColors[i % FileColors.Length]);
                Part(dc, s, w, 284, y + 4, 284 + LineLengths[i % LineLengths.Length], y + 12, line);
            }

            Part(dc, s, w, 0, w.Height - 32, w.Width, w.Height, pane);
            Part(dc, s, w, 16, w.Height - 20, 90, w.Height - 12, line);
        }

        private void PaintDialog(IntPtr dc, Scene s)
        {
            (int window, int chrome, int pane, int line, int field) = MockColors();
            Box w = s.Window;
            int radius = Math.Max(2, (int)(8 * s.Scale));
            NativeMethods.Rect frame = Map(s, w);
            FillRoundedBox(dc, frame.Left, frame.Top, frame.Right, frame.Bottom, radius, window);

            Part(dc, s, w, 0, 0, w.Width, 36, chrome);
            Part(dc, s, w, 16, 46, 560, 72, field);
            Part(dc, s, w, 0, 84, 160, 410, pane);

            for (int i = 0; i * 30 < 290; i++)
            {
                int y = 100 + (i * 30);
                Part(dc, s, w, 180, y, 198, y + 14, FileColors[i % FileColors.Length]);
                Part(dc, s, w, 210, y + 3, 210 + LineLengths[i % LineLengths.Length], y + 11, line);
            }

            Part(dc, s, w, 200, 426, 290, 436, line);
            Part(dc, s, w, 300, 418, 840, 446, line);
            Part(dc, s, w, 301, 419, 839, 445, window);
            Part(dc, s, w, 580, 466, 700, 496, 0x2F6FDE);
            Part(dc, s, w, 716, 466, 840, 496, field);
        }

        private void PaintBar(IntPtr dc, Scene s)
        {
            NativeMethods.Rect bar = Map(s, s.Bar);
            int ring = Owner.Scale(2);
            int radius = Math.Max(2, (int)(8 * s.Scale) + ring);

            UiNative.FillRounded(dc, bar.Left - ring, bar.Top - ring, bar.Right + ring, bar.Bottom + ring, radius, Owner._brushAccent);
            UiNative.FillRounded(dc, bar.Left, bar.Top, bar.Right, bar.Bottom, Math.Max(2, radius - ring), Owner._brushBackground);

            // The search line, then the rows growing away from it.
            int header = (int)Math.Round(s.Header * s.Scale);
            int headerTop = s.InputAtBottom ? bar.Bottom - header : bar.Top;
            int glyph = Math.Max(4, header / 3);
            int glyphLeft = bar.Left + Math.Max(3, header / 3);
            int glyphTop = headerTop + ((header - glyph) / 2);
            UiNative.FillRounded(dc, glyphLeft, glyphTop, glyphLeft + glyph, glyphTop + glyph, glyph / 2, Owner._brushAccent);
            UiNative.FillRounded(dc, glyphLeft + 1, glyphTop + 1, glyphLeft + glyph - 1, glyphTop + glyph - 1, glyph / 2, Owner._brushBackground);
            int textLeft = glyphLeft + glyph + Math.Max(3, glyph / 2);
            int textHeight = Math.Max(2, header / 6);
            Fill(dc, textLeft, headerTop + ((header - textHeight) / 2), textLeft + Math.Max(8, bar.Width / 4), headerTop + ((header + textHeight) / 2), Owner._brushBorder);

            int divider = s.InputAtBottom ? headerTop - 1 : headerTop + header;
            Fill(dc, bar.Left + 1, divider, bar.Right - 1, divider + 1, Owner._brushBorder);

            double rowHeight = s.RowHeight * s.Scale;
            double listTop = s.InputAtBottom ? bar.Top + (4 * s.Scale) : headerTop + header + (6 * s.Scale);
            int lineHeight = Math.Max(2, (int)(rowHeight / 6));
            double[] shares = [0.55, 0.42, 0.62, 0.38, 0.5, 0.46, 0.58, 0.4, 0.52];

            for (int i = 0; i < s.Rows; i++)
            {
                int center = (int)Math.Round(listTop + ((i + 0.5) * rowHeight));
                int left = bar.Left + (int)Math.Round((s.Header == 54 ? 16 : 10) * s.Scale) + Math.Max(3, header / 3);
                int right = left + (int)(bar.Width * shares[i % shares.Length] * 0.8);
                Fill(dc, left, center - (lineHeight / 2), right, center - (lineHeight / 2) + lineHeight, Owner._brushDim);
            }

            // Side handles at the middle of the list, and the rows handle at its far end.
            int middle = s.InputAtBottom ? (bar.Top + headerTop) / 2 : (headerTop + header + bar.Bottom) / 2;
            Handle(dc, bar.Left, middle, vertical: true);
            Handle(dc, bar.Right, middle, vertical: true);
            Handle(dc, (bar.Left + bar.Right) / 2, s.InputAtBottom ? bar.Top : bar.Bottom, vertical: false);
        }

        private void Handle(IntPtr dc, int x, int y, bool vertical)
        {
            int half = vertical ? Owner.Scale(4) : Owner.Scale(6);
            int halfOther = vertical ? Owner.Scale(6) : Owner.Scale(4);
            int w = vertical ? half : halfOther;
            int h = vertical ? halfOther : half;
            int edge = Owner.Scale(2);
            UiNative.FillRounded(dc, x - w, y - h, x + w, y + h, Owner.Scale(3), Owner._brushAccent);
            FillRoundedBox(dc, x - w + edge, y - h + edge, x + w - edge, y + h - edge, Owner.Scale(2), 0xFFFFFF);
        }

        private void PaintGuides(IntPtr dc, Scene s)
        {
            WindowPlacement p = Placement;
            if (!p.Custom)
            {
                return;
            }

            Box room = s.Below ? s.Window : s.Room;
            int dash = Owner.Scale(4);
            int gap = Owner.Scale(3);
            int thickness = Owner.Scale(1);
            NativeMethods.Rect area = Map(s, s.Area);

            if (Math.Abs(p.X - 0.5) < 1e-6)
            {
                int x = MapX(s, room.Left + (room.Width / 2.0));
                for (int y = area.Top; y < area.Bottom; y += dash + gap)
                {
                    FillBox(dc, x, y, x + thickness, Math.Min(area.Bottom, y + dash), Guide);
                }
            }

            if (!s.Below && Math.Abs(p.Y - 0.5) < 1e-6)
            {
                int y = MapY(s, room.Top + (room.Height / 2.0));
                for (int x = area.Left; x < area.Right; x += dash + gap)
                {
                    FillBox(dc, x, y, Math.Min(area.Right, x + dash), y + thickness, Guide);
                }
            }
        }

        private void PaintSizeChip(IntPtr dc, Scene s)
        {
            string text = $"{s.Bar.Width} × {s.Rows} rows";
            NativeMethods.SelectObject(dc, Owner._fontSmall);
            if (!NativeMethods.GetTextExtentPoint32W(dc, text, text.Length, out NativeMethods.Size size))
            {
                return;
            }

            NativeMethods.Rect bar = Map(s, s.Bar);
            int width = size.Cx + Owner.Scale(12);
            int height = size.Cy + Owner.Scale(4);
            int left = Math.Clamp(((bar.Left + bar.Right) / 2) - (width / 2), Bounds.Left + Owner.Scale(4), Bounds.Right - width - Owner.Scale(4));

            // Off the list's far end, or inside the bar when there is no room there.
            int gap = Owner.Scale(8);
            int top = s.InputAtBottom ? bar.Top - gap - height : bar.Bottom + gap;
            if (top < Bounds.Top + Owner.Scale(2) || top + height > Bounds.Bottom - Owner.Scale(2))
            {
                top = s.InputAtBottom ? bar.Top + gap : bar.Bottom - gap - height;
            }

            UiNative.FillRounded(dc, left, top, left + width, top + height, Owner.Scale(4), Owner._brushAccent);
            SetColor(dc, Owner._palette.OnAccent);
            DrawCentered(dc, text, left, top, left + width, top + height);
        }

        // --------------------------------------------------------------
        // Pointer

        private Grip HitGrip(Scene s, int x, int y)
        {
            NativeMethods.Rect bar = Map(s, s.Bar);
            int grip = Owner.Scale(5);
            bool withinX = x >= bar.Left - grip && x <= bar.Right + grip;
            bool withinY = y >= bar.Top - grip && y <= bar.Bottom + grip;
            int rowsEdge = s.InputAtBottom ? bar.Top : bar.Bottom;

            if (withinX && Math.Abs(y - rowsEdge) <= grip)
            {
                return Grip.Rows;
            }

            if (withinY && Math.Abs(x - bar.Left) <= grip)
            {
                return Grip.Left;
            }

            if (withinY && Math.Abs(x - bar.Right) <= grip)
            {
                return Grip.Right;
            }

            return x >= bar.Left && x < bar.Right && y >= bar.Top && y < bar.Bottom ? Grip.Move : Grip.None;
        }

        public int CursorAt(int x, int y)
        {
            Grip grip = _grip != Grip.None ? _grip : HitGrip(Build(), x, y);
            return grip switch
            {
                Grip.Left or Grip.Right => IdcSizeWe,
                Grip.Rows => IdcSizeNs,
                Grip.Move => IdcSizeAll,
                _ => 0,
            };
        }

        public bool Press(int x, int y)
        {
            Scene s = Build();
            _grip = HitGrip(s, x, y);
            NativeMethods.Rect bar = Map(s, s.Bar);
            _grabX = x - bar.Left;
            _grabY = y - bar.Top;
            return _grip != Grip.None;
        }

        public void Release() => _grip = Grip.None;

        public void Drag(int x, int y)
        {
            Scene s = Build();
            WindowPlacement p = Placement;
            double pointerX = (x - s.OriginX) / s.Scale;
            double pointerY = (y - s.OriginY) / s.Scale;

            switch (_grip)
            {
                case Grip.Move:
                    if (Kind == WindowKind.DialogBar)
                    {
                        // Past the dialog's bottom edge the bar goes under it. A few
                        // pixels of slack either way, so a pointer resting on the edge
                        // does not flip it back and forth.
                        double slack = Owner.Scale(8) / s.Scale;
                        bool wantBelow = p.Inside ? pointerY > s.Window.Bottom + slack : pointerY > s.Window.Bottom - slack;
                        if (wantBelow != !p.Inside)
                        {
                            p.Inside = !wantBelow;
                            s = Build();
                        }
                    }

                    var moved = Box.At(
                        (int)Math.Round((x - _grabX - s.OriginX) / s.Scale),
                        (int)Math.Round((y - _grabY - s.OriginY) / s.Scale),
                        s.Bar.Width,
                        s.Bar.Height);
                    Box room = s.Below ? s.Window : s.Room;
                    (double fx, double fy) = WindowGeometry.Capture(room, moved);
                    p.Custom = true;
                    p.X = Snap(fx, room.Width - s.Bar.Width, s.Scale);
                    if (!s.Below)
                    {
                        p.Y = Snap(fy, room.Height - s.Bar.Height, s.Scale);
                    }

                    break;

                case Grip.Left:
                case Grip.Right:
                    Resize(s, p, pointerX);
                    break;

                case Grip.Rows:
                    double list = s.InputAtBottom ? s.Bar.Bottom - pointerY : pointerY - s.Bar.Top;
                    SetRows((int)Math.Round((list - s.Fixed) / s.RowHeight));
                    break;
            }
        }

        private void SetRows(int rows)
        {
            // The launcher's rows are MaxResults, which may be as few as one.
            if (Kind == WindowKind.Launcher)
            {
                Owner._draft.MaxResults = Math.Clamp(rows, 1, WindowLayoutSettings.MaxRows);
            }
            else
            {
                Placement.Rows = Math.Clamp(rows, WindowLayoutSettings.MinRows, WindowLayoutSettings.MaxRows);
            }
        }

        /// <summary>A side handle follows the pointer.</summary>
        private void Resize(Scene s, WindowPlacement p, double pointerX)
        {
            bool right = _grip == Grip.Right;
            double wanted = GrowsBothWays(p) ? 2 * Math.Abs(pointerX - (s.Bar.Left + (s.Bar.Width / 2.0)))
                : right ? pointerX - s.Bar.Left
                : s.Bar.Right - pointerX;
            Widen(s, p, right, wanted);
        }

        private bool GrowsBothWays(WindowPlacement p) =>
            p.Custom ? Math.Abs(p.X - 0.5) < 1e-9 : Kind == WindowKind.Launcher;

        /// <summary>
        /// Gives the window about this width. A centred window grows on both
        /// sides and stays centred; otherwise the opposite edge stays where it is
        /// and the spot is kept as the share that puts it there.
        /// </summary>
        private void Widen(Scene s, WindowPlacement p, bool right, double wanted)
        {
            Box room = s.Below ? s.Window : s.Room;
            bool centred = GrowsBothWays(p);

            (int min, int max) = Kind == WindowKind.Launcher
                ? (WindowLayoutSettings.MinLauncherWidth, Math.Min(WindowLayoutSettings.MaxWidth, s.Area.Width - 40))
                : (WindowLayoutSettings.MinBarWidth, Math.Min(WindowLayoutSettings.MaxWidth, room.Width));

            if (!centred)
            {
                // Room left on the side that grows, from the edge that stays.
                max = Math.Min(max, right ? room.Right - s.Bar.Left : s.Bar.Right - room.Left);
            }

            int width = Math.Clamp((int)Math.Round(wanted / 10.0) * 10, min, Math.Max(min, max));
            p.Width = width;

            if (centred)
            {
                return;
            }

            int left = right ? s.Bar.Left : s.Bar.Right - width;
            (double fx, double fy) = WindowGeometry.Capture(room, Box.At(left, s.Bar.Top, width, s.Bar.Height));
            if (!p.Custom && !s.Below)
            {
                // Glide's own spot becomes a custom one: keep its height on screen too.
                p.Y = fy;
            }

            p.Custom = true;
            p.X = fx;
        }

        /// <summary>Pulls a share within a few screen pixels of the edges or the middle onto them.</summary>
        private double Snap(double share, int span, double scale)
        {
            double reach = Owner.Scale(6) / Math.Max(0.0001, Math.Abs(span) * scale);
            foreach (double target in new[] { 0.0, 0.5, 1.0 })
            {
                if (Math.Abs(share - target) <= reach)
                {
                    return target;
                }
            }

            return share;
        }

        // --------------------------------------------------------------
        // Keyboard

        /// <summary>The arrows move the window, and with Shift they size it.</summary>
        public override bool Lead(int key, bool isShifted)
        {
            const int Step = 10;

            (int x, int y) = key switch
            {
                NativeMethods.VkLeft => (-1, 0),
                NativeMethods.VkRight => (1, 0),
                NativeMethods.VkUp => (0, -1),
                NativeMethods.VkDown => (0, 1),
                _ => (0, 0),
            };

            if ((x, y) == (0, 0))
            {
                return false;
            }

            if (!isShifted)
            {
                Nudge(x * Step, y * Step);
            }
            else if (x != 0)
            {
                // The side that is nearer to an edge stays where it is.
                Scene s = Build();
                Widen(s, Placement, Shares().X <= 0.5, s.Bar.Width + (x * Step));
            }
            else
            {
                // Where they do not all fit, there are fewer than were asked for.
                int shown = Build().Rows;
                int wanted = Kind == WindowKind.Launcher ? Owner._draft.MaxResults : Placement.Rows;
                SetRows((y > 0 ? Math.Max(shown, wanted) : shown) + y);
            }

            return true;
        }

        /// <summary>Moves the window, as far as the edges.</summary>
        private void Nudge(int x, int y)
        {
            Scene s = Build();

            // Under a dialog there is no up and down.
            if (s.Below && x == 0)
            {
                return;
            }

            WindowPlacement p = Placement;
            Box moved = Box.At(s.Bar.Left + x, s.Bar.Top + y, s.Bar.Width, s.Bar.Height);
            (double shareX, double shareY) = WindowGeometry.Capture(s.Below ? s.Window : s.Room, moved);
            p.Custom = true;
            p.X = shareX;

            if (!s.Below)
            {
                p.Y = shareY;
            }
        }

        public override (NativeMethods.Rect Area, int Radius)? FocusLine() => (Bounds, Owner.Scale(8));

        // --------------------------------------------------------------
        // Toolbar

        /// <summary>Where the window sits as shares of its room; Y is NaN under a dialog.</summary>
        private (double X, double Y) Shares()
        {
            Scene s = Build();
            if (s.Below)
            {
                return (WindowGeometry.Capture(s.Window, s.Bar).X, double.NaN);
            }

            return WindowGeometry.Capture(s.Room, s.Bar);
        }

        public bool IsAligned(double? x, double? y)
        {
            (double sx, double sy) = Shares();
            if (y is not null && double.IsNaN(sy))
            {
                return false;
            }

            return (x is null || Math.Abs(sx - x.Value) < 0.002) && (y is null || Math.Abs(sy - y.Value) < 0.002);
        }

        public void Align(double? x, double? y)
        {
            WindowPlacement p = Placement;

            // Up and down only mean something inside the dialog.
            if (y is not null && Kind == WindowKind.DialogBar && !p.Inside)
            {
                p.Inside = true;
            }

            (double sx, double sy) = Shares();
            p.Custom = true;
            p.X = x ?? sx;
            p.Y = y ?? (double.IsNaN(sy) ? p.Y : sy);
        }

        public void Reset()
        {
            WindowPlacement p = Placement;
            p.Custom = false;
            p.X = 0.5;
            p.Y = 0.5;
            p.Width = 0;
            p.Rows = 0;
            p.Inside = false;

            if (Kind == WindowKind.Launcher)
            {
                Owner._draft.MaxResults = 9;
            }
        }

        public void UseLastMove(WindowPlacement? move)
        {
            if (move is null)
            {
                return;
            }

            WindowPlacement p = Placement;
            p.Custom = true;
            p.X = move.X;
            p.Y = move.Y;
            if (Kind == WindowKind.DialogBar)
            {
                p.Inside = move.Inside;
            }
        }

        public string Describe()
        {
            WindowPlacement p = Placement;
            string width = p.Width > 0 ? $"Width {p.Width} px" : "Width auto";
            string rows = Kind == WindowKind.Launcher
                ? $"{Math.Clamp(Owner._draft.MaxResults, 1, 9)} rows"
                : p.Rows > 0 ? $"{p.Rows} rows" : "rows auto";
            return $"{width}  ·  {rows}";
        }
    }
}
