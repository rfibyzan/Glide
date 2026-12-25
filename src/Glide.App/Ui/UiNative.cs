using System.Runtime.InteropServices;
using Glide.App.Win32;
using Glide.Core.Ui;

namespace Glide.App.Ui;

/// <summary>GDI, DWM and shell calls used only for drawing.</summary>
internal static unsafe class UiNative
{
    private const int DwmwaUseImmersiveDarkMode = 20;
    private const int DwmwaWindowCornerPreference = 33;
    private const int DwmwaBorderColor = 34;
    private const int DwmwcpRound = 2;
    private const int DcBrush = 18;

    /// <summary>
    /// Windows 11 rounds the window and draws a hairline border in the theme's
    /// color. Older Windows ignores both attributes and keeps square corners.
    /// </summary>
    public static void StyleWindow(IntPtr hwnd, Palette palette)
    {
        int corner = DwmwcpRound;
        DwmSetWindowAttribute(hwnd, DwmwaWindowCornerPreference, &corner, sizeof(int));

        int border = Palette.ToColorRef(palette.Edge);
        DwmSetWindowAttribute(hwnd, DwmwaBorderColor, &border, sizeof(int));

        int dark = palette.IsDark ? 1 : 0;
        DwmSetWindowAttribute(hwnd, DwmwaUseImmersiveDarkMode, &dark, sizeof(int));
    }

    /// <summary>The brush every device context has, in this color. There is nothing to delete.</summary>
    public static IntPtr Brush(IntPtr dc, int rgb)
    {
        _ = SetDCBrushColor(dc, Palette.ToColorRef(rgb));
        return GetStockObject(DcBrush);
    }

    public static void Fill(IntPtr dc, int left, int top, int right, int bottom, int rgb)
    {
        var area = new NativeMethods.Rect { Left = left, Top = top, Right = right, Bottom = bottom };
        NativeMethods.FillRect(dc, ref area, Brush(dc, rgb));
    }

    /// <summary>A filled rectangle with round corners and no outline.</summary>
    public static void FillRounded(IntPtr dc, int left, int top, int right, int bottom, int radius, int rgb)
    {
        if (right <= left || bottom <= top)
        {
            return;
        }

        radius = Disc.Fitted(radius, right - left, bottom - top);
        Fill(dc, left + radius, top, right - radius, bottom, rgb);
        Fill(dc, left, top + radius, left + radius, bottom - radius, rgb);
        Fill(dc, right - radius, top + radius, right, bottom - radius, rgb);
        Disc.DrawCorners(dc, left, top, right, bottom, radius, radius, rgb);
    }

    /// <summary>Only the line around a rectangle with round corners, inside its area.</summary>
    public static void DrawRing(IntPtr dc, NativeMethods.Rect area, int radius, int width, int rgb)
    {
        radius = Disc.Fitted(Math.Max(radius, width), area.Width, area.Height);
        Fill(dc, area.Left + radius, area.Top, area.Right - radius, area.Top + width, rgb);
        Fill(dc, area.Left + radius, area.Bottom - width, area.Right - radius, area.Bottom, rgb);
        Fill(dc, area.Left, area.Top + radius, area.Left + width, area.Bottom - radius, rgb);
        Fill(dc, area.Right - width, area.Top + radius, area.Right, area.Bottom - radius, rgb);
        Disc.DrawCorners(dc, area.Left, area.Top, area.Right, area.Bottom, radius, width, rgb);
    }

    /// <summary>
    /// The icon font: Segoe Fluent Icons on Windows 11, Segoe MDL2 Assets on
    /// Windows 10. Both carry the glyphs Glide uses at the same code points.
    /// </summary>
    public static string IconFontFace =>
        Environment.OSVersion.Version.Build >= 22000 ? "Segoe Fluent Icons" : "Segoe MDL2 Assets";

    /// <summary>Signs have edges in grey: ClearType would give small ones a color.</summary>
    public static uint QualityOf(string face) =>
        face == IconFontFace ? NativeMethods.AntialiasedQuality : NativeMethods.ClearTypeQuality;

    /// <summary>Segoe UI Variable on Windows 11, plain Segoe UI elsewhere.</summary>
    public static string TextFontFace(bool display) =>
        Environment.OSVersion.Version.Build >= 22000
            ? (display ? "Segoe UI Variable Display" : "Segoe UI Variable Text")
            : "Segoe UI";

    /// <summary>An exclamation mark in a circle.</summary>
    public const string GlyphError = "\uE783";
    public const string GlyphSearch = "";
    public const string GlyphSettings = "";
    public const string GlyphGlobe = "";
    public const string GlyphCommand = "";
    public const string GlyphCalculator = "";

    /// <summary>
    /// A sign of the icon font in the middle of the area. GDI draws dark ones
    /// with grey edges too pale: a second time gives them their weight back.
    /// </summary>
    public static void DrawSign(IntPtr dc, IntPtr font, string sign, int left, int top, int right, int bottom, int rgb)
    {
        const int Light = 0x90;

        NativeMethods.SelectObject(dc, font);
        NativeMethods.SetTextColor(dc, Palette.ToColorRef(rgb));
        for (int times = (rgb & 0xFF) < Light ? 2 : 1; times > 0; times--)
        {
            var area = new NativeMethods.Rect { Left = left, Top = top, Right = right, Bottom = bottom };
            NativeMethods.DrawTextW(dc, sign, sign.Length, ref area, NativeMethods.DtCenter | NativeMethods.DtVCenter | NativeMethods.DtSingleLine | NativeMethods.DtNoPrefix);
        }
    }

    /// <summary>
    /// The logo embedded as the exe's icon (<c>ApplicationIcon</c>; the C#
    /// compiler stores it as resource 32512), at <paramref name="size"/> pixels.
    /// Returns zero when the binary has no icon. The caller destroys it.
    /// </summary>
    public static IntPtr LoadAppIcon(int size)
    {
        const int IconResourceId = 32512;
        const uint ImageIcon = 1;
        return LoadImageW(NativeMethods.GetModuleHandleW(null), IconResourceId, ImageIcon, size, size, 0);
    }

    [DllImport("user32.dll")]
    private static extern IntPtr LoadImageW(IntPtr instance, nint name, uint type, int width, int height, uint flags);

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attribute, void* value, int size);

    [DllImport("dwmapi.dll")]
    public static extern int DwmExtendFrameIntoClientArea(IntPtr hwnd, Margins* margins);

    [StructLayout(LayoutKind.Sequential)]
    public struct Margins
    {
        public int Left;
        public int Right;
        public int Top;
        public int Bottom;
    }

    [DllImport("gdi32.dll")]
    private static extern IntPtr GetStockObject(int index);

    [DllImport("gdi32.dll")]
    private static extern int SetDCBrushColor(IntPtr dc, int color);

    [DllImport("user32.dll")]
    public static extern bool DrawIconEx(IntPtr dc, int x, int y, IntPtr icon, int width, int height, uint step, IntPtr flickerBrush, uint flags);

    [DllImport("user32.dll")]
    public static extern bool DestroyIcon(IntPtr icon);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hwnd, out NativeMethods.Rect rect);
}
