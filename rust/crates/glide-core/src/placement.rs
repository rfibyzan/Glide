//! Where the launcher and its bars go. Every rectangle is the window at its
//! tallest, so that a spot does not depend on the number of results.

use crate::settings::Placement;

/// A rectangle on screen; `right` and `bottom` are just outside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn at(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self { left, top, right: left + width, bottom: top + height }
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    /// The rectangle without `edge` pixels on every side.
    pub fn inset(&self, edge: i32) -> Self {
        Self {
            left: self.left + edge,
            top: self.top + edge,
            right: self.right - edge,
            bottom: self.bottom - edge,
        }
    }

    pub fn contains(&self, (x, y): (i32, i32)) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    pub fn overlaps(&self, other: Self) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }
}

/// A window at the shares `x` and `y` of the room around it: 0 against the
/// left or top edge, 1 against the right or bottom one.
pub fn place(room: Rect, width: i32, height: i32, x: f64, y: f64) -> Rect {
    let left = room.left + share(x, room.width() - width);
    let top = room.top + share(y, room.height() - height);
    Rect::at(left, top, width, height)
}

/// The shares that put `window` where it is.
pub fn capture(room: Rect, window: Rect) -> (f64, f64) {
    let part = |offset: i32, space: i32| {
        if space == 0 { 0.5 } else { (f64::from(offset) / f64::from(space)).clamp(0.0, 1.0) }
    };

    (
        part(window.left - room.left, room.width() - window.width()),
        part(window.top - room.top, room.height() - window.height()),
    )
}

/// The launcher in a screen's work area, unless placed: a fifth of the way
/// down, or as high as it must be for its last row to be on screen.
pub fn launcher(work: Rect, spot: &Placement, width: i32, height: i32) -> Rect {
    if spot.custom {
        place(work, width, height, spot.x, spot.y)
    } else {
        let top = clamp_top(work, work.top + work.height() / 5, height);
        Rect::at(work.left + (work.width() - width) / 2, top, width, height)
    }
}

/// The scaling, in dots per inch, for a window that must be seen whole: that of
/// its screen, or the largest at which it fits.
pub fn fit_dpi(work: Rect, (width, height): (i32, i32), dpi: i32) -> i32 {
    dpi.min(work.width() * 96 / width).min(work.height() * 96 / height)
}

/// A bar inside a window: in the bottom right corner, unless placed.
pub fn inside(room: Rect, spot: &Placement, width: i32, height: i32) -> Rect {
    let (x, y) = if spot.custom { (spot.x, spot.y) } else { (1.0, 1.0) };
    place(room, width, height, x, y)
}

/// Whether a bar inside a window has its search line at the bottom, with the
/// rows growing upward.
pub fn input_at_bottom(spot: &Placement) -> bool {
    !spot.custom || spot.y >= 0.5
}

/// The bar under a dialog, `gap` below it.
pub fn below(owner: Rect, spot: &Placement, width: i32, height: i32, gap: i32) -> Rect {
    let offset = if spot.custom { share(spot.x, owner.width() - width) } else { owner.width() / 4 };
    Rect::at(owner.left + offset, owner.bottom + gap, width, height)
}

/// How many rows fit below a window's fixed part, between `min` and `max`.
pub fn fit_rows(room_height: i32, fixed_height: i32, row_height: i32, min: i32, max: i32) -> i32 {
    ((room_height - fixed_height) / row_height.max(1)).clamp(min, max)
}

/// A left edge that keeps the whole width on screen.
pub fn clamp_x(work: Rect, x: i32, width: i32) -> i32 {
    x.clamp(work.left, work.left.max(work.right - width))
}

/// A top edge that keeps `visible` pixels below it on screen.
pub fn clamp_top(work: Rect, top: i32, visible: i32) -> i32 {
    top.clamp(work.top, work.top.max(work.bottom - visible))
}

/// A bottom edge that keeps `visible` pixels above it on screen.
pub fn clamp_bottom(work: Rect, bottom: i32, visible: i32) -> i32 {
    bottom.clamp(work.bottom.min(work.top + visible), work.bottom)
}

fn share(part: f64, space: i32) -> i32 {
    (part * f64::from(space)).round_ties_even() as i32
}
