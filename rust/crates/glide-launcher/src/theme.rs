//! The colors of the window, the brushes made of them, and its fonts.

use glide_core::settings::Theme as Choice;
use glide_core::{accent, settings::Settings};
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

/// Colors as 0xRRGGBB. Dark is close to black, as Windows 11's own surfaces
/// are; what lies higher is a little lighter, not outlined.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Palette {
    pub(crate) is_dark: bool,
    pub(crate) background: u32,
    pub(crate) surface: u32,
    pub(crate) raised: u32,
    pub(crate) selection: u32,
    /// Divides, and says nothing: it is hard to see. The line around a field is
    /// `dim`.
    pub(crate) border: u32,
    pub(crate) ink: u32,
    pub(crate) dim: u32,
    /// For signs, and for what cannot be used. Too faint for text.
    pub(crate) placeholder: u32,
    pub(crate) warning: u32,
    pub(crate) accent: u32,
    /// The accent laid thinly over the background.
    pub(crate) accent_soft: u32,
}

/// What the pointer does with something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Touch {
    None,
    Hovered,
    Pressed,
}

impl Palette {
    pub(crate) fn of(settings: &Settings) -> Self {
        let is_dark = match settings.theme {
            Choice::Dark => true,
            Choice::Light => false,
            Choice::System => personal(w!("AppsUseLightTheme")) == Some(0),
        };

        Self::new(is_dark, accent::find(&settings.accent))
    }

    fn new(is_dark: bool, chosen: &accent::Accent) -> Self {
        if is_dark {
            Self {
                is_dark,
                background: 0x0C0C0E,
                surface: 0x111114,
                raised: 0x19191D,
                selection: 0x1E1E23,
                border: 0x26262C,
                ink: 0xF2F2F4,
                dim: 0x8C8C95,
                placeholder: 0x6B6B73,
                warning: 0xF87171,
                accent: chosen.dark,
                accent_soft: accent::mix(chosen.dark, 0x0C0C0E, 0.2),
            }
        } else {
            Self {
                is_dark,
                background: 0xFFFFFF,
                surface: 0xF6F6F8,
                raised: 0xEFEFF2,
                selection: 0xEDF1F5,
                border: 0xE2E2E6,
                ink: 0x141416,
                dim: 0x6B6B73,
                placeholder: 0x8A8A92,
                warning: 0xB91C1C,
                accent: chosen.light,
                accent_soft: accent::mix(chosen.light, 0xFFFFFF, 0.1),
            }
        }
    }

    /// A color with ink laid thinly over it while the pointer is there, and more
    /// of it while the button is down. The accent takes more before it shows.
    ///
    /// Text on it is in ink: a fainter one would be too close to it.
    pub(crate) fn shaded(&self, color: u32, touch: Touch) -> u32 {
        let share = match touch {
            Touch::None => return color,
            Touch::Hovered => 0.05,
            Touch::Pressed => 0.1,
        };

        accent::mix(self.ink, color, if color == self.accent { 2.0 * share } else { share })
    }

    /// Round corners, a thin border and a dark or light frame. Windows 10 does
    /// not know the first two and leaves the window square.
    pub(crate) fn style(&self, window: HWND) {
        let set = |attribute: DWMWINDOWATTRIBUTE, value: i32| {
            // SAFETY: each of these attributes is four bytes long.
            let _ = unsafe { DwmSetWindowAttribute(window, attribute, (&raw const value).cast(), 4) };
        };

        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
        set(DWMWA_BORDER_COLOR, color_ref(self.border).0 as i32);
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, self.is_dark.into());
    }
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

