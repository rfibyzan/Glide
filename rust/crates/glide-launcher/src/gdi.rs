//! Drawing with GDI: brushes, fonts, text and the picture a window is painted
//! into before it goes on screen.

use glide_core::placement::Rect;
use windows::Win32::Foundation::{COLORREF, HWND, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_GUI_FONT, DRAW_TEXT_FORMAT, DT_CALCRECT, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_PATH_ELLIPSIS, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
    DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, FONT_QUALITY, FillRect, GetDC, GetStockObject,
    GetTextExtentExPointW, GetTextExtentPoint32W, HBITMAP, HBRUSH, HDC, HFONT, HOLLOW_BRUSH,
    IntersectClipRect, NULL_PEN, OUT_DEFAULT_PRECIS, PS_INSIDEFRAME, ReleaseDC, RestoreDC, RoundRect,
    SRCCOPY, SaveDC, SelectObject, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, HICON};
use windows::core::{HSTRING, PCWSTR};

const CLEARTYPE: FONT_QUALITY = FONT_QUALITY(5);

pub(crate) struct Brush(pub(crate) HBRUSH);

impl Brush {
    /// `color` is 0xRRGGBB.
    pub(crate) fn new(color: u32) -> Self {
        // SAFETY: it only takes a number.
        Self(unsafe { CreateSolidBrush(color_ref(color)) })
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        // SAFETY: a brush is only selected inside the calls of `Canvas`.
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

pub(crate) struct Font(pub(crate) HFONT);

impl Font {
    pub(crate) fn new(face: &str, height: i32, weight: i32) -> Self {
        // SAFETY: the name outlives the call.
        Self(unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE,
                0,
                &HSTRING::from(face),
            )
        })
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: `Canvas::font` lends the font to a picture for one painting.
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

/// Pixels at 100% scaling to pixels on a screen with `dpi`.
pub(crate) fn scale(pixels: i32, dpi: i32) -> i32 {
    (f64::from(pixels * dpi) / 96.0).round_ties_even() as i32
}

/// 0xRRGGBB to the 0x00BBGGRR of GDI.
pub(crate) fn color_ref(color: u32) -> COLORREF {
    COLORREF(color.swap_bytes() >> 8)
}

pub(crate) fn to_win(area: Rect) -> RECT {
    RECT { left: area.left, top: area.top, right: area.right, bottom: area.bottom }
}

pub(crate) fn from_win(area: RECT) -> Rect {
    Rect { left: area.left, top: area.top, right: area.right, bottom: area.bottom }
}

/// Where text goes in its area, and what gives way when it is too long.
#[derive(Clone, Copy)]
pub(crate) enum Fit {
    /// From the left, with "…" at the end.
    Left,
    /// From the left, with "…" in the middle of a path.
    LeftPath,
    /// From the left, cut off.
    LeftWhole,
    Center,
    /// From the right, with "…" at the end.
    Right,
    /// From the right, with "…" in the middle of a path.
    RightPath,
    /// On as many lines as it takes, from the top left corner.
    Wrapped,
}

impl Fit {
    fn flags(self) -> DRAW_TEXT_FORMAT {
        let line = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;

        match self {
            Self::Left => line | DT_LEFT | DT_END_ELLIPSIS,
            Self::LeftPath => line | DT_LEFT | DT_PATH_ELLIPSIS | DT_END_ELLIPSIS,
            Self::LeftWhole => line | DT_LEFT,
            Self::Center => line | DT_CENTER,
            Self::Right => line | DT_RIGHT | DT_END_ELLIPSIS,
            Self::RightPath => line | DT_RIGHT | DT_PATH_ELLIPSIS,
            Self::Wrapped => DT_NOPREFIX | DT_LEFT | DT_WORDBREAK,
        }
    }
}

/// Something to draw on. It is only valid as long as the device context is.
#[derive(Clone, Copy)]
pub(crate) struct Canvas(pub(crate) HDC);

// SAFETY, for every call below: the context is valid as `Canvas` demands, and
// the text and rectangles outlive the calls that read them.
impl Canvas {
    pub(crate) fn fill(self, area: Rect, brush: &Brush) {
        unsafe { FillRect(self.0, &to_win(area), brush.0) };
    }

    /// A filled rectangle with round corners and no outline.
    pub(crate) fn rounded(self, area: Rect, radius: i32, brush: &Brush) {
        if area.width() <= 0 || area.height() <= 0 {
            return;
        }

        unsafe {
            let pen = SelectObject(self.0, GetStockObject(NULL_PEN));
            let old = SelectObject(self.0, brush.0.into());
            // Without a pen, the right and bottom edge are left out.
            let _ = RoundRect(
                self.0,
                area.left,
                area.top,
                area.right + 1,
                area.bottom + 1,
                radius * 2,
                radius * 2,
            );
            SelectObject(self.0, old);
            SelectObject(self.0, pen);
        }
    }

    /// Only the line around a rectangle with round corners, inside its area.
    pub(crate) fn ring(self, area: Rect, radius: i32, width: i32, color: u32) {
        unsafe {
            let pen = CreatePen(PS_INSIDEFRAME, width, color_ref(color));
            let old_pen = SelectObject(self.0, pen.into());
            let old_brush = SelectObject(self.0, GetStockObject(HOLLOW_BRUSH));
            let _ = RoundRect(self.0, area.left, area.top, area.right, area.bottom, radius * 2, radius * 2);
            SelectObject(self.0, old_brush);
            SelectObject(self.0, old_pen);
            let _ = DeleteObject(pen.into());
        }
    }

    /// The font of what is drawn and measured from now on.
    pub(crate) fn font(self, font: &Font) {
        unsafe { SelectObject(self.0, font.0.into()) };
    }

    pub(crate) fn text(self, text: &str, area: Rect, fit: Fit, color: u32) {
        self.units(&mut units(text), area, fit, color);
    }

    pub(crate) fn units(self, text: &mut [u16], area: Rect, fit: Fit, color: u32) {
        if text.is_empty() || area.width() <= 0 {
            return;
        }

        unsafe {
            SetTextColor(self.0, color_ref(color));
            DrawTextW(self.0, text, &mut to_win(area), fit.flags());
        }
    }

    pub(crate) fn width(self, text: &[u16]) -> i32 {
        self.size(text).0
    }

    /// The width and height of a line of text.
    pub(crate) fn size(self, text: &[u16]) -> (i32, i32) {
        let mut size = SIZE::default();
        let _ = unsafe { GetTextExtentPoint32W(self.0, text, &mut size) };
        (size.cx, size.cy)
    }

    /// How tall the text is in the given font when its lines are this wide.
    pub(crate) fn wrapped_height(self, font: &Font, text: &str, width: i32) -> i32 {
        let mut area = RECT { right: width, ..Default::default() };

        unsafe {
            let old = SelectObject(self.0, font.0.into());
            DrawTextW(self.0, &mut units(text), &mut area, Fit::Wrapped.flags() | DT_CALCRECT);
            SelectObject(self.0, old);
        }

        area.bottom
    }

    /// The colors of a text box of Windows', which draws itself.
    pub(crate) fn box_colors(self, ink: u32, background: u32) {
        unsafe {
            SetTextColor(self.0, color_ref(ink));
            SetBkColor(self.0, color_ref(background));
        }
    }

    /// How wide the first 0, 1, 2, … units of the text are.
    pub(crate) fn widths(self, text: &[u16]) -> Vec<i32> {
        let mut widths = vec![0; text.len() + 1];

        if !text.is_empty() {
            unsafe {
                let _ = GetTextExtentExPointW(
                    self.0,
                    PCWSTR(text.as_ptr()),
                    text.len() as i32,
                    0,
                    None,
                    Some(widths[1..].as_mut_ptr()),
                    &mut SIZE::default(),
                );
            }
        }

        widths
    }

    /// As `widths`, in the given font, which is put back afterwards.
    pub(crate) fn measured(self, font: &Font, text: &[u16]) -> Vec<i32> {
        let old = unsafe { SelectObject(self.0, font.0.into()) };
        let widths = self.widths(text);
        unsafe { SelectObject(self.0, old) };
        widths
    }

    pub(crate) fn icon(self, icon: HICON, left: i32, top: i32, size: i32) {
        let _ = unsafe { DrawIconEx(self.0, left, top, icon, size, size, 0, None, DI_NORMAL) };
    }

    /// Draws with everything outside `area` left alone.
    pub(crate) fn clipped(self, area: Rect, draw: impl FnOnce()) {
        let saved = unsafe { SaveDC(self.0) };
        unsafe { IntersectClipRect(self.0, area.left, area.top, area.right, area.bottom) };
        draw();
        let _ = unsafe { RestoreDC(self.0, saved) };
    }
}

/// Measures text as it will be in this window.
pub(crate) fn measure<T>(window: HWND, read: impl FnOnce(Canvas) -> T) -> T {
    // SAFETY: the context is only used until it is given back.
    let dc = unsafe { GetDC(Some(window)) };
    let answer = read(Canvas(dc));
    unsafe { ReleaseDC(Some(window), dc) };
    answer
}

pub(crate) fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// The picture of a window, drawn out of sight so that nothing flickers. It is
/// kept from one painting to the next while the size stays the same.
#[derive(Default)]
pub(crate) struct Picture {
    dc: HDC,
    bitmap: HBITMAP,
    size: (i32, i32),
}

impl Picture {
    /// Draws at the given size and copies the result to `target`.
    pub(crate) fn paint(&mut self, target: HDC, width: i32, height: i32, draw: impl FnOnce(Canvas)) {
        if width <= 0 || height <= 0 {
            return;
        }

        // SAFETY: `target` is the context of the window being painted. The old
        // bitmap leaves the context before it is deleted, and so do the fonts
        // of the caller.
        unsafe {
            if self.dc.is_invalid() {
                self.dc = CreateCompatibleDC(Some(target));
                SetBkMode(self.dc, TRANSPARENT);
            }

            if self.size != (width, height) {
                let bitmap = CreateCompatibleBitmap(target, width, height);
                SelectObject(self.dc, bitmap.into());

                if !self.bitmap.is_invalid() {
                    let _ = DeleteObject(self.bitmap.into());
                }

                self.bitmap = bitmap;
                self.size = (width, height);
            }

            draw(Canvas(self.dc));
            SelectObject(self.dc, GetStockObject(DEFAULT_GUI_FONT));
            let _ = BitBlt(target, 0, 0, width, height, Some(self.dc), 0, 0, SRCCOPY);
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: a deleted context lets go of its bitmap, which nothing else uses.
        unsafe {
            if !self.dc.is_invalid() {
                let _ = DeleteDC(self.dc);
                let _ = DeleteObject(self.bitmap.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Gdi::DT_MODIFYSTRING;

    use super::*;

    #[test]
    fn colors_are_turned_around_for_gdi() {
        assert_eq!(color_ref(0x123456), COLORREF(0x563412));
    }

    /// The text as Windows draws it in so many pixels.
    fn drawn(text: &str, width: i32, fit: Fit) -> String {
        let font = Font::new("Segoe UI", 15, 400);
        let mut text = units(text);
        // Windows may write four units more than it was given.
        text.reserve(4);

        // SAFETY: the text has the room Windows asks for, and the context is
        // deleted before the font in it.
        unsafe {
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, font.0.into());
            let mut area = RECT { right: width, bottom: 20, ..Default::default() };
            DrawTextW(dc, &mut text, &mut area, fit.flags() | DT_MODIFYSTRING);
            let _ = DeleteDC(dc);
        }

        let end = text.iter().position(|&unit| unit == 0).unwrap_or(text.len());
        String::from_utf16_lossy(&text[..end])
    }

    #[test]
    fn a_long_path_is_cut_in_the_middle() {
        let path = r"Recent  ·  D:\Projects\Client work\A folder with a rather long name\2026\Reports";
        assert_eq!(drawn(path, 1000, Fit::LeftPath), path);

        let cut = drawn(path, 300, Fit::LeftPath);
        assert!(cut.starts_with(r"Recent  ·  D:\Projects") && cut.ends_with(r"...\Reports"), "{cut}");
    }

    #[test]
    fn a_last_folder_wider_than_the_row_shows_that_it_is_cut() {
        let path = format!(r"D:\{}", "wide ".repeat(40));
        let cut = drawn(&path, 300, Fit::LeftPath);
        assert!(cut.starts_with(r"D:\") && cut.ends_with("..."), "{cut}");
    }
}
