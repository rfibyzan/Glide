//! Drawing with GDI: brushes, fonts, text and the picture a window is painted
//! into before it goes on screen.

use std::cell::RefCell;

use glide_core::placement::Rect;
use windows::Win32::Foundation::{COLORREF, HWND, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    BitBlt, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_GUI_FONT, DIB_RGB_COLORS,
    DRAW_TEXT_FORMAT, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_PATH_ELLIPSIS,
    DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW, FONT_QUALITY,
    FillRect, GdiAlphaBlend, GdiFlush, GetDC, GetStockObject, GetTextExtentExPointW, GetTextExtentPoint32W,
    HBITMAP, HBRUSH, HDC, HFONT, IntersectClipRect, OUT_DEFAULT_PRECIS, ReleaseDC, RestoreDC, SRCCOPY,
    SaveDC, SelectObject, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, HICON};
use windows::core::{HSTRING, PCWSTR};

/// A brush, and its color as 0xRRGGBB.
pub(crate) struct Brush(pub(crate) HBRUSH, u32);

impl Brush {
    pub(crate) fn new(color: u32) -> Self {
        // SAFETY: it only takes a number.
        Self(unsafe { CreateSolidBrush(color_ref(color)) }, color)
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
    /// Letters with the edges of ClearType: without them, thin dark ones on
    /// white turn pale.
    pub(crate) fn new(face: &str, height: i32, weight: i32) -> Self {
        #[cfg(test)]
        if tests::IS_GREY.get() {
            return Self::smooth(face, height, weight);
        }

        Self::with(face, height, weight, CLEARTYPE_QUALITY)
    }

    /// With edges in grey, for signs: ClearType would give small ones a color.
    pub(crate) fn smooth(face: &str, height: i32, weight: i32) -> Self {
        Self::with(face, height, weight, ANTIALIASED_QUALITY)
    }

    fn with(face: &str, height: i32, weight: i32, quality: FONT_QUALITY) -> Self {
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
                quality,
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
    /// From the right, with "…" in the middle of a path. Where only a few
    /// pixels are missing, or the last folder alone is too wide, at the end.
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
            Self::RightPath => line | DT_RIGHT | DT_PATH_ELLIPSIS | DT_END_ELLIPSIS,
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

        let radius = fitted(radius, area);
        let (top, bottom) = (area.top + radius, area.bottom - radius);
        self.fill(Rect { left: area.left + radius, right: area.right - radius, ..area }, brush);
        self.fill(Rect { right: area.left + radius, top, bottom, ..area }, brush);
        self.fill(Rect { left: area.right - radius, top, bottom, ..area }, brush);
        self.corners(area, (radius, radius, brush.1));
    }

    /// Only the line around a rectangle with round corners, inside its area.
    pub(crate) fn ring(self, area: Rect, radius: i32, width: i32, color: u32) {
        let (brush, radius) = (Brush::new(color), fitted(radius.max(width), area));
        let (left, right) = (area.left + radius, area.right - radius);
        let (top, bottom) = (area.top + radius, area.bottom - radius);
        self.fill(Rect { left, right, bottom: area.top + width, ..area }, &brush);
        self.fill(Rect { left, right, top: area.bottom - width, ..area }, &brush);
        self.fill(Rect { top, bottom, right: area.left + width, ..area }, &brush);
        self.fill(Rect { top, bottom, left: area.right - width, ..area }, &brush);
        self.corners(area, (radius, width, color));
    }

    /// Lays the quarters of a disc into the corners of an area.
    fn corners(self, area: Rect, disc @ (radius, ..): (i32, i32, u32)) {
        if radius <= 0 {
            return;
        }

        DISC.with_borrow_mut(|kept| {
            let from = kept.get_or_insert_with(Disc::new);
            from.draw(disc);

            for (x, y) in [(0, 0), (radius, 0), (0, radius), (radius, radius)] {
                let left = if x == 0 { area.left } else { area.right - radius };
                let top = if y == 0 { area.top } else { area.bottom - radius };
                let how = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                    ..Default::default()
                };
                let _ = unsafe {
                    GdiAlphaBlend(self.0, left, top, radius, radius, from.sheet.dc, x, y, radius, radius, how)
                };
            }
        });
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

        #[cfg(test)]
        tests::note(self, text, area, fit);

        unsafe {
            SetTextColor(self.0, color_ref(color));
            DrawTextW(self.0, text, &mut to_win(area), fit.flags());
        }
    }

