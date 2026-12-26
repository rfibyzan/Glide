//! Where the window is and how big. It is as tall as what it shows: only the
//! search line when there is nothing to list, and a row more for each result.
//! The launcher keeps its top edge in place. A bar at the bottom of a window
//! has its search line at the bottom, keeps that edge and grows upward.

use std::cell::{Cell, RefCell};

use findr_core::list;
use findr_core::placement::{self, Rect};
use findr_core::settings::{DEFAULT_LAUNCHER_WIDTH, MOST_ROWS, Placement};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
    ScreenToClient,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_LEFT, VK_RIGHT, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, HTCAPTION, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SendMessageW, SetWindowPos, WM_NCLBUTTONDOWN,
};

use crate::dialog::{self, FileDialog};
use crate::gdi::{self, Font};
use crate::input::is_held;
use crate::launcher::Launcher;
use crate::theme::Fonts;

/// The strip that names the keys, under the launcher's results.
const FOOTER: i32 = 34;

/// The bars are small, with a line per row, to leave their window in view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Launcher,
    /// In an Explorer window.
    Explorer,
    /// Under an open or save dialog, or in it.
    Dialog,
}

/// Where the window is. The anchor is its left edge with its top edge, or with
/// its bottom edge when the search line is there.
#[derive(Default)]
pub(crate) struct Place {
    pub(crate) mode: Cell<Mode>,
    /// The Explorer window or dialog the bar belongs to.
    pub(crate) owner: Cell<HWND>,
    /// How far the user moved the window since it opened.
    pub(crate) moved: Cell<(i32, i32)>,
    /// The anchor without that move.
    base: Cell<(i32, i32)>,
    anchor: Cell<(i32, i32)>,
    /// The anchor when Windows began to move the window, while it does.
    before_move: Cell<Option<(i32, i32)>>,
    /// Where the launcher and each bar were last moved to since Findr started,
    /// in the order of [`Mode`], for the Options window to offer.
    last_moves: RefCell<[Option<Placement>; 3]>,
    width: Cell<i32>,
    most_rows: Cell<i32>,
    is_input_at_bottom: Cell<bool>,
    is_below_dialog: Cell<bool>,

    // The text in the search line, as last painted.
    pub(crate) text_left: Cell<i32>,
    pub(crate) text_right: Cell<i32>,
    pub(crate) text_scroll: Cell<i32>,
}

impl Launcher {
    pub(crate) fn scale(&self, pixels: i32) -> i32 {
        gdi::scale(pixels, self.dpi.get())
    }

    pub(crate) fn is_compact(&self) -> bool {
        self.place.mode.get() != Mode::Launcher
    }

    pub(crate) fn sized(&self, compact: i32, full: i32) -> i32 {
        self.scale(if self.is_compact() { compact } else { full })
    }

    pub(crate) fn header_height(&self) -> i32 {
        self.sized(38, 54)
    }

    pub(crate) fn row_height(&self) -> i32 {
        self.sized(30, 50)
    }

    fn list_padding(&self) -> i32 {
        self.sized(4, 6)
    }

    pub(crate) fn side_padding(&self) -> i32 {
        self.sized(10, 16)
    }

    /// In a bar, or under a message, the strip would be a third of the window.
    pub(crate) fn footer_height(&self) -> i32 {
        let has_results = !self.rows.borrow().is_empty() && self.sum.borrow().is_none();
        let is_shown = !self.is_compact() && has_results && self.searches.is_ready();
        if is_shown { self.scale(FOOTER) } else { 0 }
    }

    pub(crate) fn header_top(&self, window_height: i32) -> i32 {
        if self.is_input_at_bottom() { window_height - self.header_height() } else { 0 }
    }

    pub(crate) fn list_top(&self) -> i32 {
        self.list_padding() + if self.is_input_at_bottom() { 0 } else { self.header_height() }
    }

    /// Where a row is, if it is on screen. The answer to a sum is row 0.
    pub(crate) fn row_area(&self, row: usize) -> Option<Rect> {
        let at = row.checked_sub(self.scroll.get()).filter(|&at| at < self.visible_rows())?;
        let at = at as i32 + i32::from(self.notice.borrow().is_some());
        let height = self.row_height();
        Some(Rect::at(0, self.list_top() + at * height, self.size().0, height))
    }

    pub(crate) fn is_input_at_bottom(&self) -> bool {
        self.place.is_input_at_bottom.get()
    }

