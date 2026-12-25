//! The few movements of the windows. Each is worked out from the time that has
//! passed, so a slow painting skips steps and does not make the movement
//! longer. Times are in milliseconds, distances in pixels at 100% scaling.

pub const SLIDE_MS: u32 = 250;

/// How long the line around what has the keyboard takes to another control.
pub const LINE_MS: u32 = 150;

/// From one picture of a movement to the next. Windows' timers do about 64 a
/// second.
pub const FRAME_MS: u32 = 15;

const FILL_MS: u32 = 150;
const DRAW_MS: u32 = 350;
const HALF_SWAP_MS: u32 = 150;
const SWAP_DISTANCE: f64 = 4.0;
/// When a text that was there for a while makes way again.
const FLASH_MS: u32 = 1500;
const REFUSAL_MS: u32 = 3000;

/// The swings of a shake: where each ends, and how long it takes.
const SWINGS: [(f64, u32); 4] = [(6.0, 80), (-6.0, 80), (4.0, 60), (0.0, 60)];
const SHAKE_MS: u32 = 280;

/// One moment of a text that takes the place of another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swap {
    /// Which of the two is there.
    pub is_new: bool,
    /// How far below its place it is.
    pub shift: f64,
    /// How much of its color it has, from 0 to 1.
    pub strength: f64,
}

/// One moment of a field that refused its input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Refusal {
    /// How far to the right of its place it is.
    pub shift: f64,
    /// How much of the error color its line has, from 0 to 1.
    pub color: f64,
}

/// One moment of a check box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    /// How much of the box is filled, from 0 to 1.
    pub fill: f64,
    /// How much of its mark is drawn from the left, from 0 to 1.
    pub mark: f64,
}

impl Tick {
    pub fn at_rest(is_on: bool) -> Self {
        let share = f64::from(u8::from(is_on));
        Self { fill: share, mark: share }
    }
}

/// Where something is that slides from one place to another.
pub fn slide(from: i32, to: i32, elapsed: u32) -> i32 {
    on(from, to, share(elapsed, SLIDE_MS))
}

/// Where an edge is of the line that follows the keyboard from one control to
/// another.
pub fn follow(from: i32, to: i32, elapsed: u32) -> i32 {
    on(from, to, share(elapsed, LINE_MS))
}

fn on(from: i32, to: i32, part: f64) -> i32 {
    from + (f64::from(to - from) * smooth_out(part)).round_ties_even() as i32
}

/// A box that was checked or cleared when it looked like `from`.
pub fn check(from: Tick, is_on: bool, elapsed: u32) -> Tick {
    let on = |from: f64, all| {
        let part = smooth_out(share(elapsed, all));
        from * (1.0 - part) + if is_on { part } else { 0.0 }
    };
    Tick { fill: on(from.fill, FILL_MS), mark: on(from.mark, check_ms(is_on)) }
}

/// How long [`check`] takes until it is at rest.
pub fn check_ms(is_on: bool) -> u32 {
    if is_on { DRAW_MS } else { FILL_MS }
}

/// How much of a place is under a marker that slides over it, from 0 to 1. Both
/// have the same size.
pub fn cover(marker: i32, place: i32, size: i32) -> f64 {
    (1.0 - share(marker.abs_diff(place), size.unsigned_abs())).max(0.0)
}

/// A text shown for a while in the place of another, as "Copied" is; none when
/// it is over.
pub fn flash(elapsed: u32, is_moving: bool) -> Option<Swap> {
    if !is_moving {
        return (elapsed < FLASH_MS).then_some(Swap { is_new: true, shift: 0.0, strength: 1.0 });
    }

    let is_leaving = elapsed >= FLASH_MS;
    let since = if is_leaving { elapsed - FLASH_MS } else { elapsed };

    if since < HALF_SWAP_MS {
        let gone = in_out(share(since, HALF_SWAP_MS));
        return Some(Swap { is_new: is_leaving, shift: -SWAP_DISTANCE * gone, strength: 1.0 - gone });
    }

    if is_leaving && since >= 2 * HALF_SWAP_MS {
        return None;
    }

    let come = in_out(share(since - HALF_SWAP_MS, HALF_SWAP_MS));
    Some(Swap { is_new: !is_leaving, shift: SWAP_DISTANCE * (1.0 - come), strength: come })
}

/// A field that refused its input: it shakes, and its line has the error color
/// for a while.
pub fn refusal(elapsed: u32, is_moving: bool) -> Option<Refusal> {
    if elapsed < REFUSAL_MS {
        return Some(Refusal { shift: if is_moving { shake(elapsed) } else { 0.0 }, color: 1.0 });
    }

    let since = elapsed - REFUSAL_MS;
    let color = 1.0 - smooth_out(share(since, SHAKE_MS));
    (is_moving && since < SHAKE_MS).then_some(Refusal { shift: 0.0, color })
}

/// How long a text of [`flash`] stays as it is.
pub fn flash_wait(elapsed: u32, is_moving: bool) -> u32 {
    wait(elapsed, if is_moving { 2 * HALF_SWAP_MS } else { 0 }, FLASH_MS)
}

/// From when a text of [`flash`] goes on that is to be shown once more: it
/// stays where it is, and its time starts anew.
pub fn flash_again(elapsed: u32, is_moving: bool) -> u32 {
    if is_moving { elapsed.min(2 * HALF_SWAP_MS) } else { 0 }
}

/// How long a field of [`refusal`] stays as it is.
pub fn refusal_wait(elapsed: u32, is_moving: bool) -> u32 {
    wait(elapsed, if is_moving { SHAKE_MS } else { 0 }, REFUSAL_MS)
}

fn wait(elapsed: u32, from: u32, to: u32) -> u32 {
    if (from..to).contains(&elapsed) { to - elapsed } else { FRAME_MS }
}

fn shake(mut elapsed: u32) -> f64 {
    let mut from = 0.0;

    for (to, time) in SWINGS {
        if elapsed < time {
            return from + (to - from) * smooth_out(share(elapsed, time));
        }

        elapsed -= time;
        from = to;
    }

    0.0
}

fn share(elapsed: u32, all: u32) -> f64 {
    f64::from(elapsed) / f64::from(all)
}

/// Fast at first and then ever slower: `cubic-bezier(0.22, 1, 0.36, 1)`.
fn smooth_out(part: f64) -> f64 {
    bezier([0.22, 1.0, 0.36, 1.0], part)
}

/// Slow at both ends: `cubic-bezier(0.42, 0, 0.58, 1)`.
fn in_out(part: f64) -> f64 {
    bezier([0.42, 0.0, 0.58, 1.0], part)
}

fn bezier([x1, y1, x2, y2]: [f64; 4], part: f64) -> f64 {
    if part <= 0.0 || part >= 1.0 {
        return if part <= 0.0 { 0.0 } else { 1.0 };
    }

    let at = |a: f64, b: f64, t: f64| {
        let rest = 1.0 - t;
        3.0 * rest * rest * t * a + 3.0 * rest * t * t * b + t * t * t
    };

    // Both curves only ever go right, so halving finds the one place where the
    // curve is this far along.
    let (mut low, mut high) = (0.0, 1.0);

    for _ in 0..40 {
        let middle = (low + high) / 2.0;

        if at(x1, x2, middle) < part {
            low = middle;
        } else {
            high = middle;
        }
    }

    at(y1, y2, (low + high) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_swings_take_as_long_as_the_shake() {
        assert_eq!(SWINGS.iter().map(|(_, time)| time).sum::<u32>(), SHAKE_MS);
    }
}
