//! The window: its state, the messages Windows sends it, and when it shows.
//!
//! Windows calls the window procedure again from inside menus, drags and
//! moves, so everything here takes `&self` and the state is in cells. No cell
//! stays borrowed across a call that can bring in another message.

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use findr_core::editor::LineEditor;
use findr_core::folders;
use findr_core::path_list::PathList;
use findr_core::placement::Rect;
use findr_core::priority::Priorities;
use findr_core::settings::{MOST_ROWS, Settings};
use findr_core::shortcut::Shortcut;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, HOT_KEY_MODIFIERS, INPUT, INPUT_MOUSE, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey,
    SendInput, SetFocus, UnregisterHotKey, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow,
    GetMessageW, GetShellWindow, GetWindowThreadProcessId, HTCLIENT, IDC_ARROW, IDC_SIZEALL, KillTimer,
    LoadCursorW, MSG, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SW_HIDE, SW_SHOW,
    SW_SHOWNOACTIVATE, SetCursor, SetForegroundWindow, SetTimer, ShowWindow, TranslateMessage, WA_INACTIVE,
    WM_ACTIVATE, WM_APP, WM_CHAR, WM_CONTEXTMENU, WM_DESTROY, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_ERASEBKGND,
    WM_EXITSIZEMOVE, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_MOVE, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER,
    WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::access::Access;
use crate::copied::Copied;
use crate::dialog::{self, FileDialog, NameToRestore};
use crate::explorer::{self, Selection};
use crate::gdi::{self, Picture, to_win};
use crate::glass::{self, Glass};
use crate::hooks::{self, Watch};
use crate::icons::Icons;
use crate::input::Pointer;
use crate::layout::{Mode, Place, dpi_at, suggested};
use crate::rows::Row;
use crate::search::Searches;
use crate::theme::{self, Fonts, Theme};
use crate::tray::Tray;
use crate::{Start, log, options, shell};

pub(crate) const CLASS: PCWSTR = w!("Findr.SearchWindow");

// The first two also come from a second Findr, of either version.
pub(crate) const WM_SHOW: u32 = WM_APP + 1;
pub(crate) const WM_SHOW_SETTINGS: u32 = WM_APP + 3;
/// A search or a scan has something in the channel.
pub(crate) const WM_ANSWER: u32 = WM_APP + 5;
/// A letter was typed in the file list of the window in `lparam`.
pub(crate) const WM_TYPED: u32 = WM_APP + 6;
pub(crate) const WM_TRAY: u32 = WM_APP + 7;
/// Icons that were not there for the last painting are.
pub(crate) const WM_ICONS: u32 = WM_APP + 10;

const MAIN_HOTKEY: i32 = 1;
const QUICK_SWITCH_HOTKEY: i32 = 3;

const FOCUS_CHECK: usize = 2;
const TRIM: usize = 4;
const DIALOG_CHECK: usize = 5;
const RESTORE_NAME: usize = 6;
const SELECT_FILE: usize = 7;
pub(crate) const COPIED: usize = 8;

/// How long after opening a loss of focus is not taken for the user leaving:
/// Windows can report one while the window is still coming to the front.
const GRACE_MS: u32 = 400;

const MAX_QUERY: usize = 200;

pub(crate) struct Launcher {
    pub(crate) window: HWND,
    pub(crate) access: Access,
    pub(crate) dpi: Cell<i32>,
    taskbar_created: u32,

    fonts: RefCell<Rc<Fonts>>,
    theme: RefCell<Rc<Theme>>,
    /// Nothing while the window is solid.
    pub(crate) glass: RefCell<Option<Glass>>,
    pub(crate) picture: RefCell<Picture>,
    pub(crate) icons: Icons,

    settings_file: PathBuf,
    settings_saved: Cell<Option<SystemTime>>,
    settings: RefCell<Rc<Settings>>,
    pub(crate) priorities: RefCell<Arc<Priorities>>,
    pub(crate) history: RefCell<PathList>,
    pub(crate) bookmarks: RefCell<PathList>,

    pub(crate) editor: RefCell<LineEditor>,
    pub(crate) searches: Searches,
    pub(crate) rows: RefCell<Rc<[Row]>>,
    pub(crate) selected: Cell<usize>,
    /// The first row on screen.
    pub(crate) scroll: Cell<usize>,
    /// Counts the lists, so that no row is taken for one of an earlier list.
    pub(crate) list: Cell<i32>,
    /// Whether the keys went to a row last and not to the text.
    pub(crate) is_on_row: Cell<bool>,
    /// The answer to a sum, which is then the only row.
    pub(crate) sum: RefCell<Option<Rc<str>>>,
    /// The name of the filter in use, next to the query.
    pub(crate) filter: RefCell<Option<Rc<str>>>,
    pub(crate) notice: RefCell<Option<Rc<str>>>,
    pub(crate) copied: Cell<Option<Copied>>,

    pub(crate) pointer: Pointer,
    pub(crate) place: Place,

    pub(crate) is_visible: Cell<bool>,
    shown_at: Cell<Instant>,
    /// Whether the window is the bar under a dialog. That one stays for as long
    /// as the dialog is in front.
    pub(crate) is_docked: Cell<bool>,
    /// Whether the bar is only a search line, with the keyboard left to the
    /// dialog.
    pub(crate) is_passive: Cell<bool>,
    /// The dialog that gets what is chosen.
    pub(crate) dialog: Cell<Option<FileDialog>>,
    /// A dialog that is still being built, and how often to look at it again.
    unfinished_dialog: Cell<Option<(HWND, u32)>>,
    pub(crate) name_to_restore: RefCell<Option<NameToRestore>>,
    pub(crate) selection: RefCell<Option<Rc<Selection>>>,