    /// The width and height inside the window.
    pub(crate) fn size(&self) -> (i32, i32) {
        let mut area = Default::default();
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { GetClientRect(self.window, &mut area) };
        (area.right, area.bottom)
    }

    /// How many results fit in the list at most.
    pub(crate) fn visible_rows(&self) -> usize {
        let rows = self.place.most_rows.get().min(self.max_results());
        (rows - i32::from(self.notice.borrow().is_some())).max(1) as usize
    }

    /// The rows the window has room for now, messages among them.
    pub(crate) fn content_rows(&self) -> i32 {
        if self.is_docked.get() && self.is_passive.get() {
            return 0;
        }

        let results = self.rows.borrow().len();
        let rows = if !self.searches.is_ready() || self.sum.borrow().is_some() {
            1
        } else if results == 0 {
            // "No matches", but not before the search is over.
            usize::from(!self.editor.borrow().units().is_empty() && !self.searches.is_running.get())
        } else {
            results.min(self.visible_rows())
        };

        rows as i32 + i32::from(self.notice.borrow().is_some())
    }

    /// The height without rows and footer: the search line, the thin line and
    /// the space around the list.
    fn fixed_height(&self) -> i32 {
        self.header_height() + 2 * self.list_padding() + self.scale(1)
    }

    /// Puts the window where the settings want it, plus what the user moved it.
    pub(crate) fn place_window(&self) {
        let owner = Some(self.place.owner.get()).filter(|owner| !owner.is_invalid());
        self.place_on(work_area(owner), dpi_at(owner));
    }

    /// The same on a screen with a work area and a scaling.
    pub(crate) fn place_on(&self, screen: Rect, dpi: i32) {
        self.set_dpi(dpi);
        let place = &self.place;
        let was_below = place.is_below_dialog.replace(false);
        place.is_input_at_bottom.set(false);

        let area = if self.is_compact()
            && let Some(owner) = dialog::window_rect(place.owner.get())
        {
            self.place_bar(screen, owner)
        } else {
            place.mode.set(Mode::Launcher);
            let (width, height) = self.fit_launcher(screen);
            placement::launcher(screen, &self.settings().layout.launcher, width, height)
        };

        // Under a dialog and inside it are different spots: a move made in one
        // means nothing in the other.
        if place.is_below_dialog.get() != was_below {
            place.moved.set((0, 0));
        }

        let base = (area.left, if self.is_input_at_bottom() { area.bottom } else { area.top });
        let moved = place.moved.get();
        place.base.set(base);
        place.anchor.set((base.0 + moved.0, base.1 + moved.1));
        self.keep_on_screen(screen);
        self.fit_window(true);
    }

    /// Makes the launcher as wide as the settings want, with as many of their
    /// rows as a screen has room for. Returns its size at its tallest.
    fn fit_launcher(&self, screen: Rect) -> (i32, i32) {
        let place = &self.place;
        let wanted = self.settings().layout.launcher.width;
        let width = if wanted > 0 { wanted } else { DEFAULT_LAUNCHER_WIDTH };
        place.width.set(self.scale(width).min(screen.width() - self.scale(40)));

        let (row, fixed) = (self.row_height(), self.fixed_height() + self.scale(FOOTER));
        let rows = placement::fit_rows(screen.height(), fixed, row, 1, self.max_results());
        self.set_most_rows(rows);
        (place.width.get(), fixed + rows * row)
    }

    /// Where fewer rows fit than before, the chosen one stays in view. Where
    /// more do, none is empty.
    fn set_most_rows(&self, rows: i32) {
        if self.place.most_rows.replace(rows) != rows {
            let (visible, count) = (self.visible_rows(), self.rows.borrow().len());
            let first = list::reveal(self.scroll.get(), self.selected.get(), visible);
            self.scroll.set(list::scroll(first, 0, visible, count));
        }
    }

    /// The launcher was dragged to a screen with another scaling, or its screen
    /// got another one. `near` is where Windows would have it. While it is
    /// hidden there is nothing to do, and a bar has the scaling of the window it
    /// belongs to.
    pub(crate) fn on_dpi_change(&self, dpi: i32, near: Option<Rect>) {
        if !self.is_visible.get() || self.is_compact() || dpi == self.dpi.get() {
            return;
        }

        self.set_dpi(dpi);
        let screen = work_area(Some(self.window));
        let (width, height) = self.fit_launcher(screen);
        let (mut left, mut top) = self.place.anchor.get();

        if let Some(near) = near {
            (left, top) = (near.left + (near.width() - width) / 2, near.top);
        }

        // Windows says where it is while it is dragged.
        if self.place.before_move.get().is_none() {
            left = placement::clamp_x(screen, left, width);
            top = placement::clamp_top(screen, top, height);
        }

        self.place.anchor.set((left, top));
        self.fit_window(true);
    }

