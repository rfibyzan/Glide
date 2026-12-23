//! Keys and the mouse.

use std::cell::Cell;
use std::path::Path;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_A,
    VK_APPS, VK_BACK, VK_C, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F2, VK_HOME, VK_LEFT,
    VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP, VK_V, VK_X,
};
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

use crate::launcher::Launcher;
use crate::paint::NUMBERED;
use crate::{log, shell};

// Bits of `wparam` in mouse messages.
const LEFT_BUTTON: usize = 0x0001;
const SHIFT: usize = 0x0004;

#[derive(Default)]
pub(crate) struct Pointer {
    pub(crate) is_on_gear: Cell<bool>,
    row: Cell<Option<usize>>,
    /// Windows repeats the last position when the window under it changes. That
    /// is no movement and selects nothing.
    last: Cell<Option<(i32, i32)>>,
    /// Whether Windows will say when the pointer leaves.
    is_watched: Cell<bool>,
    /// The row the button went down on, and where: it may become a drag.
    pressed: Cell<Option<(usize, (i32, i32))>>,
    is_selecting: Cell<bool>,
    /// While a file is dragged, the window stays open.
    pub(crate) is_dragging: Cell<bool>,
}

pub(crate) fn is_held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: it only reads the keyboard.
    unsafe { GetKeyState(key.0.into()) < 0 }
}

impl Launcher {
    pub(crate) fn on_key(&self, key: u16) {
        self.pointer.last.set(None);
        self.pointer.row.set(None);

        let (control, shift) = (is_held(VK_CONTROL), is_held(VK_SHIFT));
        let key = VIRTUAL_KEY(key);

        // The text changed: search again.
        let edited = match key {
            VK_DELETE => self.editor.borrow_mut().delete_forward(control),
            VK_BACK => self.editor.borrow_mut().delete_backward(control),
            VK_V if control => self.paste(),
            VK_X if control => self.cut(),
            _ => false,
        };

        if edited {
            self.refresh();
            return;
        }

        match key {
            VK_ESCAPE if self.is_docked.get() => {
                self.rest();
                // SAFETY: a dialog that is gone makes the call fail.
                let _ = unsafe { SetForegroundWindow(self.place.owner.get()) };
            }
            VK_ESCAPE => self.hide(),

            VK_RETURN if control => self.open_place(),
            VK_RETURN if shift => self.copy_path(),
            VK_RETURN => self.open_selected(),
            VK_TAB => self.go_into_folder(),
            VK_F2 | VK_APPS => self.show_menu(),
            VK_C if control => {
                let selected = self.editor.borrow().selected();

                if selected.is_empty() { self.copy_path() } else { shell::copy(self.window, &selected) }
            }

            VK_UP => self.select_by(-1),
            VK_DOWN => self.select_by(1),
            VK_PRIOR => self.select_by(-(self.visible_rows() as isize)),
            VK_NEXT => self.select_by(self.visible_rows() as isize),
            // Without Ctrl, Home and End belong to the text.
            VK_HOME if control && !shift => self.select_by(-(self.rows.borrow().len() as isize)),
            VK_END if control && !shift => self.select_by(self.rows.borrow().len() as isize),

            VK_HOME => self.edit(|editor| editor.move_to(0, shift)),
            VK_END => self.edit(|editor| editor.move_to(usize::MAX, shift)),
            VK_LEFT => self.edit(|editor| editor.move_left(control, shift)),
            VK_RIGHT => self.edit(|editor| editor.move_right(control, shift)),
            VK_A if control => self.edit(|editor| editor.select_all()),

            // Ctrl+1 is the first row on screen, wherever the list is.
            VIRTUAL_KEY(key @ 0x31..=0x39) if control => {
                let on_screen = usize::from(key - 0x31);
                let row = self.scroll.get() + on_screen;

                if on_screen < self.visible_rows().min(NUMBERED) && row < self.rows.borrow().len() {
                    self.selected.set(row);
                    self.open_selected();
                }
            }
            _ => {}
        }
    }

    pub(crate) fn on_char(&self, unit: u16) {
        const DELETE: u16 = 127;

        if unit >= b' '.into() && unit != DELETE && self.editor.borrow_mut().insert(&[unit]) {
            self.refresh();
        }
    }

    /// Changes the caret or the selection, but not the text.
    fn edit(&self, change: impl FnOnce(&mut glide_core::editor::LineEditor)) {
        change(&mut self.editor.borrow_mut());
        self.redraw();
    }

    fn paste(&self) -> bool {
        let text = shell::pasted(self.window).unwrap_or_default().replace(['\r', '\n'], " ");
        let text: Vec<u16> = text.trim().encode_utf16().collect();
        !text.is_empty() && self.editor.borrow_mut().insert(&text)
    }

    fn cut(&self) -> bool {
        let selected = self.editor.borrow().selected();

        if selected.is_empty() {
            return false;
        }

        shell::copy(self.window, &selected);
        self.editor.borrow_mut().delete_selection()
    }

    /// Moves the selection, and the list as little as needed to show it.
    fn select_by(&self, rows: isize) {
        let count = self.rows.borrow().len();

        if count == 0 {
            return;
        }

        let selected = self.selected.get().saturating_add_signed(rows).min(count - 1);
        self.selected.set(selected);
        self.scroll.set(shown(self.scroll.get(), selected, self.visible_rows()));
        self.redraw();
    }