fn personal(name: PCWSTR) -> Option<u32> {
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

/// A palette with its brushes.
pub(crate) struct Theme {
    pub(crate) palette: Palette,
    pub(crate) background: Brush,
    pub(crate) surface: Brush,
    pub(crate) raised: Brush,
    pub(crate) selection: Brush,
    pub(crate) border: Brush,
    pub(crate) accent: Brush,
    pub(crate) accent_soft: Brush,
    pub(crate) thumb: Brush,
}

impl Theme {
    pub(crate) fn new(palette: Palette) -> Self {
        Self {
            background: Brush::new(palette.background),
            surface: Brush::new(palette.surface),
            raised: Brush::new(palette.raised),
            selection: Brush::new(palette.selection),
            border: Brush::new(palette.border),
            accent: Brush::new(palette.accent),
            accent_soft: Brush::new(palette.accent_soft),
            thumb: Brush::new(palette.placeholder),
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
    pub(crate) const CLOSE: &str = "\u{E8BB}";
    pub(crate) const MINIMIZE: &str = "\u{E921}";
}

pub(crate) struct Fonts {
    pub(crate) query: Font,
    pub(crate) query_compact: Font,
    pub(crate) name: Font,
    pub(crate) row: Font,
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
            name: faces.text(10.5, SEMIBOLD),
            row: faces.text(9.5, NORMAL),
            small: faces.text(8.5, NORMAL),
            glyph: faces.icons(12.0),
            glyph_large: faces.icons(15.0),
            glyph_small: faces.icons(10.0),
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
        self.font(0, points, weight)
    }

    pub(crate) fn text(&self, points: f64, weight: i32) -> Font {
        self.font(1, points, weight)
    }

    pub(crate) fn icons(&self, points: f64) -> Font {
        self.font(2, points, NORMAL)
    }

    fn font(&self, family: usize, points: f64, weight: i32) -> Font {
        let height = (points * f64::from(self.dpi) / 72.0).round_ties_even() as i32;
        Font::new(self.names[family], height, weight)
    }
}

/// The real build number; `GetVersionEx` tells programs without a manifest an
/// older one.
fn windows_build() -> u32 {
    let mut version =
        OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    // SAFETY: the structure says how big it is.
    let _ = unsafe { RtlGetVersion(&mut version) };
    version.dwBuildNumber
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The contrast of two colors after WCAG, from 1 to 21.
    fn contrast(one: u32, other: u32) -> f64 {
        let light = |color: u32| {
            let part = |shift: u32, share: f64| {
                let part = f64::from(color >> shift & 0xFF) / 255.0;
                share * if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
            };
            part(16, 0.2126) + part(8, 0.7152) + part(0, 0.0722) + 0.05
        };
        let (one, other) = (light(one), light(other));
        one.max(other) / one.min(other)
    }

    #[test]
    fn every_pair_can_be_read() {
        for is_dark in [true, false] {
            for chosen in &accent::ALL {
                let colors = Palette::new(is_dark, chosen);
                let Palette { background, surface, raised, selection, ink, dim, accent, accent_soft, .. } =
                    colors;
                let check = |least: f64, what: &str, color: u32, ground: u32| {
                    let found = contrast(color, ground);
                    let name = chosen.name;
                    assert!(
                        found >= least,
                        "{what}, {name}, dark {is_dark}: {color:06X} on {ground:06X} {found:.2}"
                    );
                };
                let text = |what, color, ground| check(4.5, what, color, ground);
                let line = |what, color, ground| check(3.0, what, color, ground);

                for ground in [background, surface, raised, selection] {
                    text("text", ink, ground);
                    text("faint text", dim, ground);
                    text("accent", accent, ground);
                }

                for ground in [background, surface] {
                    text("an error", colors.warning, ground);
                }

                for ground in [background, surface, raised] {
                    line("the line around a field", dim, ground);
                    line("the focus", accent, ground);
                }

                for touch in [Touch::Hovered, Touch::Pressed] {
                    for ground in [background, raised, selection, accent_soft] {
                        assert_ne!(colors.shaded(ground, touch), ground);
                        text("text under the pointer", ink, colors.shaded(ground, touch));
                    }

                    text("the main button", background, colors.shaded(accent, touch));
                    line("a lit sign", accent, colors.shaded(accent_soft, touch));
                }

                text("the main button", background, colors.shaded(accent, Touch::None));
                text("a lit field", accent, accent_soft);
                line("the mark of a list", colors.placeholder, background);
            }
        }
    }
}