    /// The bar at its tallest.
    fn place_bar(&self, screen: Rect, owner: Rect) -> Rect {
        const FEWEST_BELOW: i32 = 4;
        const FEWEST_INSIDE: i32 = 3;

        let settings = self.settings();
        let (place, row, fixed) = (&self.place, self.row_height(), self.fixed_height());
        let is_dialog = place.mode.get() == Mode::Dialog;
        let mut wanted =
            if is_dialog { settings.layout.dialog_bar.clone() } else { settings.layout.explorer_bar.clone() };
        let limited = |rows: i32| if wanted.rows > 0 { rows.min(wanted.rows) } else { rows };
        let width = |least: i32, share: i32, most: i32| {
            let own = (owner.width() * share / 5).max(self.scale(least)).min(self.scale(most));
            let width = if wanted.width > 0 { self.scale(wanted.width) } else { own };
            width.min(screen.width())
        };

        if is_dialog && !wanted.inside {
            let gap = self.scale(2);
            let below = (screen.bottom - owner.bottom - gap - fixed) / row;

            if below >= FEWEST_BELOW {
                place.is_below_dialog.set(true);
                let rows = limited(below.min(MOST_ROWS));
                place.width.set(width(320, 3, 480));
                self.set_most_rows(rows);
                return placement::below(owner, &wanted, place.width.get(), fixed + rows * row, gap);
            }
        }

        let room = self.room_inside(owner);
        let rows = limited(placement::fit_rows(room.height(), fixed, row, FEWEST_INSIDE, MOST_ROWS));
        place.width.set(width(300, 2, 440));
        self.set_most_rows(rows);

        // No room below: the spot was for there, and says nothing about here.
        if is_dialog && !wanted.inside {
            wanted = Placement::default();
        }

        place.is_input_at_bottom.set(placement::input_at_bottom(&wanted));
        placement::inside(room, &wanted, place.width.get(), fixed + rows * row)
    }

    /// The part of its window a bar may cover: below the address bar, above the
    /// status bar, and in a dialog above the name box and the buttons.
    fn room_inside(&self, owner: Rect) -> Rect {
        let edge = self.scale(14);
        let mut room = Rect {
            left: owner.left + edge,
            top: owner.top + self.scale(130),
            right: owner.right - edge,
            bottom: owner.bottom - self.scale(32),
        };

        if self.place.mode.get() == Mode::Dialog
            && let Some(top) = FileDialog::of(self.place.owner.get()).and_then(|dialog| dialog.panel_top())
        {
            room.bottom = room.bottom.min(top - self.scale(8));
        }

        room
    }

    /// The whole width and the search line stay on the screen.
    fn keep_on_screen(&self, screen: Rect) {
        let (x, y) = self.place.anchor.get();
        let clamp = if self.is_input_at_bottom() { placement::clamp_bottom } else { placement::clamp_top };
        self.place.anchor.set((
            placement::clamp_x(screen, x, self.place.width.get()),
            clamp(screen, y, self.header_height()),
        ));
    }