    /// A sign of the icon font in the middle of the area. GDI draws dark ones
    /// with grey edges too pale: a second time gives them their weight back.
    pub(crate) fn sign(self, font: &Font, sign: &str, area: Rect, color: u32) {
        const LIGHT: u32 = 0x90;

        self.font(font);
        for _ in 0..if color & 0xFF < LIGHT { 2 } else { 1 } {
            self.text(sign, area, Fit::Center, color);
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

/// The radius of the corners an area has room for.
fn fitted(radius: i32, area: Rect) -> i32 {
    radius.min(area.width() / 2).min(area.height() / 2).clamp(0, Disc::MOST)
}

/// A disc or a ring with a smooth edge, which GDI cannot draw, as a picture to
/// blend the quarters of into corners. The last one is kept: most corners that
/// follow each other are alike.
struct Disc {
    sheet: Sheet,
    /// The radius, how much of it from the edge inwards is filled, and the color.
    drawn: (i32, i32, u32),
}

thread_local! {
    static DISC: RefCell<Option<Disc>> = const { RefCell::new(None) };
}

impl Disc {
    /// The largest radius: 26 pixels at a scaling of 300%.
    const MOST: i32 = 80;
    const SIDE: i32 = 2 * Self::MOST;

    fn new() -> Self {
        Self { sheet: Sheet::new(Self::SIDE, Self::SIDE), drawn: (0, 0, 0) }
    }

    fn draw(&mut self, disc @ (radius, width, color): (i32, i32, u32)) {
        if self.drawn == disc {
            return;
        }

        self.drawn = disc;
        let pixels = self.sheet.pixels();

        if pixels.is_empty() {
            return;
        }

        let middle = f64::from(radius);

        for (y, x) in (0..2 * radius).flat_map(|y| (0..2 * radius).map(move |x| (y, x))) {
            let far = (f64::from(x) + 0.5 - middle).hypot(f64::from(y) + 0.5 - middle);
            let covered = |radius: f64| (radius - far + 0.5).clamp(0.0, 1.0);
            let hole = if width < radius { covered(f64::from(radius - width)) } else { 0.0 };
            let share = covered(middle) - hole;
            // Windows wants the colors as strong as they are to show.
            let part = |shift: u32| ((f64::from(color >> shift & 0xFF) * share).round() as u32) << shift;
            let pixel = ((255.0 * share).round() as u32) << 24 | part(16) | part(8) | part(0);
            // Both are below `SIDE`, as `fitted` sees to.
            pixels[(y * Self::SIDE + x) as usize] = pixel;
        }
    }
}

/// A picture whose pixels can be read and written, as 0xAARRGGBB.
pub(crate) struct Sheet {
    pub(crate) dc: HDC,
    bitmap: HBITMAP,
    pixels: *mut u32,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

impl Sheet {
    pub(crate) fn new(width: i32, height: i32) -> Self {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = std::ptr::null_mut();

        // SAFETY: the bitmap is in the context for as long as there is a sheet.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap =
                CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0).unwrap_or_default();
            SelectObject(dc, bitmap.into());
            Self { dc, bitmap, pixels: pixels.cast(), width, height }
        }
    }

    /// Row after row, once GDI is done with them. None if Windows had no
    /// memory for them.
    pub(crate) fn pixels(&mut self) -> &mut [u32] {
        if self.pixels.is_null() {
            return &mut [];
        }

        // SAFETY: the bitmap has as many, and nothing else has a hold of them.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.pixels, (self.width * self.height) as usize)
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        // SAFETY: a deleted context lets go of its bitmap, which nothing else uses.
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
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
    /// Draws at the given size and copies the result to `target`. Only what
    /// is in `part` is drawn anew; all of it when the size is another one.
    pub(crate) fn paint(
        &mut self,
        target: HDC,
        size: (i32, i32),
        part: Rect,
        draw: impl FnOnce(Canvas, Rect),
    ) {
        self.draw(target, size, part, draw);
        self.copy(target, (0, 0), Rect::at(0, 0, size.0, size.1));
    }

    /// Only draws, for a window like `target`. Returns what is new.
    pub(crate) fn draw(
        &mut self,
        target: HDC,
        (width, height): (i32, i32),
        mut part: Rect,
        draw: impl FnOnce(Canvas, Rect),
    ) -> Rect {
        if width <= 0 || height <= 0 {
            return Rect::default();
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
                part = Rect::at(0, 0, width, height);
            }

            let canvas = Canvas(self.dc);
            canvas.clipped(part, || draw(canvas, part));
            SelectObject(self.dc, GetStockObject(DEFAULT_GUI_FONT));
        }

        part
    }

    /// Copies a part of it to a place in `target`.
    pub(crate) fn copy(&self, target: HDC, (left, top): (i32, i32), part: Rect) {
        let (width, height) = (part.width(), part.height());
        // SAFETY: both contexts are there for the call.
        let _ =
            unsafe { BitBlt(target, left, top, width, height, Some(self.dc), part.left, part.top, SRCCOPY) };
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
pub(crate) mod tests {
    use std::cell::Cell;

    use windows::Win32::Graphics::Gdi::{DT_MODIFYSTRING, GetCurrentObject, HGDIOBJ, OBJ_FONT};

    use super::*;

    /// A text that was drawn.
    #[derive(Debug)]
    pub(crate) struct Drawn {
        pub(crate) text: String,
        /// What Windows made of it, with "..." where it cut something out.
        shown: String,
        needs: (i32, i32),
        room: (i32, i32),
        is_whole: bool,
    }

    impl Drawn {
        /// Whether something of it is missing, and nothing says so. Windows
        /// lets a text be a pixel too wide, which is blank.
        pub(crate) fn is_cut_off(&self) -> bool {
            self.needs.1 > self.room.1 || (self.needs.0 > self.room.0 + 1 && !self.is_whole)
        }

        pub(crate) fn is_shortened(&self) -> bool {
            self.shown != self.text
        }
    }

    thread_local! {
        /// Whether letters have grey edges, so that a test can look for colors.
        pub(crate) static IS_GREY: Cell<bool> = const { Cell::new(false) };
        static NOTES: RefCell<Option<Vec<Drawn>>> = const { RefCell::new(None) };
    }

    /// Every text that is drawn meanwhile.
    pub(crate) fn texts(draw: impl FnOnce()) -> Vec<Drawn> {
        NOTES.set(Some(Vec::new()));
        draw();
        NOTES.take().unwrap()
    }

    pub(super) fn note(canvas: Canvas, text: &[u16], area: Rect, fit: Fit) {
        NOTES.with_borrow_mut(|notes| {
            let Some(notes) = notes else { return };
            // SAFETY: the context has a font, which outlives this call.
            let font = unsafe { GetCurrentObject(canvas.0, OBJ_FONT) };
            let shown = shown(font, text, area.width(), fit);

            let needs = if let Fit::Wrapped = fit {
                let mut needed = RECT { right: area.width(), ..Default::default() };
                let flags = fit.flags() | DT_CALCRECT;
                // SAFETY: the context is that of the caller, and only measures.
                unsafe { DrawTextW(canvas.0, &mut text.to_vec(), &mut needed, flags) };
                (needed.right, needed.bottom)
            } else {
                canvas.size(&units(&shown))
            };

            notes.push(Drawn {
                text: String::from_utf16_lossy(text),
                shown,
                needs,
                room: (area.width(), area.height()),
                is_whole: matches!(fit, Fit::LeftWhole),
            });
        });
    }

    /// What is drawn on black, row after row as 0xRRGGBB.
    pub(crate) fn pixels(width: i32, height: i32, draw: impl FnOnce(HDC)) -> Vec<u32> {
        // The highest byte says nothing here.
        clear_pixels(width, height, draw).iter().map(|pixel| pixel & 0xFFFFFF).collect()
    }

    /// The same with how solid each is in the highest byte.
    pub(crate) fn clear_pixels(width: i32, height: i32, draw: impl FnOnce(HDC)) -> Vec<u32> {
        let mut sheet = Sheet::new(width, height);
        draw(sheet.dc);
        sheet.pixels().to_vec()
    }

    pub(crate) fn is_grey(pixel: u32) -> bool {
        pixel == (pixel & 0xFF) * 0x010101
    }

    /// The pixels of a shape on black, as rows of how light each is.
    fn shape(width: i32, height: i32, draw: impl FnOnce(Canvas)) -> Vec<Vec<u32>> {
        let pixels = pixels(width, height, |dc| draw(Canvas(dc)));
        pixels.chunks(width as usize).map(|row| row.iter().map(|pixel| pixel & 0xFF).collect()).collect()
    }

    /// The same shape seen in a mirror at its side, and in one below it.
    fn assert_even(rows: &[Vec<u32>]) {
        assert!(rows.iter().eq(rows.iter().rev()), "{rows:?}");
        assert!(rows.iter().all(|row| row.iter().eq(row.iter().rev())), "{rows:?}");
    }

    #[test]
    fn round_corners_are_smooth_and_alike() {
        let (area, white) = (Rect::at(10, 10, 40, 24), Brush::new(0xFFFFFF));
        let rows = shape(60, 44, |canvas| canvas.rounded(area, 8, &white));
        assert_even(&rows);

        for (y, row) in rows.iter().enumerate() {
            for (x, &light) in row.iter().enumerate() {
                let (is_in, is_across, is_down) = (
                    (10..50).contains(&x) && (10..34).contains(&y),
                    (18..42).contains(&x),
                    (18..26).contains(&y),
                );

                if !is_in {
                    assert_eq!(light, 0, "outside, at {x}, {y}");
                } else if is_across || is_down {
                    assert_eq!(light, 255, "inside, at {x}, {y}");
                }
            }
        }

        let corner: Vec<u32> = (10..18).flat_map(|y| rows[y][10..18].to_vec()).collect();
        assert_eq!((corner[0], corner[63]), (0, 255));
        assert!(corner.iter().filter(|&&light| light > 0 && light < 255).count() >= 8, "{corner:?}");
    }

    /// The mark of a chosen row is 3 pixels wide at 100%.
    #[test]
    fn a_shape_smaller_than_its_corners_stays_in_its_area() {
        let white = Brush::new(0xFFFFFF);

        for (width, height) in [(3, 18), (3, 12), (1, 1), (2, 9), (40, 3), (0, 5), (5, -1)] {
            let rows = shape(60, 40, |canvas| canvas.rounded(Rect::at(10, 10, width, height), 8, &white));
            let lit = |x: usize, y: usize| rows[y][x] > 0;

            for (x, y) in (0..60).flat_map(|x| (0..40).map(move |y| (x, y))) {
                let is_in = (10..10 + width).contains(&(x as i32)) && (10..10 + height).contains(&(y as i32));
                assert!(is_in || !lit(x, y), "{width} x {height}, at {x}, {y}");
            }

            if width > 0 && height > 0 {
                assert_eq!(
                    rows[10 + height as usize / 2][10 + width as usize / 2],
                    255,
                    "{width} x {height}"
                );
            }
        }
    }

    #[test]
    fn a_ring_leaves_its_inside_alone() {
        for (radius, width) in [(8, 2), (5, 1), (20, 3)] {
            let rows = shape(60, 44, |canvas| {
                canvas.fill(Rect::at(0, 0, 60, 44), &Brush::new(0x404040));
                canvas.ring(Rect::at(10, 10, 40, 24), radius, width, 0xFFFFFF);
            });
            assert_even(&rows);
            assert_eq!((rows[9][30], rows[10][30], rows[22][9]), (0x40, 255, 0x40));
            // There is only a straight edge where the corners leave room for it.
            assert!(rows[22][10] == 255 || radius > 12);
            let edge = 10 + width as usize;
            assert_eq!((rows[edge - 1][30], rows[edge][30], rows[22][30]), (255, 0x40, 0x40));
            assert_eq!(rows[10][10], 0x40);
            assert!(rows.iter().flatten().any(|&light| light > 0x40 && light < 255));
        }
    }

    #[test]
    fn colors_are_turned_around_for_gdi() {
        assert_eq!(color_ref(0x123456), COLORREF(0x563412));
    }

    /// The text as Windows draws it in so many pixels.
    fn shown(font: HGDIOBJ, text: &[u16], width: i32, fit: Fit) -> String {
        // Windows may write four units more than it was given.
        let mut text = [text, &[0; 4]].concat();
        let length = text.len() - 4;

        // SAFETY: the text has the room Windows asks for, and the font outlives
        // the context.
        unsafe {
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, font);
            let mut area = RECT { right: width, bottom: 20, ..Default::default() };
            let flags = fit.flags() | DT_MODIFYSTRING;
            let room = std::slice::from_raw_parts_mut(text.as_mut_ptr(), length);
            DrawTextW(dc, room, &mut area, flags);
            let _ = DeleteDC(dc);
        }

        let end = text.iter().position(|&unit| unit == 0).unwrap_or(text.len());
        String::from_utf16_lossy(&text[..end])
    }

    fn drawn(text: &str, width: i32, fit: Fit) -> String {
        shown(Font::new("Segoe UI", 15, 400).0.into(), &units(text), width, fit)
    }

    /// Windows gives up on "..." in the middle when only a few pixels are
    /// missing, or when the last folder alone is too wide.
    #[test]
    fn a_path_never_loses_letters_without_a_sign() {
        let font = Font::new("Segoe UI", 12, 400);

        for path in [r"C:\Users\Someone\Documents\project0", r"C:\Projects", r"\\server\share\folder"] {
            for fit in [Fit::LeftPath, Fit::RightPath] {
                let texts = texts(|| {
                    // SAFETY: the context is deleted before the font in it.
                    unsafe {
                        let dc = CreateCompatibleDC(None);
                        SelectObject(dc, font.0.into());
                        (40..250).for_each(|width| Canvas(dc).text(path, Rect::at(0, 0, width, 20), fit, 0));
                        let _ = DeleteDC(dc);
                    }
                });

                let wrong: Vec<&Drawn> = texts.iter().filter(|text| text.is_cut_off()).collect();
                assert!(wrong.is_empty(), "{} of {}, such as {:?}", wrong.len(), texts.len(), wrong[0]);
            }
        }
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
