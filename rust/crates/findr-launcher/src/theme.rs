//! Which colors the windows have, the brushes made of them, and the fonts.

use findr_core::palette::Palette;
use findr_core::settings::{Settings, Theme as Choice};
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
use windows::core::{PCWSTR, w};

use crate::gdi::{Brush, Font, color_ref};

/// The colors the settings ask for, or Windows.
pub(crate) fn palette(settings: &Settings) -> Palette {
    Palette::new(match settings.theme {
        Choice::Dark => true,
        Choice::Light => false,
        Choice::System => personal(w!("AppsUseLightTheme")) == Some(0),
    })
}

/// Round corners, a thin border and a dark or light frame. Windows 10 does
/// not know the first two and leaves the window square.
pub(crate) fn style(window: HWND, palette: &Palette) {
    let set = |attribute: DWMWINDOWATTRIBUTE, value: i32| {
        // SAFETY: each of these attributes is four bytes long.
        let _ = unsafe { DwmSetWindowAttribute(window, attribute, (&raw const value).cast(), 4) };
    };

    set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
    set(DWMWA_BORDER_COLOR, color_ref(palette.edge).0 as i32);
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, palette.is_dark.into());
}

/// Whether the taskbar is light. It has a setting of its own.
pub(crate) fn taskbar_is_light() -> bool {
    personal(w!("SystemUsesLightTheme")) == Some(1)
}

#[cfg(test)]
thread_local! {
    /// What a test has in place of the setting of the PC it runs on.
    pub(crate) static MAY_MOVE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(Some(true)) };
}

/// Whether anything may move: "Animation effects" in the settings of Windows.
pub(crate) fn may_move() -> bool {
    #[cfg(test)]
    if let Some(may_move) = MAY_MOVE.get() {
        return may_move;
    }

    let mut is_on = 0i32;
    // SAFETY: the answer takes the four bytes there is room for.
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut is_on).cast()),
            Default::default(),
        )
    };
    asked.is_ok() && is_on != 0
}

pub(crate) fn personal(name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = 4;

    // SAFETY: the value is asked for as the four bytes there is room for.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    (read == ERROR_SUCCESS).then_some(value)
}

/// A palette, and brushes for what is painted often.
pub(crate) struct Theme {
    pub(crate) palette: Palette,
    pub(crate) background: Brush,
    pub(crate) foot: Brush,
    pub(crate) page: Brush,
    pub(crate) side: Brush,
    pub(crate) field: Brush,
    pub(crate) key: Brush,
    pub(crate) line: Brush,
    pub(crate) selection: Brush,
    pub(crate) lit: Brush,
    pub(crate) border: Brush,
    pub(crate) ink: Brush,
    pub(crate) on_ink: Brush,
    pub(crate) placeholder: Brush,
}

impl Theme {
    pub(crate) fn new(palette: Palette) -> Self {
        Self {
            background: Brush::new(palette.background),
            foot: Brush::new(palette.foot),
            page: Brush::new(palette.page),
            side: Brush::new(palette.side),
            field: Brush::new(palette.field),
            key: Brush::new(palette.key),
            line: Brush::new(palette.line),
            selection: Brush::new(palette.selection),
            lit: Brush::new(palette.lit),
            border: Brush::new(palette.border),
            ink: Brush::new(palette.ink),
            on_ink: Brush::new(palette.on_ink),
            placeholder: Brush::new(palette.placeholder),
            palette,
        }
    }
}

/// Signs of the icon font, at the same places in Windows 10's and 11's.
pub(crate) mod glyph {
    pub(crate) const SEARCH: &str = "\u{E721}";
    pub(crate) const SETTINGS: &str = "\u{E713}";
    pub(crate) const GLOBE: &str = "\u{E774}";
    pub(crate) const COMMAND: &str = "\u{E756}";
    pub(crate) const CALCULATOR: &str = "\u{E8EF}";
    pub(crate) const CHECK: &str = "\u{E73E}";
    pub(crate) const DOWN: &str = "\u{E70D}";
    /// An exclamation mark in a circle.
    pub(crate) const ERROR: &str = "\u{E783}";
    pub(crate) const CLOSE: &str = "\u{E8BB}";
}

pub(crate) struct Fonts {
    pub(crate) query: Font,
    pub(crate) query_compact: Font,
    /// The name in a row, and what is bold in it.
    pub(crate) name: Font,
    pub(crate) name_bold: Font,
    pub(crate) row: Font,
    pub(crate) row_bold: Font,
    pub(crate) small: Font,
    pub(crate) glyph: Font,
    pub(crate) glyph_large: Font,
    pub(crate) glyph_small: Font,
}

