using System.Runtime.InteropServices;
using Glide.App.Win32;

namespace Glide.App.Ui;

/// <summary>
/// A disc or a ring with a smooth edge, which GDI cannot draw, as a picture to
/// blend the quarters of into corners. The last one is kept: most corners that
/// follow each other are alike. Only the thread of the windows draws.
/// </summary>
internal static unsafe class Disc
{
    /// <summary>The largest radius: 26 pixels at a scaling of 300%.</summary>
    private const int Most = 80;
    private const int Side = 2 * Most;

    // AC_SRC_OVER, all of it, AC_SRC_ALPHA: the fields of a BLENDFUNCTION.
    private const uint Blend = 0x01FF0000;

    private static IntPtr s_dc;
    private static uint* s_pixels;

    /// <summary>How much of the radius from the edge inwards is filled, and the color.</summary>
    private static (int Radius, int Width, int Rgb) s_drawn;

    /// <summary>The radius of the corners an area has room for.</summary>
    public static int Fitted(int radius, int width, int height) =>
        Math.Clamp(Math.Min(radius, Math.Min(width, height) / 2), 0, Most);

    public static void DrawCorners(IntPtr dc, int left, int top, int right, int bottom, int radius, int width, int rgb)
    {
        if (radius <= 0)
        {
            return;
        }

        Draw((radius, width, rgb));
        GdiAlphaBlend(dc, left, top, radius, radius, s_dc, 0, 0, radius, radius, Blend);
        GdiAlphaBlend(dc, right - radius, top, radius, radius, s_dc, radius, 0, radius, radius, Blend);
        GdiAlphaBlend(dc, left, bottom - radius, radius, radius, s_dc, 0, radius, radius, radius, Blend);
        GdiAlphaBlend(dc, right - radius, bottom - radius, radius, radius, s_dc, radius, radius, radius, radius, Blend);
    }

    private static void Draw((int Radius, int Width, int Rgb) disc)
    {
        if (s_dc == IntPtr.Zero)
        {
            Create();
        }

        if (s_drawn == disc || s_pixels is null)
        {
            return;
        }

        s_drawn = disc;
        (int radius, int width, int rgb) = disc;

        // GDI is done with the pixels then.
        GdiFlush();

        for (int y = 0; y < 2 * radius; y++)
        {
            for (int x = 0; x < 2 * radius; x++)
            {
                double across = x + 0.5 - radius;
                double down = y + 0.5 - radius;
                double far = Math.Sqrt((across * across) + (down * down));
                double hole = width < radius ? Math.Clamp(radius - width - far + 0.5, 0, 1) : 0;
                double share = Math.Clamp(radius - far + 0.5, 0, 1) - hole;

                // Windows wants the colors as strong as they are to show.
                uint Part(int shift) => (uint)Math.Round(((rgb >> shift) & 0xFF) * share, MidpointRounding.AwayFromZero) << shift;
                uint alpha = (uint)Math.Round(255 * share, MidpointRounding.AwayFromZero) << 24;
                s_pixels[(y * Side) + x] = alpha | Part(16) | Part(8) | Part(0);
            }
        }
    }

    /// <summary>The picture stays until the program ends.</summary>
    private static void Create()
    {
        var header = new BitmapInfoHeader
        {
            Size = (uint)sizeof(BitmapInfoHeader),
            Width = Side,
            Height = -Side,
            Planes = 1,
            BitCount = 32,
        };

        IntPtr bits;
        IntPtr bitmap = CreateDIBSection(IntPtr.Zero, &header, 0, &bits, IntPtr.Zero, 0);
        s_dc = NativeMethods.CreateCompatibleDC(IntPtr.Zero);
        NativeMethods.SelectObject(s_dc, bitmap);
        s_pixels = bitmap == IntPtr.Zero ? null : (uint*)bits;
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct BitmapInfoHeader
    {
        public uint Size;
        public int Width;
        public int Height;
        public ushort Planes;
        public ushort BitCount;
        public uint Compression;
        public uint SizeImage;
        public int XPelsPerMeter;
        public int YPelsPerMeter;
        public uint ClrUsed;
        public uint ClrImportant;
    }

    [DllImport("gdi32.dll")]
    internal static extern IntPtr CreateDIBSection(IntPtr dc, BitmapInfoHeader* info, uint usage, IntPtr* bits, IntPtr section, uint offset);

    [DllImport("gdi32.dll")]
    internal static extern bool GdiFlush();

    [DllImport("gdi32.dll")]
    private static extern bool GdiAlphaBlend(IntPtr to, int left, int top, int width, int height, IntPtr from, int fromLeft, int fromTop, int fromWidth, int fromHeight, uint how);
}