    pub(crate) fn scroll_by(&self, rows: isize) {
        let last = self.rows.borrow().len().saturating_sub(self.visible_rows());
        let scroll = self.scroll.get().saturating_add_signed(rows).min(last);

        if self.scroll.replace(scroll) != scroll {
            self.redraw();
        }
    }

    // The mouse

    pub(crate) fn on_press(&self, buttons: usize, at: (i32, i32)) {
        if self.is_handle(at) {
            // Pressed behind the text and not moved, it was a click for the
            // caret.
            if !self.drag_window() && at.0 >= self.place.text_left.get() {
                self.edit(|editor| editor.move_to(usize::MAX, false));
            }
        } else if self.is_in_text(at) {
            // The mouse stays with this window until the button is up, so that
            // the selection can go on outside.
            let place = self.text_index_at(at.0);
            self.edit(|editor| editor.move_to(place, buttons & SHIFT != 0));
            self.pointer.is_selecting.set(true);
            // SAFETY: the window belongs to this thread.
            unsafe { SetCapture(self.window) };
        } else {
            self.select_at(at);
            let is_file = |&row: &usize| self.rows.borrow().get(row).is_some_and(|row| row.is_file());
            let row = self.row_at(at).filter(|_| !self.searches.is_running.get()).filter(is_file);
            self.pointer.pressed.set(row.map(|row| (row, at)));
        }
    }

    pub(crate) fn on_release(&self, at: (i32, i32)) {
        if self.pointer.is_selecting.get() {
            self.stop_selecting();
            return;
        }

        self.pointer.pressed.set(None);

        if self.is_gear(at) {
            self.show_settings();
        } else if self.select_at(at) {
            self.open_selected();
        }
    }

    pub(crate) fn on_mouse_move(&self, buttons: usize, at: (i32, i32)) {
        let is_down = buttons & LEFT_BUTTON != 0;

        if self.pointer.is_selecting.get() {
            if is_down {
                let place = self.text_index_at(at.0);
                self.edit(|editor| editor.move_to(place, true));
            } else {
                self.stop_selecting();
            }
        } else if let Some((row, from)) = self.pointer.pressed.get().filter(|_| is_down) {
            if shell::is_drag(from, at) {
                self.pointer.pressed.set(None);
                self.drag_row(row);
            }
        } else {
            self.pointer.pressed.set(None);
            self.hover(at);
        }
    }

    fn hover(&self, at: (i32, i32)) {
        if self.pointer.last.replace(Some(at)) == Some(at) {
            return;
        }

        if !self.pointer.is_watched.replace(true) {
            let mut watch = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.window,
                dwHoverTime: 0,
            };
            // SAFETY: the structure says how big it is.
            let _ = unsafe { TrackMouseEvent(&mut watch) };
        }

        let (is_on_gear, row) = (self.is_gear(at), self.row_at(at));
        let mut has_changed = self.pointer.is_on_gear.replace(is_on_gear) != is_on_gear;
        has_changed |= self.pointer.row.replace(row) != row;

        if let Some(row) = row {
            has_changed |= self.selected.replace(row) != row;
        }

        if has_changed {
            self.redraw();
        }
    }

    pub(crate) fn on_mouse_leave(&self) {
        self.pointer.is_watched.set(false);
        self.pointer.is_on_gear.set(false);
        self.pointer.row.set(None);
        self.redraw();
    }

    fn stop_selecting(&self) {
        self.pointer.is_selecting.set(false);
        // SAFETY: at worst there is nothing to release.
        let _ = unsafe { ReleaseCapture() };
    }

    /// The row at a point; the answer to a sum is row 0.
    fn row_at(&self, (_, y): (i32, i32)) -> Option<usize> {
        let height = self.size().1;

        if self.is_in_header(y, height) || y >= height - self.footer_height() || y < self.list_top() {
            return None;
        }

        let row = (y - self.list_top()) / self.row_height() - i32::from(self.notice.borrow().is_some());
        let row = usize::try_from(row).ok()?;

        if self.sum.borrow().is_some() {
            return (row == 0).then_some(0);
        }

        let at = self.scroll.get() + row;
        (row < self.visible_rows() && at < self.rows.borrow().len()).then_some(at)
    }

    pub(crate) fn select_at(&self, at: (i32, i32)) -> bool {
        let Some(row) = self.row_at(at) else {
            return false;
        };

        self.selected.set(row);
        self.redraw();
        true
    }

    fn drag_row(&self, row: usize) {
        let Some(path) = self.rows.borrow().get(row).map(|row| row.path.clone()) else {
            return;
        };

        if !Path::new(&path).exists() {
            log::write(format_args!("drag: not on disk, skipped: {path}"));
            return;
        }

        self.pointer.is_dragging.set(true);
        let is_dropped = shell::drag(self.window, &path);
        self.pointer.is_dragging.set(false);

        if is_dropped {
            self.remember(&path);

            if !self.is_docked.get() {
                self.hide();
            }
        }
    }
}

/// The first row on screen for the selected one to be there.
fn shown(scroll: usize, selected: usize, visible: usize) -> usize {
    scroll.min(selected).max((selected + 1).saturating_sub(visible))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_moves_only_as_far_as_the_selection_needs() {
        assert_eq!(shown(0, 8, 9), 0);
        assert_eq!(shown(0, 9, 9), 1);
        assert_eq!(shown(5, 9, 9), 5);
        assert_eq!(shown(5, 2, 9), 2);
        assert_eq!(shown(0, 99, 9), 91);
        assert_eq!(shown(91, 0, 9), 0);
    }
}