impl Fonts {
    pub(crate) fn new(dpi: i32) -> Self {
        let faces = Faces::new(dpi);

        Self {
            query: faces.display(13.0, NORMAL),
            query_compact: faces.text(11.0, NORMAL),
            name: faces.text(10.5, NORMAL),
            name_bold: faces.text(10.5, SEMIBOLD),
            row: faces.text(9.5, NORMAL),
            row_bold: faces.text(9.5, SEMIBOLD),
            small: faces.text(8.5, NORMAL),
            glyph: faces.icons(12.0, NORMAL),
            glyph_large: faces.icons(15.0, NORMAL),
            glyph_small: faces.icons(10.0, NORMAL),
        }
    }
}

pub(crate) const NORMAL: i32 = 400;
pub(crate) const SEMIBOLD: i32 = 600;

/// The families of this version of Windows, for fonts of a size in points.
pub(crate) struct Faces {
    dpi: i32,
    names: [&'static str; 3],
}

impl Faces {
    pub(crate) fn new(dpi: i32) -> Self {
        const WINDOWS_11: u32 = 22000;

        let names = if windows_build() >= WINDOWS_11 {
            ["Segoe UI Variable Display", "Segoe UI Variable Text", "Segoe Fluent Icons"]
        } else {
            ["Segoe UI", "Segoe UI", "Segoe MDL2 Assets"]
        };
        Self { dpi, names }
    }

    pub(crate) fn display(&self, points: f64, weight: i32) -> Font {
        Font::new(self.names[0], self.height(points), weight)
    }

    pub(crate) fn text(&self, points: f64, weight: i32) -> Font {
        Font::new(self.names[1], self.height(points), weight)
    }

    pub(crate) fn icons(&self, points: f64, weight: i32) -> Font {
        Font::smooth(self.names[2], self.height(points), weight)
    }

    fn height(&self, points: f64) -> i32 {
        (points * f64::from(self.dpi) / 72.0).round_ties_even() as i32
    }
}

/// The real build number; `GetVersionEx` tells programs without a manifest an
/// older one.
pub(crate) fn windows_build() -> u32 {
    let mut version =
        OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    // SAFETY: the structure says how big it is.
    let _ = unsafe { RtlGetVersion(&mut version) };
    version.dwBuildNumber
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gdi::tests::{is_grey, pixels};
    use crate::gdi::{Canvas, Fit};
    use findr_core::placement::Rect;
    use windows::Win32::Graphics::Gdi::{SetBkMode, TRANSPARENT};

    /// Without the colors of ClearType, a sign is still about as strong as
    /// with them.
    #[test]
    fn a_sign_has_weight_and_no_color() {
        const SIZE: i32 = 64;
        const WHITE: u32 = 0xFFFFFF;
        let area = Rect::at(0, 0, SIZE, SIZE);

        let signs = [
            (glyph::SEARCH, 15.0),
            (glyph::SETTINGS, 12.0),
            (glyph::ERROR, 11.0),
            (glyph::GLOBE, 10.0),
            (glyph::COMMAND, 10.0),
            (glyph::CALCULATOR, 10.0),
            (glyph::DOWN, 8.0),
            (glyph::CLOSE, 8.0),
        ];

        for dpi in [96, 120, 144, 192] {
            let faces = Faces::new(dpi);

            for (sign, points) in signs {
                for (color, ground) in
                    [(0x111111, WHITE), (0x5F5F5F, WHITE), (0x8A8A8A, WHITE), (0xFAFAFA, 0), (0xA8A8A8, 0)]
                {
                    let drawn = |draw: &dyn Fn(Canvas)| {
                        pixels(SIZE, SIZE, |dc| {
                            // SAFETY: the context is that of the picture.
                            unsafe { SetBkMode(dc, TRANSPARENT) };
                            Canvas(dc).fill(area, &Brush::new(ground));
                            draw(Canvas(dc));
                        })
                    };
                    let weight = |pixels: &[u32]| -> u32 {
                        let green = |color: u32| color >> 8 & 0xFF;
                        pixels.iter().map(|&pixel| green(pixel).abs_diff(green(ground))).sum()
                    };

                    let grey = drawn(&|canvas| canvas.sign(&faces.icons(points, NORMAL), sign, area, color));
                    let colored = drawn(&|canvas| {
                        canvas.font(&Font::new(faces.names[2], faces.height(points), NORMAL));
                        canvas.text(sign, area, Fit::Center, color);
                    });

                    let what = format!("{sign:?}, {points} points at {dpi}, {color:06X}");
                    assert!(grey.iter().all(|&pixel| is_grey(pixel)), "{what} has a color");
                    let (grey, colored) = (weight(&grey), weight(&colored));
                    assert!(colored > 0 && grey * 4 >= colored * 3, "{what}: {grey} of {colored}");
                }
            }
        }
    }
}
