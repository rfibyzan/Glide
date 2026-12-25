//! The window as a sheet of glass. Windows blurs what is behind it, and each
//! pixel of the window says how much of that shows through.

use findr_core::palette::Palette;
use findr_core::placement::Rect;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_TRANSITIONS_FORCEDISABLED,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{BitBlt, HDC, SRCCOPY};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::WindowsAndMessaging::{
    DI_NORMAL, DefWindowProcW, DrawIconEx, GWL_STYLE, GetWindowLongPtrW, HICON, MINMAXINFO,
    SPI_GETHIGHCONTRAST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW, WM_GETMINMAXINFO, WM_NCACTIVATE, WM_NCCALCSIZE,
    WS_CAPTION,
};
use windows::core::w;

use crate::gdi::{Picture, Sheet};
use crate::theme::{personal, windows_build};

/// An icon and where it goes.
pub(crate) struct Placed(pub(crate) HICON, pub(crate) Rect);

/// How many rows of the window are made clear at a time.
const ROWS: i32 = 32;

/// What makes a painted window clear.
pub(crate) struct Glass {
    /// The next rows, on their way to the window.
    sheet: Sheet,
    surface: u8,
    /// By how far a pixel is from the surface: how solid it is, and how much of
    /// the surface goes out of it.
    clear: [(u8, u8); 256],
    /// What was under an icon.
    under: Vec<u32>,
}

impl Glass {
    pub(crate) fn new(palette: &Palette) -> Self {
        // As clear as it can be with small text still easy to read on white,
        // black and anything else.
        let own = if palette.is_dark { 0.65 } else { 0.5 };
        let (surface, ink) = (palette.background as u8, palette.ink as u8);
        let clear = std::array::from_fn(|far| {
            let solid = (far as f64 / f64::from(surface.abs_diff(ink))).min(1.0);
            let clear = (1.0 - solid) * (1.0 - own);
            ((255.0 * (1.0 - clear)).round() as u8, (f64::from(surface) * clear).round() as u8)
        });
        Self { sheet: Sheet::new(0, 0), surface, clear, under: Vec::new() }
    }

    /// Copies a part of a window to the screen, with its icons, which are not
    /// in the picture yet.
    pub(crate) fn show(&mut self, target: HDC, picture: &Picture, part: Rect, icons: &[Placed]) {
        if part.width() <= 0 || part.height() <= 0 {
            return;
        }

        if self.sheet.width < part.right {
            self.sheet = Sheet::new(part.right, ROWS);
        }

        for top in (part.top..part.bottom).step_by(ROWS as usize) {
            let rows = Rect { top, bottom: part.bottom.min(top + ROWS), ..part };
            picture.copy(self.sheet.dc, (part.left, 0), rows);
            self.make_clear(rows);

            for Placed(icon, area) in icons {
                if area.overlaps(rows) {
                    self.icon(*icon, Rect { top: area.top - top, bottom: area.bottom - top, ..*area });
                }
            }

            let (width, height) = (rows.width(), rows.height());
            // SAFETY: both contexts are there for the call.
            let _ = unsafe {
                BitBlt(target, part.left, top, width, height, Some(self.sheet.dc), part.left, 0, SRCCOPY)
            };
        }
    }

    fn make_clear(&mut self, rows: Rect) {
        let (width, surface, clear) = (self.sheet.width as usize, self.surface, &self.clear);
        let columns = rows.left as usize..rows.right as usize;
        let look = |pixel: u32| {
            let [blue, green, red, _] = pixel.to_le_bytes();
            let far = |part: u8| part.abs_diff(surface);
            let (alpha, out) = clear[far(blue).max(far(green)).max(far(red)) as usize];
            let less = |part: u8| part.saturating_sub(out);
            u32::from_le_bytes([less(blue), less(green), less(red), alpha])
        };
        // Most pixels are like the one before.
        let mut last = (0, look(0));

        for row in self.sheet.pixels().chunks_mut(width).take(rows.height() as usize) {
            for pixel in &mut row[columns.clone()] {
                if *pixel != last.0 {
                    last = (*pixel, look(*pixel));
                }

                *pixel = last.1;
            }
        }
    }