    /// The shortcut in use, which is another one than in the settings when
    /// that one was taken.
    hotkey: Cell<Option<Shortcut>>,
    quick_switch: Cell<Option<Shortcut>>,
    is_quick_switch_live: Cell<bool>,
    tray: RefCell<Option<Rc<Tray>>>,
    foreground_watch: RefCell<Option<Watch>>,
    dialog_watch: RefCell<Vec<Watch>>,
}

thread_local!(static LAUNCHER: OnceCell<Launcher> = const { OnceCell::new() });

/// The launcher of this thread, for the callbacks of Windows.
pub(crate) fn with(act: impl FnOnce(&Launcher)) {
    let _ = LAUNCHER.try_with(|launcher| launcher.get().map(act));
}

pub(crate) fn run(start: Start) -> crate::Result<()> {
    let window = create_window()?;
    let Start { settings, hotkey, source, show, show_settings } = start;
    let launcher = Launcher::new(window, settings, source)?;

    LAUNCHER.with(|cell| {
        let launcher = cell.get_or_init(|| launcher);
        theme::style(window, &launcher.theme().palette);
        launcher.apply_theme();
        launcher.register_hotkey(hotkey);
        launcher.apply_integration();
        launcher.icons.warm_up(launcher.history.borrow().items());

        if show_settings {
            launcher.show_settings();
        } else if show || launcher.notice().is_some() {
            launcher.show(None, &[]);
        }
    });

    let mut message = MSG::default();

    // SAFETY: the loop of the thread that owns the window.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if !options::takes(&message) {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }

    Ok(())
}

fn create_window() -> windows::core::Result<HWND> {
    // SAFETY: the class outlives the window, and its procedure stays in place.
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };

        if RegisterClassExW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }

        // A tool window has no button in the taskbar and is not in Alt+Tab.
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        CreateWindowExW(style, CLASS, w!("Findr"), WS_POPUP, 0, 0, 100, 100, None, None, Some(instance), None)
    }
}

extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let mut answer = None;

    with(|launcher| {
        if launcher.window == window {
            answer = launcher.access.handle(launcher, message, wparam, lparam);
            answer = answer.or_else(|| launcher.handle(message, wparam, lparam));
            launcher.access.look_again(message);
        }
    });

    // SAFETY: passes on what came in.
    answer.unwrap_or_else(|| unsafe { DefWindowProcW(window, message, wparam, lparam) })
}

/// The two halves of an `lparam` with a position, which can be negative.
pub(crate) fn point(lparam: LPARAM) -> (i32, i32) {
    (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32)
}

impl Launcher {
    pub(crate) fn new(window: HWND, settings: Settings, source: crate::Source) -> crate::Result<Self> {
        let file = |name| folders::user_file(name).ok_or("Windows does not say where settings go.");
        let settings_file = file("settings.json")?;
        let dpi = dpi_at(Some(window));

        Ok(Self {
            window,
            access: Access::new(window),
            dpi: Cell::new(dpi),
            // SAFETY: the name is a constant.
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            fonts: RefCell::new(Rc::new(Fonts::new(dpi))),
            theme: RefCell::new(Rc::new(Theme::new(theme::palette(&settings)))),
            glass: RefCell::default(),
            picture: RefCell::default(),
            icons: Icons::new(window),
            settings_saved: Cell::new(saved_at(&settings_file)),
            settings_file,
            priorities: RefCell::new(Arc::new(Priorities::new(&settings.file_search))),
            settings: RefCell::new(Rc::new(settings)),
            history: RefCell::new(PathList::load(&file("history.json")?)),
            bookmarks: RefCell::new(PathList::load(&file("bookmarks.json")?)),
            editor: RefCell::new(LineEditor::new(MAX_QUERY)),
            searches: Searches::new(window, source),
            rows: RefCell::new(Rc::default()),
            selected: Cell::new(0),
            scroll: Cell::new(0),
            list: Cell::new(0),
            is_on_row: Cell::new(false),
            sum: RefCell::default(),
            filter: RefCell::default(),
            notice: RefCell::default(),
            copied: Cell::new(None),
            pointer: Pointer::default(),
            place: Place::default(),
            is_visible: Cell::new(false),
            shown_at: Cell::new(Instant::now()),
            is_docked: Cell::new(false),
            is_passive: Cell::new(false),
            dialog: Cell::new(None),
            unfinished_dialog: Cell::new(None),
            name_to_restore: RefCell::default(),
            selection: RefCell::default(),
            hotkey: Cell::new(None),
            quick_switch: Cell::new(None),
            is_quick_switch_live: Cell::new(false),
            tray: RefCell::default(),
            foreground_watch: RefCell::default(),
            dialog_watch: RefCell::default(),
        })
    }

    pub(crate) fn settings(&self) -> Rc<Settings> {
        self.settings.borrow().clone()
    }

    pub(crate) fn theme(&self) -> Rc<Theme> {
        self.theme.borrow().clone()
    }

    pub(crate) fn fonts(&self) -> Rc<Fonts> {
        self.fonts.borrow().clone()
    }

    /// Takes over the scaling of a screen.
    pub(crate) fn set_dpi(&self, dpi: i32) {
        if self.dpi.replace(dpi) != dpi {
            self.fonts.replace(Rc::new(Fonts::new(dpi)));
        }
    }

