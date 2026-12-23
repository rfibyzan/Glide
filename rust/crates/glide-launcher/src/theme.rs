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
use windows::core::{PCWSTR, w};

use crate::gdi::{Brush, Font, color_ref};

/// Colors as 0xRRGGBB. Dark is close to black, as Windows 11's own surfaces
/// are; what lies higher is a little lighter, not outlined.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Palette {
    pub(crate) is_dark: bool,
    pub(crate) background: u32,
    surface: u32,
    raised: u32,
    selection: u32,
    border: u32,
    pub(crate) ink: u32,
    pub(crate) dim: u32,
    pub(crate) placeholder: u32,
    pub(crate) accent: u32,
    /// The accent laid thinly over the background.
    accent_soft: u32,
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
                accent: chosen.light,
                accent_soft: accent::mix(chosen.light, 0xFFFFFF, 0.1),
            }
        }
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