    /// Draws an icon on the clear rows, where Windows also counts how solid the
    /// result is. It does not for an old icon, which has a mask and no alpha:
    /// all that such an icon changes is solid.
    fn icon(&mut self, icon: HICON, area: Rect) {
        let (width, size) = (self.sheet.width as usize, area.width());
        let columns = area.left.max(0) as usize..area.right.clamp(0, self.sheet.width) as usize;
        let rows = area.top.max(0) as usize..area.bottom.clamp(0, ROWS) as usize;
        let places = || rows.clone().flat_map(|row| columns.clone().map(move |column| row * width + column));

        let Self { sheet, under, .. } = self;
        let pixels = sheet.pixels();

        if pixels.is_empty() {
            return;
        }

        under.clear();
        under.extend(places().map(|place| pixels[place]));
        // SAFETY: the context is there for the call.
        let _ = unsafe { DrawIconEx(sheet.dc, area.left, area.top, icon, size, size, 0, None, DI_NORMAL) };
        let pixels = sheet.pixels();

        for (place, &before) in places().zip(under.iter()) {
            let pixel = &mut pixels[place];

            if *pixel >> 24 == 0 {
                *pixel = if *pixel == before & 0xFF_FFFF { before } else { *pixel | 0xFF00_0000 };
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    /// What a test has in place of the Windows it runs on.
    pub(crate) static IS_POSSIBLE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(Some(false)) };
}

/// Whether Windows shows any glass: 11 since 22H2, unless the user turned it off.
pub(crate) fn is_possible() -> bool {
    const WINDOWS_11_22H2: u32 = 22621;

    #[cfg(test)]
    if let Some(is_possible) = IS_POSSIBLE.get() {
        return is_possible;
    }

    windows_build() >= WINDOWS_11_22H2
        && personal(w!("EnableTransparency")) != Some(0)
        && !has_contrast_theme()
}

fn has_contrast_theme() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut contrast = HIGHCONTRASTW { cbSize: size, ..Default::default() };
    // SAFETY: the structure says how big it is.
    let asked = unsafe {
        let contrast = (&raw mut contrast).cast();
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, Some(contrast), Default::default())
    };
    asked.is_ok() && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Has Windows blur what is behind a window, or not any more. That takes a
/// window with a frame, which `answer` hides.
pub(crate) fn dress(window: HWND, is_glass: bool) {
    let (edge, kind) = if is_glass { (-1, DWMSBT_TRANSIENTWINDOW) } else { (0, DWMSBT_NONE) };
    let edges = MARGINS { cxLeftWidth: edge, cxRightWidth: edge, cyTopHeight: edge, cyBottomHeight: edge };

    // SAFETY: the window belongs to this thread, and each attribute is four
    // bytes long.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_STYLE);
        let frame = WS_CAPTION.0 as isize;
        SetWindowLongPtrW(window, GWL_STYLE, if is_glass { style | frame } else { style & !frame });
        let flags = SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER;
        let _ = SetWindowPos(window, None, 0, 0, 0, 0, flags);

        let set = |attribute, value: i32| {
            let _ = DwmSetWindowAttribute(window, attribute, (&raw const value).cast(), 4);
        };
        // Windows with a frame grow into view, which takes its time.
        set(DWMWA_TRANSITIONS_FORCEDISABLED, is_glass.into());
        set(DWMWA_SYSTEMBACKDROP_TYPE, kind.0);
        let _ = DwmExtendFrameIntoClientArea(window, &edges);
    }

    if is_glass {
        look_active(window);
    }
}

/// Windows does not blur behind a window that is not active. The bars are not
/// while the keyboard is elsewhere, so a window of glass always says it is.
fn look_active(window: HWND) -> LRESULT {
    // SAFETY: there is no frame to be painted, which is what -1 says.
    unsafe { DefWindowProcW(window, WM_NCACTIVATE, WPARAM(1), LPARAM(-1)) }
}