    pub(crate) fn rows(&self) -> Rc<[Row]> {
        self.rows.borrow().clone()
    }

    pub(crate) fn sum(&self) -> Option<Rc<str>> {
        self.sum.borrow().clone()
    }

    pub(crate) fn notice(&self) -> Option<Rc<str>> {
        self.notice.borrow().clone()
    }

    fn tray(&self) -> Option<Rc<Tray>> {
        self.tray.borrow().clone()
    }

    /// The most rows a list can have.
    pub(crate) fn max_results(&self) -> i32 {
        self.settings.borrow().max_results.clamp(1, MOST_ROWS)
    }

    pub(crate) fn redraw(&self) {
        self.redraw_part(None);
    }

    /// Has nothing but this row painted again, if it is on screen.
    pub(crate) fn redraw_row(&self, row: usize) {
        if let Some(area) = self.row_area(row) {
            self.redraw_part(Some(area));
        }
    }

    fn redraw_part(&self, part: Option<Rect>) {
        #[cfg(test)]
        tests::note(part);

        let part = part.map(to_win);
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { InvalidateRect(Some(self.window), part.as_ref().map(std::ptr::from_ref), false) };
    }

    pub(crate) fn set_timer(&self, timer: usize, milliseconds: u32) {
        // SAFETY: as above.
        unsafe { SetTimer(Some(self.window), timer, milliseconds, None) };
    }

    pub(crate) fn stop_timer(&self, timer: usize) {
        // SAFETY: as above.
        let _ = unsafe { KillTimer(Some(self.window), timer) };
    }

    /// Nothing means that Windows is to do what it usually does.
    pub(crate) fn handle(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        let key = wparam.0 as u16;
        let low = (wparam.0 & 0xFFFF) as u32;

        if self.glass.borrow().is_some()
            && let Some(answer) = glass::answer(self.window, message, lparam)
        {
            return Some(answer);
        }

        match message {
            WM_PAINT => self.paint(),
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_SYSKEYDOWN if self.nudge(key) => {}
            WM_KEYDOWN | WM_SYSKEYDOWN => self.on_key(key),
            WM_CHAR => self.on_char(key),
            WM_ENTERSIZEMOVE => self.on_move_start(),
            WM_MOVE => self.on_moving(),
            WM_EXITSIZEMOVE => self.on_move_end(),

            WM_SETCURSOR if lparam.0 as u32 & 0xFFFF == HTCLIENT && self.is_pointer_on_handle() => {
                // SAFETY: the cursor is one of Windows' own.
                unsafe { SetCursor(LoadCursorW(None, IDC_SIZEALL).ok()) };
                return Some(LRESULT(1));
            }

            WM_MOUSEMOVE => self.on_mouse_move(wparam.0, point(lparam)),
            WM_MOUSELEAVE => self.on_mouse_leave(),
            WM_MOUSEWHEEL => self.scroll_by(if (wparam.0 >> 16) as i16 > 0 { -3 } else { 3 }),
            // Windows does not always send WM_ACTIVATE for a press on the bar,
            // so the press itself has to take the keyboard.
            WM_LBUTTONDOWN if self.is_docked.get() && self.is_visible.get() && self.is_passive.get() => {
                self.wake(&[]);
            }
            WM_LBUTTONDOWN => self.on_press(wparam.0, point(lparam)),
            WM_LBUTTONUP => self.on_release(point(lparam)),
            WM_RBUTTONUP => {
                self.select_at(point(lparam));
                self.show_menu();
            }

            WM_HOTKEY if wparam.0 as i32 == MAIN_HOTKEY => self.on_hotkey(),
            WM_HOTKEY if wparam.0 as i32 == QUICK_SWITCH_HOTKEY => self.switch_dialog(),
            WM_TYPED => self.on_typed(key, HWND(lparam.0 as *mut _)),
            WM_TRAY => match lparam.0 as u32 & 0xFFFF {
                WM_LBUTTONUP => self.show(None, &[]),
                WM_RBUTTONUP | WM_CONTEXTMENU => self.show_tray_menu(),
                _ => {}
            },
            WM_ANSWER => self.on_answer(),
            WM_ICONS if self.icons.take_in() => self.redraw(),
            WM_ICONS => {}
            WM_SHOW => self.show(None, &[]),
            WM_SHOW_SETTINGS => self.show_settings(),

            WM_ACTIVATE => self.on_activate(low != WA_INACTIVE),
            WM_TIMER => self.on_timer(wparam.0),
            WM_SIZE => self.redraw(),
            WM_DPICHANGED => self.on_dpi_change(low as i32, suggested(lparam)),
            WM_SETTINGCHANGE => {
                self.apply_theme();

                if let Some(tray) = self.tray() {
                    tray.refresh();
                }
            }
            WM_DESTROY => self.on_destroy(),

            // Explorer started anew and lost every icon.
            _ if message == self.taskbar_created => {
                if let Some(tray) = self.tray() {
                    tray.show();
                }
            }
            _ => return None,
        }

        Some(LRESULT(0))
    }

