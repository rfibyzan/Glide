//! The colors both windows are drawn in: black, white and grey only. What has
//! a meaning is told by weight, shape, a sign or words, never by a color.

/// Colors as 0xRRGGBB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub is_dark: bool,
    /// The search window.
    pub background: u32,
    /// The strip with the keys.
    pub foot: u32,
    /// The page of Options, and the frame around it with the list of pages.
    pub page: u32,
    pub side: u32,
    /// A group of rows or a list, and the line around it.
    pub card: u32,
    pub card_line: u32,
    pub button: u32,
    pub field: u32,
    pub key: u32,
    /// The chosen tab, and what it moves in.
    pub tab: u32,
    pub track: u32,
    /// Around buttons, fields, key caps and the chosen tab.
    pub line: u32,
    /// The chosen row, and the chosen page.
    pub selection: u32,
    pub side_selection: u32,
    /// Selected text, the filter in use, a button that is on.
    pub lit: u32,
    /// Divides, and says nothing: it is hard to see.
    pub border: u32,
    /// The edge of the window.
    pub edge: u32,
    /// Text, signs, the focus and solid fills.
    pub ink: u32,
    /// What stands on a solid fill.
    pub on_ink: u32,
    pub dim: u32,
    /// The foot of a field, the mark of a long list, and what cannot be used.
    /// Too faint for text.
    pub placeholder: u32,
}

/// What the pointer does with something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    None,
    Hovered,
    Pressed,
}

impl Palette {
    pub const fn new(is_dark: bool) -> Self {
        if is_dark {
            Self {
                is_dark,
                background: grey(0x0F),
                foot: grey(0x0B),
                page: grey(0x14),
                side: grey(0x0B),
                card: grey(0x1D),
                card_line: grey(0x2D),
                button: grey(0x27),
                field: grey(0x10),
                key: grey(0x1F),
                tab: grey(0x2C),
                track: grey(0x0B),
                line: grey(0x3B),
                selection: grey(0x27),
                side_selection: grey(0x25),
                lit: grey(0x48),
                border: grey(0x24),
                edge: grey(0x3C),
                ink: grey(0xFA),
                on_ink: grey(0x0B),
                dim: grey(0xA8),
                placeholder: grey(0x80),
            }
        } else {
            Self {
                is_dark,
                background: grey(0xFF),
                foot: grey(0xFA),
                page: grey(0xFA),
                side: grey(0xF4),
                card: grey(0xFF),
                card_line: grey(0xE4),
                button: grey(0xFF),
                field: grey(0xFF),
                key: grey(0xFF),
                tab: grey(0xFF),
                track: grey(0xEE),
                line: grey(0xD4),
                selection: grey(0xF0),
                side_selection: grey(0xE6),
                lit: grey(0xDC),
                border: grey(0xEB),
                edge: grey(0xCC),
                ink: grey(0x11),
                on_ink: grey(0xFF),
                dim: grey(0x5F),
                placeholder: grey(0x8A),
            }
        }
    }

    /// The same for a window of glass. What is behind it takes some of the
    /// contrast, which small text cannot spare.
    pub const fn on_glass(self) -> Self {
        Self { dim: if self.is_dark { grey(0xB8) } else { grey(0x58) }, ..self }
    }

    /// A color with ink laid thinly over it while the pointer is there, and more
    /// of it while the button is down. A solid fill gets twice as much of what
    /// stands on it.
    ///
    /// Text on it is in ink: a fainter one would be too close to it.
    pub fn shaded(&self, color: u32, touch: Touch) -> u32 {
        let share = match touch {
            Touch::None => return color,
            Touch::Hovered => 0.05,
            Touch::Pressed => 0.1,
        };

        if color == self.ink { mix(self.on_ink, color, 2.0 * share) } else { mix(self.ink, color, share) }
    }
}

const fn grey(light: u8) -> u32 {
    light as u32 * 0x010101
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
            let colors = Palette::new(is_dark);
            let Palette { background, foot, page, side, card, button, field, key, .. } = colors;
            let Palette { tab, track, selection, side_selection, lit, ink, on_ink, dim, .. } = colors;
            let check = |least: f64, what: &str, color: u32, grounds: &[u32]| {
                for &ground in grounds {
                    let found = contrast(color, ground);
                    assert!(found >= least, "{what}, dark {is_dark}: {color:06X} on {ground:06X} {found:.2}");
                }
            };

            check(4.5, "text", ink, &[background, foot, page, side, card, button, field, key, tab, track]);
            check(4.5, "text", ink, &[selection, side_selection, lit]);
            check(4.5, "faint text", dim, &[background, foot, page, side, card, field, key, track]);
            check(4.5, "faint text", dim, &[selection, side_selection]);
            check(4.5, "text on a solid fill", on_ink, &[ink]);
            check(3.0, "the foot of a field", colors.placeholder, &[background, page, card, field]);

            for touch in [Touch::Hovered, Touch::Pressed] {
                for ground in
                    [background, side, card, button, field, tab, track, selection, side_selection, lit]
                {
                    assert_ne!(colors.shaded(ground, touch), ground);
                    check(4.5, "text under the pointer", ink, &[colors.shaded(ground, touch)]);
                }

                assert_ne!(colors.shaded(ink, touch), ink);
                check(4.5, "text on a solid fill", on_ink, &[colors.shaded(ink, touch)]);
                check(3.0, "a solid fill", colors.shaded(ink, touch), &[page, card, side]);
            }
        }
    }

    #[test]
    fn a_color_can_be_laid_over_another() {
        assert_eq!(mix(0xFFFFFF, 0x000000, 0.5), 0x808080);
        assert_eq!(mix(0x123456, 0xFFFFFF, 1.0), 0x123456);
    }
}