    /// Gives the window the height of what it shows. The anchor stays where it
    /// is. By `force` it also gets its place, above all other windows.
    pub(crate) fn fit_window(&self, force: bool) {
        let rows = self.content_rows();
        let list =
            if rows == 0 { 0 } else { rows * self.row_height() + self.fixed_height() - self.header_height() };
        let (width, height) = (self.place.width.get(), self.header_height() + list + self.footer_height());

        if !force && self.size() == (width, height) {
            return;
        }

        let (x, anchor) = self.place.anchor.get();
        let y = if self.is_input_at_bottom() { anchor - height } else { anchor };

        // Not to the top in the same call: while a window of another program
        // comes or goes, Windows may drop such a call as a whole, and still
        // says that it is done.
        //
        // And never to the front: this also runs while the user drags the
        // dialog the bar belongs to, and would end that drag.
        // SAFETY: the window belongs to this thread.
        unsafe {
            let flags = SWP_NOACTIVATE | SWP_NOZORDER;
            let _ = SetWindowPos(self.window, None, x, y, width, height, flags);

            if force {
                let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
                let _ = SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
        }
    }

    // Moving the window by hand: with the search line outside its text, or with
    // Alt and the arrow keys. It holds until the window closes.

    /// Alt with an arrow key moves the window a step, with Shift a small one.
    pub(crate) fn nudge(&self, key: u16) -> bool {
        let (x, y) = match VIRTUAL_KEY(key) {
            VK_LEFT => (-1, 0),
            VK_RIGHT => (1, 0),
            VK_UP => (0, -1),
            VK_DOWN => (0, 1),
            _ => return false,
        };

        if !self.is_visible.get() || is_held(VK_CONTROL) {
            return false;
        }

        let step = self.scale(if is_held(VK_SHIFT) { 8 } else { 40 });
        let (left, edge) = self.place.anchor.get();
        self.place.anchor.set((left + x * step, edge + y * step));
        self.keep_on_screen(work_area(Some(self.window)));
        self.fit_window(true);
        self.remember_move();
        true
    }

    pub(crate) fn on_move_start(&self) {
        self.place.before_move.set(Some(self.place.anchor.get()));
    }

    /// The anchor follows while Windows moves the window.
    pub(crate) fn on_moving(&self) {
        if self.place.before_move.get().is_some()
            && let Some(area) = dialog::window_rect(self.window)
        {
            self.place
                .anchor
                .set((area.left, if self.is_input_at_bottom() { area.bottom } else { area.top }));
        }
    }

    pub(crate) fn on_move_end(&self) {
        self.on_moving();
        let before = self.place.before_move.take();
        let screen = work_area(Some(self.window));

        // Another screen may have room for more rows, or for fewer.
        if !self.is_compact() {
            self.fit_launcher(screen);
        }

        self.keep_on_screen(screen);
        self.fit_window(true);

        // A press that moved nothing was a click.
        if before.is_some_and(|before| before != self.place.anchor.get()) {
            self.remember_move();
        }
    }

    fn remember_move(&self) {
        let place = &self.place;
        let (anchor, base) = (place.anchor.get(), place.base.get());
        place.moved.set((anchor.0 - base.0, anchor.1 - base.1));

        if let Some(spot) = self.spot() {
            place.last_moves.borrow_mut()[place.mode.get() as usize] = Some(spot);
        }
    }

    /// Where the window is now, the way settings keep it: at its tallest, as
    /// shares of the room around it.
    fn spot(&self) -> Option<Placement> {
        let place = &self.place;
        let ((left, edge), width) = (place.anchor.get(), place.width.get());
        let height = self.fixed_height() + place.most_rows.get() * self.row_height();

        if !self.is_compact() {
            let window = Rect::at(left, edge, width, height + self.scale(FOOTER));
            let (x, y) = placement::capture(work_area(Some(self.window)), window);
            return Some(Placement { custom: true, x, y, ..Placement::default() });
        }

        let owner = dialog::window_rect(place.owner.get())?;
        let bar = Rect::at(left, if self.is_input_at_bottom() { edge - height } else { edge }, width, height);

        if place.mode.get() == Mode::Dialog && bar.top >= owner.bottom {
            let (x, _) = placement::capture(owner, bar);
            return Some(Placement { custom: true, x, y: 0.0, ..Placement::default() });
        }

        let (x, y) = placement::capture(self.room_inside(owner), bar);
        Some(Placement { custom: true, x, y, inside: true, ..Placement::default() })
    }

    pub(crate) fn last_move(&self, mode: Mode) -> Option<Placement> {
        self.place.last_moves.borrow()[mode as usize].clone()
    }

    /// Lets Windows move the window until the button is up, as with a title
    /// bar. True when it went somewhere.
    pub(crate) fn drag_window(&self) -> bool {
        let before = dialog::window_rect(self.window);

        // SAFETY: the window belongs to this thread; the message carries no
        // pointers.
        unsafe {
            let _ = ReleaseCapture();
            SendMessageW(self.window, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
        }

        let after = dialog::window_rect(self.window);
        before.map(|area| (area.left, area.top)) != after.map(|area| (area.left, area.top))
    }

    /// Whether a press here moves the window: on the search line, but neither
    /// on its text nor on the gear.
    pub(crate) fn is_handle(&self, (x, y): (i32, i32)) -> bool {
        if !self.is_visible.get() || (self.is_docked.get() && self.is_passive.get()) {
            return false;
        }

        let (width, height) = self.size();
        self.is_in_header(y, height)
            && (0..width).contains(&x)
            && !self.is_gear((x, y))
            && (x < self.place.text_left.get() - self.scale(8) || x >= self.text_end() + self.scale(24))
    }

    pub(crate) fn is_pointer_on_handle(&self) -> bool {
        let mut at: POINT = pointer_position();
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { ScreenToClient(self.window, &mut at) };
        self.is_handle((at.x, at.y))
    }

    pub(crate) fn is_in_header(&self, y: i32, window_height: i32) -> bool {
        let top = self.header_top(window_height);
        (top..top + self.header_height()).contains(&y)
    }

    /// Whether it is on the settings button, which only the launcher has.
    pub(crate) fn is_gear(&self, (x, y): (i32, i32)) -> bool {
        let (width, height) = self.size();
        !self.is_compact()
            && self.is_in_header(y, height)
            && x >= width - self.side_padding() - self.scale(30)
    }

    /// Whether it is on the text of the search line, or just before it.
    pub(crate) fn is_in_text(&self, (x, y): (i32, i32)) -> bool {
        let text = self.place.text_left.get() - self.scale(8)..self.place.text_right.get();
        self.is_in_header(y, self.size().1) && text.contains(&x)
    }

    /// Where the typed text ends on screen.
    fn text_end(&self) -> i32 {
        let left = self.place.text_left.get();

        if self.editor.borrow().units().is_empty() {
            return left;
        }

        let widths = self.query_widths();
        (left - self.place.text_scroll.get() + widths[widths.len() - 1]).min(self.place.text_right.get())
    }

    /// The place in the text that is nearest to `x`.
    pub(crate) fn text_index_at(&self, x: i32) -> usize {
        let target = x - self.place.text_left.get() + self.place.text_scroll.get();
        nearest(&self.query_widths(), target)
    }

    pub(crate) fn query_font<'a>(&self, fonts: &'a Fonts) -> &'a Font {
        if self.is_compact() { &fonts.query_compact } else { &fonts.query }
    }