    fn on_timer(&self, timer: usize) {
        match timer {
            DIALOG_CHECK => self.look_at_dialog_again(),
            TRIM => {
                self.stop_timer(TRIM);

                if !self.is_visible.get() {
                    self.icons.clear();
                    shell::trim_memory();
                }
            }
            FOCUS_CHECK => {
                self.stop_timer(FOCUS_CHECK);
                // SAFETY: it only returns a handle.
                let is_in_front = unsafe { GetForegroundWindow() } == self.window;

                if self.is_visible.get()
                    && !self.pointer.is_dragging.get()
                    && self.notice().is_none()
                    && self.settings().hide_when_losing_focus
                    && !is_in_front
                {
                    self.hide();
                }
            }
            RESTORE_NAME => {
                self.stop_timer(RESTORE_NAME);

                if let Some(name) = self.name_to_restore.take() {
                    name.restore();
                }
            }
            SELECT_FILE => {
                let selection = self.selection.borrow().clone();

                if selection.is_none_or(|selection| selection.try_now()) {
                    self.stop_timer(SELECT_FILE);
                    self.selection.take();
                }
            }
            COPIED => self.go_on_saying_copied(),
            _ => self.stop_timer(timer),
        }
    }

    fn on_destroy(&self) {
        self.release_hotkey(MAIN_HOTKEY);
        self.release_hotkey(QUICK_SWITCH_HOTKEY);
        self.foreground_watch.take();
        self.dialog_watch.take();
        hooks::stop_catching();
        self.tray.take();
        // SAFETY: ends the loop of this thread.
        unsafe { PostQuitMessage(0) };
    }

    // Settings

    pub(crate) fn show_settings(&self) {
        self.hide();
        // Otherwise Apply would undo what was edited in the file.
        self.read_settings_again();
        options::show(&self.settings());
    }

    /// Takes over what the Options window hands in, and saves it. The first
    /// error is the one of the shortcut.
    pub(crate) fn save_settings(&self, settings: Settings) -> (Option<String>, std::io::Result<()>) {
        let error = self.apply_settings(settings);
        let saved = self.settings().save(&self.settings_file);
        self.settings_saved.set(saved_at(&self.settings_file));
        (error, saved)
    }

    pub(crate) fn settings_folder(&self) -> &std::path::Path {
        self.settings_file.parent().unwrap_or(&self.settings_file)
    }

    /// Takes over a file that was saved since it was last read.
    fn read_settings_again(&self) {
        let saved = saved_at(&self.settings_file);

        if saved.is_some() && saved != self.settings_saved.replace(saved) {
            log::write("settings changed on disk");

            if let Some(error) = self.apply_settings(Settings::load(&self.settings_file)) {
                self.set_notice(error);
            }
        }
    }

    /// Takes over new settings. Returns what is wrong with their shortcut when
    /// it cannot be used; the one before then stays.
    fn apply_settings(&self, mut settings: Settings) -> Option<String> {
        let before = self.settings();
        let live = self.hotkey.get();
        let mut error = None;

        // A shortcut that was already refused is not tried again when it is
        // something else that changed.
        if let Some(wanted) = settings.hotkey.shortcut()
            && (live.is_none() || (live != Some(wanted) && before.hotkey.shortcut() != Some(wanted)))
        {
            self.release_hotkey(MAIN_HOTKEY);

            if self.claim_hotkey(MAIN_HOTKEY, wanted, false) {
                self.hotkey.set(Some(wanted));
                self.notice.take();
            } else {
                let was_restored = live.is_none_or(|live| self.claim_hotkey(MAIN_HOTKEY, live, false));

                if !was_restored {
                    self.hotkey.set(None);
                }

                settings.hotkey = before.hotkey.clone();
                error = Some(taken(wanted, was_restored));
            }
        }

        self.priorities.replace(Arc::new(Priorities::new(&settings.file_search)));
        self.settings.replace(Rc::new(settings));
        self.apply_theme();
        self.apply_integration();
        self.icons.clear();

        if self.is_visible.get() {
            self.place_window();
        }

        error
    }

    /// Makes new brushes, but only when a color changed: Windows also sends
    /// word of settings that have nothing to do with colors.
    pub(crate) fn apply_theme(&self) {
        let settings = self.settings();
        let is_glass = settings.glass && glass::is_possible();
        let palette = theme::palette(&settings);
        let palette = if is_glass { palette.on_glass() } else { palette };
        let was_glass = self.glass.borrow().is_some();

        if palette == self.theme().palette && is_glass == was_glass {
            return;
        }

        self.glass.replace(is_glass.then(|| Glass::new(&palette)));

        if is_glass != was_glass {
            glass::dress(self.window, is_glass);
        }

        theme::style(self.window, &palette);
        self.theme.replace(Rc::new(Theme::new(palette)));
        self.redraw();
    }

    /// Brings the tray icon, the hooks and Quick Switch in line with the
    /// settings.
    fn apply_integration(&self) {
        let settings = self.settings();
        let wanted = &settings.integration;

        if !settings.show_tray_icon {
            self.tray.take();
        } else if self.tray.borrow().is_none() {
            self.tray.replace(Some(Rc::new(Tray::new(self.window))));
        }

        hooks::catch_typing(self.window, wanted.explorer_type_to_search, wanted.dialog_type_to_search);

        if self.is_quick_switch_live.replace(false) {
            self.release_hotkey(QUICK_SWITCH_HOTKEY);
        }

        let shortcut = Shortcut::from_spec(&wanted.quick_switch_hotkey);
        self.quick_switch.set(shortcut.filter(|_| wanted.enable_quick_switch));

        if !wanted.dialog_search_bar {
            self.undock();
        }

        log::write(format_args!(
            "integration: dialog bar={}, quick switch={}, explorer typing={}, dialog typing={}",
            wanted.dialog_search_bar,
            self.quick_switch.get().is_some(),
            wanted.explorer_type_to_search,
            wanted.dialog_type_to_search
        ));

        if self.quick_switch.get().is_some() || wanted.dialog_search_bar {
            if self.foreground_watch.borrow().is_none() {
                self.foreground_watch.replace(hooks::watch_foreground());
            }

            // SAFETY: it only returns a handle.
            self.on_foreground(unsafe { GetForegroundWindow() });
        } else {
            self.foreground_watch.take();
        }
    }

