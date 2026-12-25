//! What can be done with a row, and the menus.

use std::path::Path;

use findr_core::commands;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, DestroyWindow, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    PostMessageW, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TRACK_POPUP_MENU_FLAGS, TrackPopupMenuEx, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR};

use crate::explorer::{self, Selection};
use crate::launcher::Launcher;
use crate::layout::{Mode, pointer_position};
use crate::rows::{self, Kind, Row};
use crate::{dialog, log, shell};

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Show,
    Open,
    OpenPlace,
    CopyPath,
    OpenTerminal,
    Bookmark,
    Properties,
    Settings,
    Exit,
}

enum Item {
    Do(Action, &'static str),
    Checked(Action, &'static str),
    Line,
}

impl Launcher {
    fn selected_row(&self) -> Option<Row> {
        let rows = self.rows.borrow();
        rows.get(self.selected.get().min(rows.len().checked_sub(1)?)).cloned()
    }

    /// Adds something opened to what an empty search line shows.
    pub(crate) fn remember(&self, path: &str) {
        if let Err(error) = self.history.borrow_mut().add(path) {
            log::write(format_args!("history could not be saved: {error}"));
        }
    }

    pub(crate) fn open_selected(&self) {
        if let Some(sum) = self.sum() {
            if shell::copy(self.window, &sum) {
                self.say_copied();
            }

            return;
        }

        // What is on screen belongs to an earlier text.
        if self.searches.is_running.get() {
            self.searches.open_when_done.set(true);
            return;
        }

        let Some(row) = self.selected_row() else {
            return;
        };

        self.hide();

        match row.kind {
            Kind::Web => {
                self.dialog.set(None);
                shell::open(&row.path, "", None);
            }
            Kind::Command => {
                self.dialog.set(None);
                self.run(&row);
            }
            _ => {
                let is_folder = row.is_folder();

                if !(is_folder && self.go_there(&row.path, None)) && !self.give_to_dialog(&row.path) {
                    if is_folder {
                        self.open_folder(&row.path, None);
                    } else {
                        shell::open(&row.path, "", None);
                    }
                }

                self.remember(&row.path);
            }
        }
    }

    /// Opens the folder a row is in, with the row's file selected.
    pub(crate) fn open_place(&self) {
        let Some(row) = self.selected_row() else {
            return;
        };

        if let Some(folder) = rows::folder_of(&row.path).filter(|folder| Path::new(folder).is_dir()) {
            self.hide();

            if !self.go_there(folder, Some(&row.path)) && !self.give_to_dialog(folder) {
                self.open_folder(folder, Some(&row.path));
            }

            self.remember(folder);
        }
    }

    /// Shows a folder in the Explorer window the bar was opened from.
    fn go_there(&self, folder: &str, select: Option<&str>) -> bool {
        let window = self.place.owner.get();

        if self.place.mode.get() != Mode::Explorer || !dialog::is_window(window) {
            return false;
        }

        let Some(tab) = explorer::navigate(window, folder) else {
            return false;
        };

        if let Some(path) = select {
            self.select_when_shown(Selection::new(tab, folder, path));
        }

        // SAFETY: a window that is gone makes the call fail.
        let _ = unsafe { SetForegroundWindow(window) };
        true
    }

    /// Enters a path in the dialog Findr was opened over.
    fn give_to_dialog(&self, path: &str) -> bool {
        if !self.settings().integration.enable_file_dialog_integration {
            return false;
        }

        let Some(dialog) = self.dialog.take().filter(|dialog| dialog.is_open()) else {
            return false;
        };

        // SAFETY: as above.
        let _ = unsafe { SetForegroundWindow(dialog.window) };
        self.enter(dialog, path, Path::new(path).is_dir());
        true
    }

    /// Opens a folder in the file manager of the settings, or in Explorer.
    fn open_folder(&self, folder: &str, select: Option<&str>) {
        let settings = self.settings();
        let manager = settings.open_folder_with.path.trim().trim_matches('"');
        let arguments = settings.open_folder_with.arguments.replace("%1", folder.trim_end_matches('\\'));

        let is_open = (!manager.is_empty() && shell::open(manager, &arguments, None))
            || select.is_some_and(shell::show_in_folder);

        if !is_open {
            shell::open(folder, "", None);
        }
    }

    fn run(&self, command: &Row) {
        match &*command.path {
            commands::SETTINGS => self.show_settings(),
            commands::EXIT => self.exit(),
            target => {
                let settings = self.settings();
                let own = settings
                    .custom_commands
                    .iter()
                    .find(|own| own.target == target && Some(&own.title) == command.title.as_ref());
                shell::open(target, own.map_or("", |own| own.arguments.trim()), None);
            }
        }
    }

    fn exit(&self) {
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { DestroyWindow(self.window) };
    }

    pub(crate) fn copy_path(&self) {
        if self.selected_row().is_some_and(|row| shell::copy(self.window, &row.path)) {
            self.say_copied();
        }
    }

    /// Writes the selected folder in the search line, which then lists what is
    /// in it.
    pub(crate) fn go_into_folder(&self) {
        if let Some(row) = self.selected_row().filter(|row| row.is_file() && row.is_folder()) {
            let separator = if row.path.ends_with('\\') { "" } else { "\\" };
            let path: Vec<u16> = format!("{}{separator}", row.path).encode_utf16().collect();
            self.editor.borrow_mut().set(&path);
            self.refresh();
        }
    }

    // Menus

    /// What can be done with the selected row.
    pub(crate) fn show_menu(&self) {
        let Some(row) = self.selected_row().filter(Row::is_file) else {
            if self.choose(&[Item::Do(Action::Settings, "Options")], Default::default()).is_some() {
                self.show_settings();
            }

            return;
        };

        let is_bookmarked = self.bookmarks.borrow().contains(&row.path);
        let bookmark = if is_bookmarked {
            Item::Checked(Action::Bookmark, "Remove Bookmark")
        } else {
            Item::Do(Action::Bookmark, "Add Bookmark")
        };
        let items = [
            Item::Do(Action::Open, "Open"),
            Item::Do(Action::OpenPlace, "Open Containing Folder"),
            Item::Do(Action::CopyPath, "Copy Path"),
            Item::Do(Action::OpenTerminal, "Open in Terminal"),
            Item::Line,
            bookmark,
            Item::Line,
            Item::Do(Action::Properties, "Properties"),
            Item::Line,
            Item::Do(Action::Settings, "Options"),
        ];

        match self.choose(&items, Default::default()) {
            Some(Action::Open) => self.open_selected(),
            Some(Action::OpenPlace) => self.open_place(),
            Some(Action::CopyPath) => self.copy_path(),
            Some(Action::OpenTerminal) => {
                self.hide();
                shell::open_terminal(&row.path);
            }
            Some(Action::Bookmark) => {
                let mut bookmarks = self.bookmarks.borrow_mut();
                let saved =
                    if is_bookmarked { bookmarks.remove(&row.path) } else { bookmarks.add(&row.path) };
                drop(bookmarks);

                if let Err(error) = saved {
                    log::write(format_args!("bookmarks could not be saved: {error}"));
                }

                self.refresh();
            }
            // The window is above all others and would cover the sheet.
            Some(Action::Properties) => {
                self.hide();
                shell::show_properties(&row.path);
            }
            Some(Action::Settings) => self.show_settings(),
            _ => {}
        }
    }

    pub(crate) fn show_tray_menu(&self) {
        let items = [
            Item::Do(Action::Show, "Open Findr"),
            Item::Do(Action::Settings, "Options"),
            Item::Line,
            Item::Do(Action::Exit, "Exit"),
        ];

        match self.choose(&items, TPM_BOTTOMALIGN) {
            Some(Action::Show) => self.show(None, &[]),
            Some(Action::Settings) => self.show_settings(),
            Some(Action::Exit) => self.exit(),
            _ => {}
        }
    }

    /// Shows a menu at the pointer and waits for the user.
    fn choose(&self, items: &[Item], place: TRACK_POPUP_MENU_FLAGS) -> Option<Action> {
        let at = pointer_position();

        // SAFETY: the texts are copied, and the menu is destroyed after its
        // use.
        let chosen = unsafe {
            let menu = CreatePopupMenu().ok()?;

            for (number, item) in items.iter().enumerate() {
                let _ = match item {
                    Item::Do(_, text) => AppendMenuW(menu, MF_STRING, number + 1, &HSTRING::from(*text)),
                    Item::Checked(_, text) => {
                        AppendMenuW(menu, MF_STRING | MF_CHECKED, number + 1, &HSTRING::from(*text))
                    }
                    Item::Line => AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()),
                };
            }

            // A click elsewhere only closes the menu of a window in front.
            let _ = SetForegroundWindow(self.window);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | place;
            let chosen = TrackPopupMenuEx(menu, flags.0, at.x, at.y, self.window, None).0;
            let _ = PostMessageW(Some(self.window), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            chosen
        };

        match items.get(usize::try_from(chosen).ok()?.checked_sub(1)?)? {
            Item::Do(action, _) | Item::Checked(action, _) => Some(*action),
            Item::Line => None,
        }
    }
}
