//! "Copied", which a row says for a moment after it went to the clipboard.

use std::time::{Duration, Instant};

use findr_core::motion::{self, Swap};

use crate::launcher::{COPIED, Launcher};
use crate::theme;

/// The row that went to the clipboard, and since when it says so.
#[derive(Clone, Copy)]
pub(crate) struct Copied {
    row: usize,
    since: Instant,
    is_moving: bool,
}

impl Copied {
    fn elapsed(self) -> u32 {
        self.since.elapsed().as_millis() as u32
    }

    /// Nothing once it is over.
    fn now(self) -> Option<Swap> {
        motion::flash(self.elapsed(), self.is_moving)
    }
}

impl Launcher {
    /// The chosen row says that it was copied. It goes on saying so when the
    /// pointer chooses another one, as it does once the menu is gone.
    pub(crate) fn say_copied(&self) {
        let (row, is_moving) = (self.selected.get(), theme::may_move());
        let earlier = self.copied.get();
        let before = earlier.filter(|copied| copied.row == row && copied.now().is_some());
        let elapsed = before.map_or(0, |copied| motion::flash_again(copied.elapsed(), is_moving));
        let since = Instant::now() - Duration::from_millis(elapsed.into());
        self.copied.set(Some(Copied { row, since, is_moving }));
        self.go_on_saying_copied();

        if let Some(earlier) = earlier {
            self.redraw_row(earlier.row);
        }
    }

    /// Which row says that it was copied, and how.
    pub(crate) fn copied(&self) -> Option<(usize, Swap)> {
        let copied = self.copied.get()?;
        Some((copied.row, copied.now()?))
    }

    /// Draws it as it is now, until it is over.
    pub(crate) fn go_on_saying_copied(&self) {
        let copied = self.copied.get();

        if let Some(copied) = copied.filter(|copied| copied.now().is_some()) {
            self.set_timer(COPIED, motion::flash_wait(copied.elapsed(), copied.is_moving));
        } else {
            self.copied.set(None);
            self.stop_timer(COPIED);
        }

        if let Some(copied) = copied {
            self.redraw_row(copied.row);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use findr_core::settings::Settings;
    use windows::Win32::UI::WindowsAndMessaging::KillTimer;

    use super::*;
    use crate::launcher::tests::launcher;

    fn row(it: &Launcher) -> Option<usize> {
        it.copied().map(|(row, _)| row)
    }

    /// Lets time pass, and then the timer go off.
    pub(crate) fn wait(it: &Launcher, milliseconds: u64) {
        let copied = it.copied.get().unwrap();
        let since = copied.since - Duration::from_millis(milliseconds);
        it.copied.set(Some(Copied { since, ..copied }));
        it.go_on_saying_copied();
    }

    #[test]
    fn a_copied_row_says_so_for_a_while() {
        let it = launcher(Settings::default());
        it.select_by(2);
        it.say_copied();
        assert_eq!(row(&it), Some(2));
        wait(&it, 1000);
        assert_eq!(row(&it), Some(2));
        wait(&it, 1000);
        assert_eq!(row(&it), None);

        // Nothing wakes the window any more.
        // SAFETY: the window belongs to this thread.
        assert!(unsafe { KillTimer(Some(it.window), COPIED) }.is_err());
    }

    #[test]
    fn it_goes_on_when_another_row_is_chosen() {
        let it = launcher(Settings::default());
        it.say_copied();
        it.select_by(1);
        assert_eq!(row(&it), Some(0));
    }

    #[test]
    fn it_goes_with_the_rows_and_with_the_window() {
        let it = launcher(Settings::default());
        it.say_copied();
        assert_eq!(row(&it), Some(0));
        it.hide();
        assert_eq!(row(&it), None);
        it.say_copied();
        assert_eq!(row(&it), Some(0));
        it.set_rows(Vec::new());
        assert_eq!(row(&it), None);
    }

    #[test]
    fn copied_twice_it_does_not_start_anew() {
        let it = launcher(Settings::default());
        it.say_copied();
        wait(&it, 1000);
        it.say_copied();
        assert!(it.copied().unwrap().1.is_new);
        wait(&it, 1000);
        assert!(it.copied().unwrap().1.is_new);

        it.select_by(1);
        it.say_copied();
        assert_eq!(it.copied().unwrap().1.is_new, !theme::may_move());
    }
}