    pub(crate) fn set_notice(&self, notice: String) {
        log::write(&notice);
        self.notice.replace(Some(notice.into()));

        if self.is_visible.get() {
            self.fit_window(false);
        }

        self.redraw();
    }

    // Shortcuts

    fn claim_hotkey(&self, id: i32, shortcut: Shortcut, once: bool) -> bool {
        let repeat = if once { MOD_NOREPEAT } else { HOT_KEY_MODIFIERS(0) };
        let modifiers = HOT_KEY_MODIFIERS(shortcut.modifiers) | repeat;
        // SAFETY: the window belongs to this thread.
        unsafe { RegisterHotKey(Some(self.window), id, modifiers, shortcut.key) }.is_ok()
    }

    fn release_hotkey(&self, id: i32) {
        // SAFETY: as above.
        let _ = unsafe { UnregisterHotKey(Some(self.window), id) };
    }

    /// Registers the main shortcut. When another program has it, a second one
    /// is used and a notice says so: nobody can open a launcher without one.
    fn register_hotkey(&self, chosen: Option<Shortcut>) {
        let settings = self.settings();
        let wanted = chosen.or_else(|| settings.hotkey.shortcut());
        let fallback = Shortcut { modifiers: (MOD_CONTROL | MOD_ALT).0, key: VK_SPACE.0.into() };

        for shortcut in wanted.into_iter().chain([fallback].into_iter().filter(|&it| Some(it) != wanted)) {
            if self.claim_hotkey(MAIN_HOTKEY, shortcut, false) {
                self.hotkey.set(Some(shortcut));
                break;
            }
        }

        if self.hotkey.get().is_some() && self.hotkey.get() == wanted {
            return;
        }

        let name = wanted.map_or_else(|| settings.hotkey.name(), |wanted| wanted.to_string());
        self.set_notice(match self.hotkey.get() {
            Some(live) => format!(
                "{name} is taken by another application. Findr listens on {live} for now; \
                 pick another shortcut in Options, Hotkey."
            ),
            None => {
                format!("{name} is taken by another application. Pick another shortcut in Options, Hotkey.")
            }
        });
    }

    fn on_hotkey(&self) {
        let settings = self.settings();

        if self.is_visible.get() {
            if settings.hotkey.press_again_hides { self.hide() } else { self.take_foreground() }
        } else if !settings.hotkey.disable_in_full_screen || !self.is_full_screen_in_front() {
            self.show(None, &[]);
        }
    }

