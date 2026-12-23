//! The accent colors on offer, as 0xRRGGBB. Each has a value per theme, picked
//! so that text in it and on it stays readable.

use crate::text;

#[derive(Debug, PartialEq)]
pub struct Accent {
    pub name: &'static str,
    pub label: &'static str,
    pub dark: u32,
    pub light: u32,
}

/// The first one is the default.
pub const ALL: [Accent; 8] = [
    Accent { name: "teal", label: "Teal", dark: 0x2DD4BF, light: 0x0F766E },
    Accent { name: "blue", label: "Blue", dark: 0x60A5FA, light: 0x1D4ED8 },
    Accent { name: "violet", label: "Violet", dark: 0xA78BFA, light: 0x6D28D9 },
    Accent { name: "rose", label: "Rose", dark: 0xFB7185, light: 0xBE123C },
    Accent { name: "orange", label: "Orange", dark: 0xFB923C, light: 0x9A3412 },
    Accent { name: "green", label: "Green", dark: 0x4ADE80, light: 0x166534 },
    Accent { name: "amber", label: "Amber", dark: 0xFBBF24, light: 0x92400E },
    Accent { name: "graphite", label: "Graphite", dark: 0xD4D4D8, light: 0x3F3F46 },
];

/// The accent with this name, or the default for one that is unknown.
pub fn find(name: &str) -> &'static Accent {
    ALL.iter().find(|accent| text::eq_ignore_case(accent.name, name)).unwrap_or(&ALL[0])
}

/// `over` laid over `under` at `amount` opacity.
pub fn mix(over: u32, under: u32, amount: f64) -> u32 {
    let channel = |shift: u32| {
        let part = |color: u32| f64::from(color >> shift & 0xFF);
        let mixed = part(over) * amount + part(under) * (1.0 - amount);
        (mixed.round_ties_even() as u32) << shift
    };

    channel(16) | channel(8) | channel(0)
}
