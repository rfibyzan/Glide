//! Which rows of a list are in view, for lists that are longer than the room
//! they have.

/// The first row in view for the row `at` to be there, moving as little as
/// possible.
pub fn reveal(first: usize, at: usize, visible: usize) -> usize {
    first.min(at).max((at + 1).saturating_sub(visible))
}

/// The first row in view after moving by some rows. The last row does not leave
/// the bottom.
pub fn scroll(first: usize, by: isize, visible: usize, count: usize) -> usize {
    first.saturating_add_signed(by).min(count.saturating_sub(visible))
}

/// The mark that shows which part of a list is in view: how far down the track
/// it is, and its height. None when every row is in view.
pub fn thumb(track: i32, least: i32, first: usize, visible: usize, count: usize) -> Option<(i32, i32)> {
    let last = count.checked_sub(visible).filter(|&last| last > 0)?;
    let height = least.max((i64::from(track) * visible as i64 / count as i64) as i32);
    let offset = first.min(last) as i64 * i64::from(track - height) / last as i64;
    Some((offset as i32, height))
}