    /// Whether the window in front covers its whole screen, as a game or a film
    /// does. The desktop does too, but does not count.
    fn is_full_screen_in_front(&self) -> bool {
        // SAFETY: these calls only read, and the structure says how big it is.
        unsafe {
            let front = GetForegroundWindow();

            if front.is_invalid() || front == self.window || front == GetShellWindow() {
                return false;
            }

            let Some(area) = dialog::window_rect(front) else {
                return false;
            };

            if matches!(&*dialog::class_of(front), "Progman" | "WorkerW") {
                return false;
            }

            let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let is_known =
                GetMonitorInfoW(MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST), &mut screen).as_bool();
            let screen = gdi::from_win(screen.rcMonitor);

            is_known
                && area.left <= screen.left
                && area.top <= screen.top
                && area.right >= screen.right
                && area.bottom >= screen.bottom
        }
    }

    // Showing and hiding

    /// Opens the launcher, or a bar for the given Explorer window or dialog,
    /// with `typed` in the search line.
    pub(crate) fn show(&self, bar: Option<(Mode, HWND)>, typed: &[u16]) {
        self.read_settings_again();

        // The dialog gets its bar back the next time it comes to the front.
        if self.is_docked.replace(false) {
            self.is_passive.set(false);
            self.dialog_watch.take();
        }

        let (mode, owner) = bar.unwrap_or_default();
        self.place.mode.set(mode);
        self.place.owner.set(owner);

        if self.settings().integration.enable_file_dialog_integration {
            // SAFETY: it only returns a handle.
            let front = unsafe { GetForegroundWindow() };
            self.dialog.set(FileDialog::of(front).filter(|_| front != self.window));
        }

        self.is_visible.set(true);
        self.shown_at.set(Instant::now());
        self.place_window();
        self.editor.borrow_mut().set(typed);
        self.refresh();

        // SAFETY: the window belongs to this thread.
        let _ = unsafe { ShowWindow(self.window, SW_SHOW) };
        self.take_foreground();
        self.set_timer(FOCUS_CHECK, GRACE_MS);
        self.redraw();
    }

    pub(crate) fn hide(&self) {
        const TRIM_AFTER_MS: u32 = 2000;

        self.is_visible.set(false);
        self.place.moved.set((0, 0));
        self.copied.set(None);
        self.searches.stop();
        self.stop_timer(FOCUS_CHECK);
        // SAFETY: as above.
        let _ = unsafe { ShowWindow(self.window, SW_HIDE) };

        // Hidden is what a launcher mostly is. Memory goes back once the user
        // has really left, not between two quick searches.
        self.set_timer(TRIM, TRIM_AFTER_MS);
    }

    /// Windows keeps programs from pushing themselves to the front. Each step
    /// is tried only when the one before was refused.
    pub(crate) fn take_foreground(&self) {
        // SAFETY: the calls take handles and one structure of the size told.
        // The two threads are taken apart again.
        unsafe {
            let come = || {
                let came = SetForegroundWindow(self.window).as_bool();

                if came {
                    let _ = SetFocus(Some(self.window));
                }

                came
            };

            if come() {
                return;
            }

            // A program that made the last input may come to the front. This
            // one moves nothing and presses nothing.
            let nudge = INPUT { r#type: INPUT_MOUSE, ..Default::default() };

            if SendInput(&[nudge], size_of::<INPUT>() as i32) == 1 && come() {
                return;
            }

            let front = GetWindowThreadProcessId(GetForegroundWindow(), None);
            let own = GetCurrentThreadId();

            if front != 0 && front != own && AttachThreadInput(own, front, true).as_bool() {
                let _ = BringWindowToTop(self.window);
                let _ = SetForegroundWindow(self.window);
                let _ = SetFocus(Some(self.window));
                let _ = AttachThreadInput(own, front, false);
            }
        }
    }

    fn on_activate(&self, is_active: bool) {
        if self.is_docked.get() && self.is_visible.get() {
            let is_passive = self.is_passive.get();
            log::write(format_args!("bar WM_ACTIVATE active={is_active}, passive={is_passive}"));

            match (is_active, is_passive) {
                (true, true) => self.wake(&[]),
                (false, false) => self.rest(),
                _ => {}
            }
        } else if !is_active
            && self.is_visible.get()
            && self.settings().hide_when_losing_focus
            && !self.pointer.is_dragging.get()
            && self.shown_at.get().elapsed().as_millis() > GRACE_MS.into()
        {
            self.hide();
        }
    }

    // The bar under a dialog. It appears without taking the keyboard when an
    // open or save dialog comes to the front, follows it, and goes with it.
    // Clicked or typed into, it searches like the launcher.

    /// Another window came to the front.
    pub(crate) fn on_foreground(&self, front: HWND) {
        const CHECKS: u32 = 14;
        const CHECK_EVERY_MS: u32 = 150;

        if front == self.window {
            return;
        }

        self.stop_timer(DIALOG_CHECK);
        self.unfinished_dialog.set(None);

        let dialog = FileDialog::of(front);

        if dialog::class_of(front) == dialog::CLASS {
            log::write(format_args!(
                "dialog 0x{:X} came to the front; file dialog={}",
                front.0 as usize,
                dialog.is_some()
            ));

            // A dialog is in front before its list and name box are there.
            if dialog.is_none() {
                self.unfinished_dialog.set(Some((front, CHECKS)));
                self.set_timer(DIALOG_CHECK, CHECK_EVERY_MS);
            }
        }

        // The shortcut only exists while it has a use, so that Ctrl+G keeps
        // working in every other program.
        match (dialog, self.quick_switch.get(), self.is_quick_switch_live.get()) {
            (Some(_), Some(shortcut), false) => {
                self.is_quick_switch_live.set(self.claim_hotkey(QUICK_SWITCH_HOTKEY, shortcut, true));
            }
            (None, _, true) => {
                self.release_hotkey(QUICK_SWITCH_HOTKEY);
                self.is_quick_switch_live.set(false);
            }
            _ => {}
        }

        match dialog {
            Some(dialog) if self.settings().integration.dialog_search_bar => self.dock(dialog),
            _ => self.undock(),
        }
    }

    fn look_at_dialog_again(&self) {
        let checks = self.unfinished_dialog.take();
        // SAFETY: it only returns a handle.
        let front = unsafe { GetForegroundWindow() };

        let Some((window, left)) = checks.filter(|&(window, left)| left > 0 && window == front) else {
            self.stop_timer(DIALOG_CHECK);
            return;
        };

        if FileDialog::of(window).is_some() {
            self.on_foreground(window);
        } else {
            self.unfinished_dialog.set(Some((window, left - 1)));
        }
    }

    fn dock(&self, dialog: FileDialog) {
        self.dialog.set(Some(dialog));

        if self.is_docked.get() && self.place.owner.get() == dialog.window && self.is_visible.get() {
            // Reported again. When the bar has the keyboard, the user is
            // typing into it.
            // SAFETY: it only returns a handle.
            if self.is_passive.get() || unsafe { GetFocus() } != self.window {
                self.rest();
            }

            return;
        }

        self.is_docked.set(true);
        self.is_passive.set(true);
        self.place.moved.set((0, 0));
        self.place.mode.set(Mode::Dialog);
        self.place.owner.set(dialog.window);
        self.clear();
        self.place_window();
        self.is_visible.set(true);
        self.stop_timer(FOCUS_CHECK);
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { ShowWindow(self.window, SW_SHOWNOACTIVATE) };
        self.redraw();
        self.dialog_watch.replace(hooks::watch_window(dialog.window));
        log::write(format_args!("docked under file dialog 0x{:X}", dialog.window.0 as usize));
    }

    fn undock(&self) {
        if !self.is_docked.replace(false) {
            return;
        }

        self.is_passive.set(false);
        self.dialog_watch.take();
        log::write("bar undocked");

        if self.is_visible.get() && self.place.mode.get() == Mode::Dialog {
            self.hide();
        }
    }

    /// The dialog moved, or it closed or was minimized.
    pub(crate) fn on_dialog_event(&self, window: HWND, has_moved: bool) {
        if !self.is_docked.get() || window != self.place.owner.get() {
            return;
        }

        if !has_moved {
            self.undock();
        } else if self.is_visible.get() && dialog::is_window(window) {
            self.place_window();
        }
    }

    /// Turns the bar back into a bare search line. The keyboard stays where it
    /// is.
    pub(crate) fn rest(&self) {
        self.is_passive.set(true);
        self.clear();
        self.fit_window(false);
        self.redraw();
    }

    /// The bar was clicked or typed into and becomes a search.
    fn wake(&self, typed: &[u16]) {
        self.is_passive.set(false);
        self.editor.borrow_mut().set(typed);
        self.shown_at.set(Instant::now());
        self.capture_owner();
        self.take_foreground();
        self.refresh();
    }

    /// Makes the dialog the bar belongs to the one that gets what is chosen.
    pub(crate) fn capture_owner(&self) {
        if let Some(dialog) = FileDialog::of(self.place.owner.get()) {
            self.dialog.set(Some(dialog));
        }
    }

    /// A letter was typed in the file list of Explorer or a dialog.
    fn on_typed(&self, letter: u16, window: HWND) {
        let is_owner = window == self.place.owner.get();

        if self.is_docked.get() && self.is_visible.get() && self.is_passive.get() && is_owner {
            self.wake(&[letter]);
        } else if self.is_visible.get() {
            // Typed before the bar had the keyboard: it belongs to the query.
            if is_owner && self.editor.borrow_mut().insert(&[letter]) {
                self.refresh();
            }
        } else {
            let is_dialog = dialog::class_of(window) == dialog::CLASS;
            let mode = if is_dialog { Mode::Dialog } else { Mode::Explorer };
            self.show(Some((mode, window)), &[letter]);
        }
    }

    /// Quick Switch: takes the dialog in front to the folder of the last
    /// Explorer window. Without one, Findr opens with recent folders.
    fn switch_dialog(&self) {
        // SAFETY: it only returns a handle.
        let dialog = FileDialog::of(unsafe { GetForegroundWindow() });
        let folder = explorer::open_folders().into_iter().next();

        match (dialog, folder) {
            (Some(dialog), Some(folder)) if std::path::Path::new(&folder).is_dir() => {
                self.enter(dialog, &folder, true);
            }
            _ => self.show(None, &[]),
        }
    }

    /// Puts a path into a dialog, and what the user had typed back afterwards.
    pub(crate) fn enter(&self, dialog: FileDialog, path: &str, is_folder: bool) {
        const RESTORE_AFTER_MS: u32 = 250;

        if let Some(name) = dialog.enter(path, is_folder) {
            self.name_to_restore.replace(Some(name));
            self.set_timer(RESTORE_NAME, RESTORE_AFTER_MS);
        }
    }

    /// Selects a file in Explorer as soon as its folder is on screen.
    pub(crate) fn select_when_shown(&self, selection: Selection) {
        const TRY_EVERY_MS: u32 = 50;

        self.selection.take();

        if !selection.try_now() {
            self.selection.replace(Some(Rc::new(selection)));
            self.set_timer(SELECT_FILE, TRY_EVERY_MS);
        }
    }
}