/// What a window of glass answers Windows.
pub(crate) fn answer(window: HWND, message: u32, lparam: LPARAM) -> Option<LRESULT> {
    match message {
        // All of it is ours, and none is the frame.
        WM_NCCALCSIZE => Some(LRESULT(0)),
        WM_NCACTIVATE => Some(look_active(window)),
        // A window with a frame is at least as high as a title, and a bar is
        // not.
        WM_GETMINMAXINFO => {
            // SAFETY: this message comes with that structure.
            unsafe { (*(lparam.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 1, y: 1 } };
            Some(LRESULT(0))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use findr_core::settings::{Settings, Theme};
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, ICONINFO};

    use super::*;
    use crate::gdi::Brush;
    use crate::gdi::tests::clear_pixels;
    use crate::launcher::tests::launcher;

    const SIDE: i32 = 80;

    /// The pixels of a window on glass, which is empty but for these icons.
    fn shown(palette: &Palette, ink: Rect, icons: &[Placed]) -> Vec<u32> {
        let all = Rect::at(0, 0, SIDE, SIDE);
        clear_pixels(SIDE, SIDE, |dc| {
            let mut picture = Picture::default();
            picture.draw(dc, (SIDE, SIDE), all, |canvas, _| {
                canvas.fill(all, &Brush::new(palette.background));
                canvas.fill(ink, &Brush::new(palette.ink));
            });
            Glass::new(palette).show(dc, &picture, all, icons);
        })
    }

    fn at(pixels: &[u32], x: i32, y: i32) -> u32 {
        pixels[(y * SIDE + x) as usize]
    }

    /// Text is as solid as before, and the surface lets a part of the rest
    /// through. Below the first rows it is no different.
    #[test]
    fn only_the_surface_is_clear() {
        for (is_dark, alpha) in [(true, 166), (false, 128)] {
            let palette = Palette::new(is_dark);
            let pixels = shown(&palette, Rect::at(10, 20, 30, 50), &[]);
            let surface = (palette.background & 0xFF) * alpha / 255;

            for y in 0..SIDE {
                assert_eq!(at(&pixels, 20, y) == palette.ink | 0xFF00_0000, (20..70).contains(&y), "{y}");
                let clear = at(&pixels, 60, y);
                assert_eq!(clear >> 24, alpha, "{y}");
                assert!((clear & 0xFF).abs_diff(surface) <= 1, "{clear:X}");
            }
        }
    }

    /// On a chosen row too. Windows' own glass takes most of the light out of
    /// what is behind it, or puts some in: this is what it made of white and
    /// black on Windows 11 25H2.
    #[test]
    fn small_text_can_be_read_over_anything() {
        let light = |grey: f64| match grey / 255.0 {
            part if part <= 0.04045 => part / 12.92 + 0.05,
            part => ((part + 0.055) / 1.055).powf(2.4) + 0.05,
        };

        for (is_dark, behind) in [(true, [55.0, 145.0]), (false, [133.0, 225.0])] {
            let palette = Palette::new(is_dark).on_glass();
            let glass = Glass::new(&palette);

            for (behind, ground) in behind.into_iter().flat_map(|behind| {
                [palette.background, palette.selection].map(|ground| (behind, ground as u8))
            }) {
                let look = |color: u8| {
                    let (alpha, out) = glass.clear[color.abs_diff(glass.surface) as usize];
                    light(f64::from(color - out) + behind * f64::from(255 - alpha) / 255.0)
                };
                let (text, ground) = (look(palette.dim as u8), look(ground));
                let contrast = text.max(ground) / text.min(ground);
                assert!(contrast >= 4.5, "{is_dark}, {behind}, {ground}: {contrast:.2}");
            }
        }
    }

    /// Four columns: solid white, half of white, black, nothing.
    fn icon(has_alpha: bool) -> HICON {
        const SMALL: usize = 32;
        let column = |at: usize| at % SMALL / 8;
        let colors: Vec<u32> = (0..SMALL * SMALL)
            .map(|at| match column(at) {
                0 => 0xFFFF_FFFF,
                1 => 0x80FF_FFFF,
                2 => 0xFF00_0000,
                _ => 0,
            })
            .map(|color| if has_alpha { color } else { color & 0xFF_FFFF })
            .collect();
        let mask: Vec<u8> = (0..SMALL * SMALL / 8).map(|byte| if byte % 4 == 3 { 0xFF } else { 0 }).collect();

        // SAFETY: the bitmaps are copied, and are of the size told.
        unsafe {
            let side = SMALL as i32;
            let color = CreateBitmap(side, side, 1, 32, Some(colors.as_ptr().cast()));
            let mask = CreateBitmap(side, side, 1, 1, Some(mask.as_ptr().cast()));
            let parts = ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: color, ..Default::default() };
            let icon = CreateIconIndirect(&parts).unwrap();
            let _ = DeleteObject(color.into());
            let _ = DeleteObject(mask.into());
            icon
        }
    }

    /// What is white in an icon would be as clear as a white window, if it
    /// were drawn as text is. Old icons have a mask and no alpha.
    #[test]
    fn an_icon_is_as_solid_as_it_is_elsewhere() {
        for (is_dark, has_alpha) in [(true, true), (true, false), (false, true), (false, false)] {
            let palette = Palette::new(is_dark);
            let icon = icon(has_alpha);
            // Over the seam between the first rows and the next, and once larger.
            let icons = [Placed(icon, Rect::at(4, 14, 32, 32)), Placed(icon, Rect::at(40, 10, 40, 40))];
            let pixels = shown(&palette, Rect::default(), &icons);
            let clear = at(&pixels, 1, 1);
            let half = if has_alpha { 255 - (255 - (clear >> 24)) * 127 / 255 } else { 255 };

            for y in 14..46 {
                let look = |x| at(&pixels, 4 + x, y);
                assert_eq!((look(3), look(19)), (0xFFFF_FFFF, 0xFF00_0000), "{is_dark}, {has_alpha}, {y}");
                assert!((look(11) >> 24).abs_diff(half) <= 1, "{:X}, not {half}", look(11));
                assert_eq!(look(28), clear);
            }

            assert_eq!((at(&pixels, 44, 48), at(&pixels, 78, 48)), (0xFFFF_FFFF, clear));
            assert_eq!((at(&pixels, 10, 47), at(&pixels, 60, 51)), (clear, clear));
            // SAFETY: nothing draws it any more.
            unsafe { DestroyIcon(icon).unwrap() };
        }
    }

    #[test]
    fn it_is_glass_where_windows_has_it_and_the_settings_ask_for_it() {
        for (is_possible, glass) in [(true, true), (true, false), (false, true), (false, false)] {
            IS_POSSIBLE.set(Some(is_possible));
            let it = launcher(Settings { glass, theme: Theme::Dark, ..Settings::default() });
            it.apply_theme();
            assert_eq!(it.glass.borrow().is_some(), is_possible && glass);

            // Windows' switch goes the other way while Findr runs.
            IS_POSSIBLE.set(Some(!is_possible));
            it.apply_theme();
            assert_eq!(it.glass.borrow().is_some(), !is_possible && glass);
        }
    }

    /// Windows only blurs behind a window with a frame, and makes that at least
    /// as high as a title. A bar is less high, and shows no frame.
    #[test]
    fn a_window_stays_as_it_is() {
        IS_POSSIBLE.set(Some(true));
        let it = launcher(Settings::default());
        let style = |window| {
            // SAFETY: it only reads a number.
            unsafe { GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_CAPTION.0 }
        };
        let limits = || {
            let mut limits = MINMAXINFO { ptMinTrackSize: POINT { x: 136, y: 39 }, ..Default::default() };
            let answer = it.handle(WM_GETMINMAXINFO, WPARAM(0), LPARAM(&raw mut limits as isize));
            (answer, limits.ptMinTrackSize.y)
        };
        assert_eq!((style(it.window), limits()), (0, (None, 39)));
        assert_eq!(it.handle(WM_NCCALCSIZE, WPARAM(1), LPARAM(0)), None);

        it.apply_theme();
        assert_eq!((style(it.window), limits()), (WS_CAPTION.0, (Some(LRESULT(0)), 1)));
        assert_eq!(it.handle(WM_NCCALCSIZE, WPARAM(1), LPARAM(0)), Some(LRESULT(0)));

        IS_POSSIBLE.set(Some(false));
        it.apply_theme();
        assert_eq!((style(it.window), limits()), (0, (None, 39)));
    }
}