    pub(crate) fn query_widths(&self) -> Vec<i32> {
        let fonts = self.fonts();
        gdi::measure(self.window, |canvas| {
            canvas.measured(self.query_font(&fonts), self.editor.borrow().units())
        })
    }
}

/// The screen of a window, or the one with the pointer.
fn screen_of(window: Option<HWND>) -> HMONITOR {
    // SAFETY: a window that is gone gets the nearest screen.
    unsafe {
        match window {
            Some(window) => MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromPoint(pointer_position(), MONITOR_DEFAULTTONEAREST),
        }
    }
}

/// The screen without the taskbar: of a window, or where the pointer is.
pub(crate) fn work_area(window: Option<HWND>) -> Rect {
    let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: the structure says how big it is.
    let is_known = unsafe { GetMonitorInfoW(screen_of(window), &mut screen) }.as_bool();
    if is_known { gdi::from_win(screen.rcWork) } else { Rect::at(0, 0, 1280, 720) }
}

/// Where Windows would have a window, as it says in `WM_DPICHANGED`.
pub(crate) fn suggested(lparam: LPARAM) -> Option<Rect> {
    // SAFETY: Windows keeps the rectangle until the message is answered.
    unsafe { (lparam.0 as *const RECT).as_ref() }.map(|&area| gdi::from_win(area))
}

/// The scaling of that screen, in dots per inch.
pub(crate) fn dpi_at(window: Option<HWND>) -> i32 {
    let (mut dpi, mut down) = (96, 96);
    // SAFETY: both numbers have a place to go, and are always the same.
    let _ = unsafe { GetDpiForMonitor(screen_of(window), MDT_EFFECTIVE_DPI, &mut dpi, &mut down) };
    dpi as i32
}

pub(crate) fn pointer_position() -> POINT {
    let mut at = POINT::default();
    // SAFETY: the point has a place to go.
    let _ = unsafe { GetCursorPos(&mut at) };
    at
}

/// The first of the widths that is nearest to `target`.
fn nearest(widths: &[i32], target: i32) -> usize {
    (0..widths.len()).min_by_key(|&at| (widths[at] - target).abs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_goes_to_the_nearest_place_between_letters() {
        let widths = [0, 10, 14, 30];
        assert_eq!([-5, 4, 5, 6, 12, 13, 23, 99].map(|x| nearest(&widths, x)), [0, 0, 0, 1, 1, 2, 3, 3]);
        assert_eq!(nearest(&[0], 50), 0);
    }
}