/// What is wrong with a shortcut that Windows did not give. Without the one
/// before it, Findr has none.
pub(crate) fn taken(wanted: Shortcut, was_restored: bool) -> String {
    if was_restored {
        format!("{wanted} is already used by another application.")
    } else {
        format!("{wanted} and the previous shortcut are both taken.")
    }
}

fn saved_at(file: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(file).ok()?.modified().ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use findr_core::settings::{DEFAULT_LAUNCHER_WIDTH, Placement};
    use findr_core::store::Store;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE;

    use super::*;
    use crate::layout::work_area;
    use crate::{Source, rows};

    /// A window that is never shown, and goes with its thread.
    pub(crate) fn window(area: Rect) -> HWND {
        let Rect { left, top, .. } = area;
        let (class, style) = (w!("STATIC"), WINDOW_EX_STYLE(0));
        let (width, height) = (area.width(), area.height());
        // SAFETY: the class is one of Windows' own.
        unsafe {
            CreateWindowExW(style, class, None, WS_POPUP, left, top, width, height, None, None, None, None)
        }
        .unwrap()
    }

    thread_local! {
        static ASKED: RefCell<Vec<Option<Rect>>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn note(part: Option<Rect>) {
        ASKED.with_borrow_mut(|asked| asked.push(part));
    }

    /// The parts of the window that are to be painted again after this, with
    /// nothing for all of it.
    pub(crate) fn asked(act: impl FnOnce()) -> Vec<Option<Rect>> {
        ASKED.take();
        act();
        ASKED.take()
    }

    /// A launcher with more rows than fit. It gets no messages but those a test
    /// hands it.
    pub(crate) fn launcher(settings: Settings) -> Launcher {
        let source = Source::Paths(Store::parse("C:\\work\\report.txt\n"));
        let it = Launcher::new(window(Rect::at(0, 0, 100, 100)), settings, source).unwrap();
        let folders: Vec<String> = (0..20).map(|number| format!(r"C:\work\{number}")).collect();
        it.rows.replace(rows::at_rest(&folders, &[], 100).0.into());
        it
    }

    /// A launcher that gets its messages, as the one of this thread. Open, but
    /// not on screen.
    pub(crate) fn installed() -> HWND {
        let source = Source::Paths(Store::default());
        let it = Launcher::new(create_window().unwrap(), Settings::default(), source).unwrap();
        it.rows.replace(launcher(Settings::default()).rows());
        it.is_visible.set(true);
        it.place_on(Rect::at(0, 0, 1920, 1080), 96);
        let window = it.window;
        LAUNCHER.with(|launcher| assert!(launcher.set(it).is_ok()));
        window
    }

    fn area(it: &Launcher) -> Rect {
        dialog::window_rect(it.window).unwrap()
    }

    #[test]
    fn its_last_row_is_on_the_screen_at_every_scaling() {
        // Its own place, then the bottom and the top of the screen.
        for (custom, y) in [(false, 0.0), (true, 1.0), (true, 0.0)] {
            let mut settings = Settings::default();
            settings.layout.launcher = Placement { custom, x: 0.5, y, ..Placement::default() };
            let it = launcher(settings);

            for (dpi, height, rows) in
                [(96, 1032, 9), (120, 1020, 9), (144, 1008, 9), (168, 996, 9), (192, 984, 7), (288, 936, 4)]
            {
                let screen = Rect::at(0, 40, 1920, height);
                it.place_on(screen, dpi);
                let area = area(&it);
                assert_eq!(it.content_rows(), rows, "at {dpi}");
                assert!(area.top >= screen.top && area.bottom <= screen.bottom, "at {dpi}: {area:?}");
                assert_eq!(area.width(), it.scale(DEFAULT_LAUNCHER_WIDTH).min(1920 - it.scale(40)));
            }
        }
    }

    #[test]
    fn the_chosen_row_stays_in_view_where_fewer_fit() {
        let (it, screen) = (launcher(Settings::default()), Rect::at(0, 0, 1920, 984));
        it.place_on(screen, 96);
        it.select_by(8);
        assert_eq!((it.visible_rows(), it.scroll.get()), (9, 0));

        it.place_on(screen, 192);
        assert_eq!((it.visible_rows(), it.scroll.get()), (7, 2));

        // What the wheel turned to stays while the number of rows does.
        it.scroll_by(3);
        it.place_on(screen, 192);
        assert_eq!(it.scroll.get(), 5);

        // Where more of them fit, none is empty.
        it.select_by(20);
        assert_eq!(it.scroll.get(), 13);
        it.place_on(screen, 96);
        assert_eq!((it.visible_rows(), it.scroll.get()), (9, 11));
    }

    /// Tells the window that its screen has this scaling now, as Windows does,
    /// which would have it 700 pixels wide.
    fn rescale(it: &Launcher, dpi: i32, (left, top): (i32, i32)) {
        let place = RECT { left, top, right: left + 700, bottom: top + 500 };
        it.handle(WM_DPICHANGED, WPARAM((dpi << 16 | dpi) as usize), LPARAM(&raw const place as isize));
    }

    #[test]
    fn it_follows_a_change_of_scaling() {
        let screen = work_area(None);
        let size = |dpi| {
            let it = launcher(Settings::default());
            it.place_on(screen, dpi);
            it.size()
        };
        let (small, large) = (size(96), size(144));
        assert_ne!(small, large);

        let it = launcher(Settings::default());
        it.place_on(screen, 96);
        it.is_visible.set(true);
        it.handle(WM_ENTERSIZEMOVE, WPARAM(0), LPARAM(0));

        // Under the pointer that drags it, also where it is half off the screen.
        // With another middle it could be on the other screen again.
        for (dpi, size) in [(144, large), (96, small), (144, large)] {
            let (left, top) = (screen.right - 300, screen.top + 7);
            rescale(&it, dpi, (left, top));
            let place = (left + (700 - size.0) / 2, top);
            assert_eq!((it.size(), (area(&it).left, area(&it).top)), (size, place));
        }

        it.handle(WM_EXITSIZEMOVE, WPARAM(0), LPARAM(0));
        assert_eq!((it.size(), area(&it).right), (large, screen.right));

        // While it is not dragged, all of it stays on the screen.
        rescale(&it, 96, (screen.left - 50, screen.top - 50));
        assert_eq!((area(&it).left, area(&it).top), (screen.left, screen.top));
        assert_eq!(it.size(), small);
        rescale(&it, 144, (screen.left, screen.bottom - 100));
        assert_eq!((it.size(), area(&it).bottom), (large, screen.bottom));
    }

    /// It gets the scaling of its screen when it opens.
    #[test]
    fn a_hidden_launcher_stays_as_it_is() {
        let it = launcher(Settings::default());
        it.place_on(work_area(None), 96);
        let before = area(&it);
        rescale(&it, 144, (0, 0));
        assert_eq!((it.dpi.get(), area(&it)), (96, before));
    }

    /// Most of the bar may be on another screen than most of its window.
    #[test]
    fn a_bar_has_the_scaling_of_the_window_it_belongs_to() {
        let screen = Rect::at(0, 0, 1920, 1032);
        let it = launcher(Settings::default());
        it.place.mode.set(Mode::Explorer);
        it.place.owner.set(window(Rect::at(100, 100, 1500, 800)));
        it.place_on(screen, 96);
        it.is_visible.set(true);
        let before = area(&it);

        rescale(&it, 144, (0, 0));
        assert_eq!((it.dpi.get(), area(&it)), (96, before));

        it.place_on(screen, 144);
        assert_eq!((it.row_height(), area(&it).right), (45, before.right - 7));
        it.place_on(screen, 96);
        assert_eq!(area(&it), before);
    }
}
