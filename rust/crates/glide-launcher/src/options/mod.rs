//! The Options window: a list of pages on the left, and OK, Cancel and Apply
//! at the bottom. It edits a copy of the settings, which the launcher takes
//! over on Apply without starting anew.
//!
//! It is painted like the launcher. The text boxes are Windows' own, because
//! typing, selecting and input methods are not worth doing again. The window
//! exists only while it is open.

mod auto_start;
mod controls;
mod form;
mod keyboard;
mod moves;
mod pages;
mod preview;
mod scene;
mod spoken;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Once;

use glide_core::motion;
use glide_core::palette::{Touch, mix};
use glide_core::placement::{self, Rect};
use glide_core::settings::Settings;
use glide_core::shortcut::Shortcut;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, HBRUSH, HDC, InvalidateRect, PAINTSTRUCT, ScreenToClient,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{SetWindowTheme, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE,
    TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, EN_CHANGE, EN_KILLFOCUS, EN_SETFOCUS,
    ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, GetClientRect, GetWindowTextLengthW,
    GetWindowTextW, HICON, HTCAPTION, HTCLIENT, IDC_ARROW, IDC_SIZEALL, IDC_SIZENS, IDC_SIZEWE, IMAGE_ICON,
    LR_DEFAULTCOLOR, LoadCursorW, LoadImageW, RegisterClassExW, SIZE_MINIMIZED, SPI_SETWORKAREA, SW_MINIMIZE,
    SW_RESTORE, SW_SHOW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetCursor,
    SetForegroundWindow, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CAPTURECHANGED, WM_CHAR,
    WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_DPICHANGED, WM_ENTERSIZEMOVE, WM_ERASEBKGND, WM_EXITSIZEMOVE,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCDESTROY,
    WM_NCHITTEST, WM_PAINT, WM_SETCURSOR, WM_SETFOCUS, WM_SETFONT, WM_SETTINGCHANGE, WM_SIZE, WM_SYSCHAR,
    WM_SYSKEYDOWN, WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_APPWINDOW,
    WS_MINIMIZEBOX, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{HSTRING, PCWSTR, w};

use self::controls::{Click, Control, Kind, Painter};
use self::form::Form;
pub(crate) use self::keyboard::takes;
use self::keyboard::{Focus, is_repeat};
use self::moves::{MOVING, Moves};
use self::pages::{Draft, PAGES, Page, Slot};
use self::preview::{Drag, Grip, Preview};
use crate::access::{Access, Described};
use crate::dialog::window_rect;
use crate::gdi::{self, Brush, Canvas, Fit, Font, Picture};
use crate::input::is_held;
use crate::launcher::{self, point};
use crate::layout::{dpi_at, pointer_position, suggested, work_area};
use crate::theme::{self, Faces, NORMAL, SEMIBOLD, Theme, glyph};

const CLASS: PCWSTR = w!("Glide.Options");

// Pixels at 100% scaling.
const SIZE: (i32, i32) = (800, 580);
const TITLE: i32 = 40;
const TITLE_BUTTON: i32 = 46;
const SIDEBAR: i32 = 196;
const PAGE_ROW: i32 = 38;
const FOOTER: i32 = 60;
const PADDING: i32 = 28;

const BOLD: i32 = 700;

/// OK, Cancel and Apply, the last controls of every page.
const FOOTER_BUTTONS: usize = 3;

/// What is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Close,
    Minimize,
    Page(usize),
    Control(usize),
    /// In a control with several places to click: a row or a tab.
    Part(usize, usize),
}

struct Status {
    text: String,
    is_error: bool,
}

struct Fonts {
    title: Font,
    section: Font,
    body: Font,
    small: Font,
    small_bold: Font,
    glyph: Font,
    glyph_small: Font,
    /// The check mark, on its solid box.
    check: Font,
}

impl Fonts {
    fn new(dpi: i32) -> Self {
        let faces = Faces::new(dpi);

        Self {
            title: faces.display(15.0, SEMIBOLD),
            section: faces.text(10.5, SEMIBOLD),
            body: faces.text(10.0, NORMAL),
            small: faces.text(9.0, NORMAL),
            small_bold: faces.text(9.0, SEMIBOLD),
            glyph: faces.icons(11.0, NORMAL),
            glyph_small: faces.icons(8.0, NORMAL),
            check: faces.icons(9.0, BOLD),
        }
    }
}

/// As with the launcher, its state is in cells and nothing stays borrowed
/// during a call that lets Windows send messages.
struct Options {
    window: HWND,
    access: Access,
    /// The scaling of its screen, or the largest at which all of it fits there.
    dpi: Cell<i32>,
    screen_dpi: Cell<i32>,
    is_dragged: Cell<bool>,
    is_minimized: Cell<bool>,
    fonts: RefCell<Rc<Fonts>>,
    logo: RefCell<Logo>,
    theme: RefCell<Rc<Theme>>,
    picture: RefCell<Picture>,

    draft: RefCell<Draft>,
    page: Cell<Page>,
    controls: RefCell<Rc<[Control]>>,
    /// Windows' text boxes among the controls.
    boxes: RefCell<Vec<(HWND, Slot)>>,
    /// The one with the keyboard.
    focused_box: Cell<HWND>,

    focus: Cell<Focus>,
    /// Whether a line shows where the keyboard is.
    shows_focus: Cell<bool>,
    hover: Cell<Option<Target>>,
    /// Where the button of the mouse went down. It counts as a click when it
    /// comes up there too.
    pressed: Cell<Option<Target>>,
    is_pointer_watched: Cell<bool>,
    /// What the wheel turned that is not a whole row yet.
    wheel: Cell<i32>,
    /// The window in the picture, while it is being dragged.
    drag: Cell<Option<Drag>>,
    /// The control that waits for a shortcut.
    recording: Cell<Option<usize>>,
    status: RefCell<Option<Status>>,
    /// Counts them, because the same one again is news too.
    statuses: Cell<i32>,
    moves: Moves,
}

thread_local!(static OPTIONS: RefCell<Option<Rc<Options>>> = const { RefCell::new(None) });

/// Opens the window, or brings the one that is open to the front.
pub(crate) fn show(settings: &Settings) {
    let open = OPTIONS.with_borrow(Clone::clone);

    let (options, how) = if let Some(options) = open {
        (options, SW_RESTORE)
    } else {
        let window = match create_window() {
            Ok(window) => window,
            Err(error) => {
                crate::log::write(format_args!("the Options window could not be opened: {error}"));
                return;
            }
        };
        let screen = work_area(None);
        let options = Rc::new(Options::new(window, screen, dpi_at(None), settings.clone()));
        OPTIONS.set(Some(options.clone()));
        theme::style(window, &options.theme().palette);
        options.place(screen);
        options.build();
        (options, SW_SHOW)
    };

    // SAFETY: the window belongs to this thread.
    unsafe {
        let _ = ShowWindow(options.window, how);
        let _ = SetForegroundWindow(options.window);
    }
}

fn create_window() -> windows::core::Result<HWND> {
    static REGISTER: Once = Once::new();

    // SAFETY: the class outlives the window, and its procedure stays in place.
    unsafe {
        let instance = GetModuleHandleW(None)?.into();

        // Should this fail, there is no such class to make a window of.
        REGISTER.call_once(|| {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hIcon: logo(32),
                hIconSm: logo(16),
                lpszClassName: CLASS,
                ..Default::default()
            });
        });

        // With a caption the window keeps its shadow and its place in the
        // taskbar. WM_NCCALCSIZE then takes the caption away again.
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let title = w!("Glide Options");
        CreateWindowExW(
            WS_EX_APPWINDOW,
            CLASS,
            title,
            style,
            0,
            0,
            100,
            100,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

/// The icon of the program. A test has none.
fn logo(size: i32) -> HICON {
    const NUMBER: usize = 32512;

    // SAFETY: a small number in place of a name is the number of a resource.
    let icon = unsafe {
        GetModuleHandleW(None).and_then(|module| {
            let name = PCWSTR(NUMBER as *const u16);
            LoadImageW(Some(module.into()), name, IMAGE_ICON, size, size, LR_DEFAULTCOLOR)
        })
    };
    icon.map(|icon| HICON(icon.0)).unwrap_or_default()
}

extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let mut answer = None;

    with(|options| {
        if options.window == window {
            answer = options.access.handle(options, message, wparam, lparam);
            answer = answer.or_else(|| options.handle(message, wparam, lparam));
            options.access.look_again(message);
        }
    });

    // SAFETY: passes on what came in.
    answer.unwrap_or_else(|| unsafe { DefWindowProcW(window, message, wparam, lparam) })
}

/// The window, while there is one.
fn with(act: impl FnOnce(&Options)) {
    let options = OPTIONS.try_with(|options| options.borrow().clone()).ok().flatten();

    if let Some(options) = options {
        act(&options);
    }
}

/// The same for those who only want to know what is in it.
pub(crate) fn with_described(act: impl FnOnce(&dyn Described)) {
    with(|options| act(options));
}

/// The one in the title bar.
struct Logo(HICON);

impl Logo {
    fn new(dpi: i32) -> Self {
        Self(logo(gdi::scale(16, dpi)))
    }
}

impl Drop for Logo {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: made by `new`, and no longer drawn.
            let _ = unsafe { DestroyIcon(self.0) };
        }
    }
}

impl Options {
    fn new(window: HWND, screen: Rect, screen_dpi: i32, settings: Settings) -> Self {
        let dpi = placement::fit_dpi(screen, SIZE, screen_dpi);

        Self {
            window,
            access: Access::new(window),
            dpi: Cell::new(dpi),
            screen_dpi: Cell::new(screen_dpi),
            is_dragged: Cell::new(false),
            is_minimized: Cell::new(false),
            fonts: RefCell::new(Rc::new(Fonts::new(dpi))),
            logo: RefCell::new(Logo::new(dpi)),
            theme: RefCell::new(Rc::new(Theme::new(theme::palette(&settings)))),
            picture: RefCell::default(),
            draft: RefCell::new(Draft::new(settings)),
            page: Cell::new(Page::General),
            controls: RefCell::new(Rc::new([])),
            boxes: RefCell::default(),
            focused_box: Cell::default(),
            focus: Cell::new(Focus::Pages),
            shows_focus: Cell::new(false),
            hover: Cell::new(None),
            pressed: Cell::new(None),
            is_pointer_watched: Cell::new(false),
            wheel: Cell::new(0),
            drag: Cell::new(None),
            recording: Cell::new(None),
            status: RefCell::default(),
            statuses: Cell::new(0),
            moves: Moves::new(),
        }
    }

    /// In the middle of a screen.
    fn place(&self, screen: Rect) {
        let (width, height) = (self.scale(SIZE.0), self.scale(SIZE.1));
        let left = screen.left + (screen.width() - width) / 2;
        self.move_to(left, screen.top + (screen.height() - height) / 2);
    }

    fn move_to(&self, left: i32, top: i32) {
        let (width, height) = (self.scale(SIZE.0), self.scale(SIZE.1));
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { SetWindowPos(self.window, None, left, top, width, height, flags) };
    }

    /// Takes over the scaling of its screen, as far as all of it still fits
    /// there. `near` is where Windows would have it, and nothing if that is
    /// where it is. Returns whether anything changed.
    fn set_dpi(&self, screen_dpi: i32, near: Option<Rect>) -> bool {
        let screen = work_area(Some(self.window));
        let dpi = placement::fit_dpi(screen, SIZE, screen_dpi);
        let before = (self.screen_dpi.replace(screen_dpi), self.dpi.replace(dpi));

        if before == (screen_dpi, dpi) {
            return false;
        }

        // Everything that moves has another place now.
        self.moves.stop();

        // The text boxes have the old fonts until they are made anew.
        let _old = self.fonts.replace(Rc::new(Fonts::new(dpi)));
        self.logo.replace(Logo::new(dpi));

        let near = near.or_else(|| window_rect(self.window)).unwrap_or(screen);
        let mut left = near.left + (near.width() - self.scale(SIZE.0)) / 2;
        let mut top = near.top;

        if !self.is_dragged.get() {
            left = placement::clamp_x(screen, left, self.scale(SIZE.0));
            top = placement::clamp_top(screen, top, self.scale(SIZE.1));
        }

        self.move_to(left, top);
        self.build_again();
        true
    }

    /// It may be on another screen now, or have more or less room on this one.
    fn look_at_screen(&self) {
        let has_changed = self.set_dpi(dpi_at(Some(self.window)), None);

        // The picture there is of the screen.
        if !has_changed && self.page.get() == Page::Window {
            self.build();
        }
    }

    fn scale(&self, pixels: i32) -> i32 {
        gdi::scale(pixels, self.dpi.get())
    }

    fn theme(&self) -> Rc<Theme> {
        self.theme.borrow().clone()
    }

    fn fonts(&self) -> Rc<Fonts> {
        self.fonts.borrow().clone()
    }

    fn controls(&self) -> Rc<[Control]> {
        self.controls.borrow().clone()
    }

    fn size(&self) -> (i32, i32) {
        let mut area = Default::default();
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { GetClientRect(self.window, &mut area) };
        (area.right, area.bottom)
    }

    fn redraw(&self) {
        // SAFETY: as above.
        let _ = unsafe { InvalidateRect(Some(self.window), None, false) };
    }

    fn close(&self) {
        // SAFETY: as above.
        let _ = unsafe { DestroyWindow(self.window) };
    }

    /// Nothing means that Windows is to do what it usually does.
    fn handle(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            // All of the window is ours to paint, the title bar too.
            WM_NCCALCSIZE if wparam.0 != 0 => {}
            WM_NCHITTEST => return Some(LRESULT(self.hit_test(point(lparam)) as isize)),
            WM_PAINT => self.paint(),
            WM_ERASEBKGND => return Some(LRESULT(1)),

            WM_MOUSEMOVE => self.on_mouse_move(point(lparam)),
            WM_MOUSELEAVE => {
                self.is_pointer_watched.set(false);
                self.set_hover(None);
            }
            WM_MOUSEWHEEL => self.on_wheel((wparam.0 >> 16) as i16, self.window_point(point(lparam))),
            WM_LBUTTONDOWN => self.on_press(point(lparam)),
            WM_LBUTTONUP => self.on_release(point(lparam)),
            // The button comes up in another window, or not at all.
            WM_CAPTURECHANGED if HWND(lparam.0 as *mut _) != self.window => {
                if self.drag.take().is_some() | self.pressed.take().is_some() {
                    self.redraw();
                }
            }
            WM_SETCURSOR if lparam.0 as u32 & 0xFFFF == HTCLIENT && self.show_grip() => {
                return Some(LRESULT(1));
            }

            // Minimized it has no size. It looks at its screen when it is back.
            WM_DPICHANGED | WM_SETTINGCHANGE if self.is_minimized.get() => {}
            WM_DPICHANGED => {
                self.set_dpi((wparam.0 & 0xFFFF) as i32, suggested(lparam));
            }
            // So it is after a change of resolution, or when the taskbar moves.
            WM_SETTINGCHANGE if wparam.0 == SPI_SETWORKAREA.0 as usize => self.look_at_screen(),
            WM_SIZE if wparam.0 == SIZE_MINIMIZED as usize => self.is_minimized.set(true),
            WM_SIZE if self.is_minimized.take() => self.look_at_screen(),
            WM_ENTERSIZEMOVE => self.is_dragged.set(true),
            WM_EXITSIZEMOVE => {
                self.is_dragged.set(false);
                self.look_at_screen();
            }

            WM_TIMER if wparam.0 == MOVING => self.go_on_moving(),

            // The one that asked for a shortcut may still be down.
            WM_KEYDOWN | WM_SYSKEYDOWN if self.recording.get().is_some() => {
                if !is_repeat(lparam) {
                    self.record(wparam.0 as u16);
                }
            }
            WM_CHAR | WM_SYSCHAR if self.recording.get().is_some() => {}
            // Back from another window. A text box had it, which Windows forgets.
            WM_SETFOCUS if !self.is_inside(HWND(wparam.0 as *mut _)) => self.pass_focus(),
            WM_COMMAND => self.on_box((wparam.0 >> 16) as u32 & 0xFFFF, HWND(lparam.0 as *mut _)),
            WM_CTLCOLOREDIT => {
                let theme = self.theme();
                Canvas(HDC(wparam.0 as *mut _)).box_colors(theme.palette.ink, theme.palette.field);
                let HBRUSH(brush) = theme.field.0;
                return Some(LRESULT(brush as isize));
            }

            WM_CLOSE => self.close(),
            // The last message, when the text boxes are gone too. Windows still
            // has to clean up after it.
            WM_NCDESTROY => {
                OPTIONS.take();
                return None;
            }
            _ => return None,
        }

        Some(LRESULT(0))
    }

    // Pages

    /// Makes the controls of the page anew.
    fn build(&self) {
        let old_boxes = self.boxes.take();
        self.focused_box.take();
        self.hover.set(None);
        self.pressed.set(None);
        self.drag.set(None);
        self.recording.set(None);
        self.forget_refusal();

        let (width, height) = self.size();
        let left = self.scale(SIDEBAR) + self.scale(PADDING);
        let top = self.scale(TITLE) + self.scale(22);
        let right = width - self.scale(PADDING);
        let mut form = Form::new(self, left, top, right);
        pages::fill(self.page.get(), &mut form);
        let (mut controls, boxes) = form.finish();
        controls.extend(self.footer(right, height));

        self.controls.replace(controls.into());
        self.boxes.replace(boxes);
        self.keep_focus();

        for (text_box, _) in old_boxes {
            // SAFETY: the box belongs to this thread.
            let _ = unsafe { DestroyWindow(text_box) };
        }

        self.redraw();
    }

    /// In the order of the Tab key; the last one is at the right.
    fn footer(&self, right: i32, window_height: i32) -> [Control; FOOTER_BUTTONS] {
        let (width, height) = (self.scale(96), self.scale(32));
        let footer = self.scale(FOOTER);
        let top = window_height - footer + (footer - height) / 2;
        let button = |place: i32, text, click, is_primary| Control {
            area: Rect::at(right - width - place * (width + self.scale(8)), top, width, height),
            kind: Kind::Button { text, click, is_primary, is_enabled: true },
        };

        let apply: Click = |it| {
            it.apply();
        };

        [
            button(2, "OK", Self::accept, true),
            button(1, "Cancel", Self::close, false),
            button(0, "Apply", apply, false),
        ]
    }

    fn accept(&self) {
        if self.apply() {
            self.close();
        }
    }

    /// Makes one of Windows' text boxes, with the text it is to edit.
    fn create_box(&self, area: Rect, slot: Slot) -> HWND {
        let text = HSTRING::from(slot.read(&mut self.draft.borrow_mut()));
        let kind = if slot.has_lines() {
            WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32) | WS_VSCROLL
        } else {
            WINDOW_STYLE(ES_AUTOHSCROLL as u32)
        };

        // SAFETY: the text is copied, and the font outlives the box.
        unsafe {
            let text_box = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                &text,
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | kind,
                area.left,
                area.top,
                area.width(),
                area.height(),
                Some(self.window),
                None,
                None,
                None,
            )
            .unwrap_or_default();

            let font = WPARAM(self.fonts().body.0.0 as usize);
            SendMessageW(text_box, WM_SETFONT, Some(font), Some(LPARAM(1)));
            let is_dark = self.theme().palette.is_dark;
            let theme = if is_dark { w!("DarkMode_Explorer") } else { w!("Explorer") };
            let _ = SetWindowTheme(text_box, theme, PCWSTR::null());
            text_box
        }
    }

    /// One of the text boxes has something to say.
    fn on_box(&self, what: u32, text_box: HWND) {
        let slot = self.boxes.borrow().iter().find(|(window, _)| *window == text_box).map(|&(_, slot)| slot);

        let Some(slot) = slot else {
            return;
        };

        match what {
            EN_CHANGE => slot.write(&mut self.draft.borrow_mut(), &text_of(text_box)),
            EN_SETFOCUS => {
                let is_it = |control: &Control| matches!(control.kind, Kind::TextBox { window, .. } if window == text_box);
                self.focused_box.set(text_box);
                self.focus_clicked(self.controls().iter().position(is_it));
            }
            EN_KILLFOCUS => {
                self.focused_box.take();
            }
            _ => return,
        }

        self.redraw();
    }

    /// Takes on the colors of the draft, so that they can be seen before they
    /// are applied.
    fn apply_theme(&self) {
        let palette = theme::palette(&self.draft.borrow().settings);

        if palette != self.theme().palette {
            theme::style(self.window, &palette);
            self.theme.replace(Rc::new(Theme::new(palette)));
            self.build();
        }
    }

    /// Has the launcher take over the draft and save it. A shortcut that
    /// another program has is refused; the draft keeps it for another try.
    fn apply(&self) -> bool {
        let (settings, auto_start) = {
            let draft = self.draft.borrow();
            (draft.settings.clone().tidy(), draft.auto_start)
        };

        let mut answer = (None, Ok(()));
        launcher::with(|launcher| answer = launcher.save_settings(settings));
        self.say_how_it_went(answer, auto_start::set(auto_start))
    }

    /// Whether all of it is in use and saved, which it also says in words.
    fn say_how_it_went(&self, answer: (Option<String>, std::io::Result<()>), has_entry: bool) -> bool {
        // It is the first one on its page.
        let is_field = |control: &Control| matches!(control.kind, Kind::Shortcut { .. });

        if answer.0.is_some()
            && let Some(field) = self.controls().iter().position(is_field)
        {
            self.refuse(field);
        }

        let error = match answer {
            (Some(error), _) => Some(format!("{error} Pick another shortcut.")),
            (None, Err(error)) => Some(format!("The settings are in use, but could not be saved: {error}")),
            (None, Ok(())) if !has_entry => {
                Some("Settings saved, but Windows refused the startup entry.".to_owned())
            }
            (None, Ok(())) => None,
        };

        let is_error = error.is_some();
        let text = error.unwrap_or_else(|| "Settings saved and applied.".to_owned());
        self.set_status(text, is_error);
        !is_error
    }

    fn set_status(&self, text: String, is_error: bool) {
        self.status.replace(Some(Status { text, is_error }));
        self.statuses.set(self.statuses.get() + 1);
        self.redraw();
    }

    // Input

    fn window_point(&self, (x, y): (i32, i32)) -> (i32, i32) {
        let mut at = POINT { x, y };
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { ScreenToClient(self.window, &mut at) };
        (at.x, at.y)
    }

    fn hit_test(&self, at: (i32, i32)) -> u32 {
        let at = self.window_point(at);
        let is_title = (0..self.scale(TITLE)).contains(&at.1) && self.target(at).is_none();
        if is_title { HTCAPTION } else { HTCLIENT }
    }

    fn control_at(&self, at: (i32, i32)) -> Option<usize> {
        self.controls().iter().position(|control| control.is_live() && control.area.contains(at))
    }

    fn target(&self, (x, y): (i32, i32)) -> Option<Target> {
        let (title, (right, bottom)) = (self.scale(TITLE), self.size());

        // The pointer may be let go of anywhere.
        if !Rect::at(0, 0, right, bottom).contains((x, y)) {
            return None;
        }

        if y < title {
            let from_right = right - x;
            let width = self.scale(TITLE_BUTTON);

            return match () {
                _ if from_right <= width => Some(Target::Close),
                _ if from_right <= 2 * width => Some(Target::Minimize),
                _ => None,
            };
        }

        if x < self.scale(SIDEBAR) {
            let page = (y - title - self.scale(12)).div_euclid(self.scale(PAGE_ROW));
            return usize::try_from(page).ok().filter(|&page| page < PAGES.len()).map(Target::Page);
        }

        let number = self.control_at((x, y))?;

        Some(match self.part_at(&self.controls()[number], (x, y)) {
            Some(part) => Target::Part(number, part),
            None => Target::Control(number),
        })
    }

    /// While the button is down on one thing, the others do not answer.
    fn touch(&self, target: Target) -> Touch {
        let is_here = self.hover.get() == Some(target);

        match self.pressed.get() {
            None if is_here => Touch::Hovered,
            Some(pressed) if is_here && pressed == target => Touch::Pressed,
            _ => Touch::None,
        }
    }

    fn set_hover(&self, target: Option<Target>) {
        if self.hover.replace(target) != target {
            self.redraw();
        }
    }

    fn on_mouse_move(&self, at: (i32, i32)) {
        if let Some(drag) = self.drag.get() {
            if let Some(preview) = self.preview() {
                preview.drag(&mut self.draft.borrow_mut().settings, drag, at);
                self.redraw();
            }

            return;
        }

        if !self.is_pointer_watched.replace(true) {
            let mut watch = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.window,
                dwHoverTime: 0,
            };
            // SAFETY: the structure says how big it is.
            let _ = unsafe { TrackMouseEvent(&mut watch) };
        }

        self.set_hover(self.target(at));
    }

    /// `turned` is 120 for a notch away from the user, and less for a touchpad.
    fn on_wheel(&self, turned: i16, at: (i32, i32)) {
        const NOTCH: i32 = 120;
        const ROWS: i32 = 3;

        let controls = self.controls();
        let is_list = |number: &usize| matches!(controls[*number].kind, Kind::Table(_));

        if let Some(number) = self.control_at(at).filter(is_list) {
            let turned = self.wheel.get() - i32::from(turned) * ROWS;
            self.wheel.set(turned % NOTCH);
            self.scroll_list(number, (turned / NOTCH) as isize);
            // Another row is under the pointer now.
            self.on_mouse_move(at);
        }
    }

    /// The picture of the Window page.
    fn preview(&self) -> Option<Preview> {
        self.controls.borrow().iter().find_map(|control| match control.kind {
            Kind::Preview(preview) => Some(preview),
            _ => None,
        })
    }

    fn on_press(&self, at: (i32, i32)) {
        let preview = self.preview().filter(|preview| preview.frame.contains(at));
        let drag = preview.and_then(|preview| preview.press(&self.draft.borrow().settings, at));

        let target = self.target(at);
        self.drag.set(drag);
        self.hover.set(target);
        self.pressed.set(target.filter(|_| drag.is_none()));
        self.recording.set(None);
        self.shows_focus.set(false);
        self.forget_refusal();

        match target {
            Some(Target::Page(_)) => self.focus_clicked(None),
            Some(Target::Control(number) | Target::Part(number, _)) => self.focus_clicked(Some(number)),
            _ => {}
        }

        // SAFETY: the window belongs to this thread. The first call takes the
        // keyboard away from a text box.
        unsafe {
            let _ = SetFocus(Some(self.window));
            SetCapture(self.window);
        }

        self.redraw();
    }

    fn on_release(&self, at: (i32, i32)) {
        let (target, pressed) = (self.target(at), self.pressed.take());
        self.drag.take();
        // SAFETY: gives back what `on_press` took.
        let _ = unsafe { ReleaseCapture() };

        if let Some(target) = target.filter(|_| target == pressed) {
            self.on_click(target);
        }

        // There may be something else under the pointer now.
        self.hover.set(self.target(at));
        self.redraw();
    }

    /// Shows with the pointer what a press would take hold of.
    fn show_grip(&self) -> bool {
        let grip = self.drag.get().map(|drag| drag.grip).or_else(|| {
            let POINT { x, y } = pointer_position();
            let at = self.window_point((x, y));
            let preview = self.preview().filter(|preview| preview.frame.contains(at))?;
            preview.grip_at(&self.draft.borrow().settings, at)
        });

        let cursor = match grip {
            Some(Grip::Left | Grip::Right) => IDC_SIZEWE,
            Some(Grip::Rows) => IDC_SIZENS,
            Some(Grip::Move) => IDC_SIZEALL,
            None => return false,
        };
        // SAFETY: the cursor is one of Windows' own.
        unsafe { SetCursor(LoadCursorW(None, cursor).ok()) };
        true
    }

    fn on_click(&self, target: Target) {
        let (number, part) = match target {
            Target::Close => return self.close(),
            Target::Minimize => {
                // SAFETY: as above.
                let _ = unsafe { ShowWindow(self.window, SW_MINIMIZE) };
                return;
            }
            Target::Page(page) => return self.go_to(page),
            Target::Control(number) => (number, None),
            Target::Part(number, part) => (number, Some(part)),
        };

        self.click(number, &self.controls()[number], part);
    }

    /// Takes the keys that are down as the shortcut that was asked for.
    fn record(&self, key: u16) {
        self.forget_refusal();

        match VIRTUAL_KEY(key) {
            VK_ESCAPE => {
                self.recording.set(None);
                return self.redraw();
            }
            // The key itself is still to come.
            VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN | VK_RWIN | VK_LSHIFT | VK_RSHIFT | VK_LCONTROL
            | VK_RCONTROL | VK_LMENU | VK_RMENU => return,
            _ => {}
        }

        let held = [
            (is_held(VK_CONTROL), MOD_CONTROL),
            (is_held(VK_SHIFT), MOD_SHIFT),
            (is_held(VK_MENU), MOD_ALT),
            (is_held(VK_LWIN) || is_held(VK_RWIN), MOD_WIN),
        ];
        let modifiers = held.iter().filter(|(is_held, _)| *is_held).fold(0, |all, (_, key)| all | key.0);
        let shortcut = Shortcut { modifiers, key: key.into() };

        // Only what can be read back from the settings.
        if Shortcut::from_spec(&shortcut.to_string()) != Some(shortcut) {
            if let Some(field) = self.recording.get() {
                self.refuse(field);
            }

            let text = "That cannot be a shortcut. Hold Ctrl, Alt, Shift or Win with a letter, \
                        digit, F-key, Space or /.";
            return self.set_status(text.to_owned(), true);
        }

        let controls = self.controls();

        if let Some(Kind::Shortcut { set, .. }) =
            self.recording.take().and_then(|number| controls.get(number)).map(|control| &control.kind)
        {
            set(&mut self.draft.borrow_mut(), shortcut);
        }

        self.status.take();
        self.redraw();
    }

    // Painting

    fn paint(&self) {
        let mut paint = PAINTSTRUCT::default();

        // SAFETY: the window belongs to this thread, and each begin has its
        // end.
        let target = unsafe { BeginPaint(self.window, &mut paint) };
        self.draw_part(target, gdi::from_win(paint.rcPaint));
        let _ = unsafe { EndPaint(self.window, &paint) };
    }

    /// Draws what is in `area` anew, and copies the window to `target`.
    fn draw_part(&self, target: HDC, area: Rect) {
        let (width, height) = self.size();
        self.picture.borrow_mut().paint(target, (width, height), area, |canvas, area| {
            self.draw(canvas, area, width, height);
        });
    }

    /// Draws all that reaches into `area`.
    fn draw(&self, canvas: Canvas, area: Rect, width: i32, height: i32) {
        let (theme, fonts) = (self.theme(), self.fonts());
        let colors = &theme.palette;
        canvas.fill(Rect::at(0, 0, width, height), &theme.side);

        // The page lies on a panel with one round corner; the others are past
        // the edges of the window.
        let edge = self.scale(1);
        let panel = Rect {
            left: self.scale(SIDEBAR),
            top: self.scale(TITLE),
            right: width + self.scale(20),
            bottom: height + self.scale(20),
        };
        let inside = Rect { left: panel.left + edge, top: panel.top + edge, ..panel };
        canvas.rounded(panel, self.scale(10), &theme.border);
        canvas.rounded(inside, self.scale(9), &theme.page);

        if area.top < panel.top {
            self.draw_title(canvas, &theme, &fonts, width);
        }

        if area.left < panel.left {
            self.draw_pages(canvas, &theme, &fonts);
        }

        let mut draft = self.draft.borrow_mut();
        let mut painter = Painter { it: self, theme: &theme, fonts: &fonts, canvas, draft: &mut draft };

        for (number, control) in self.controls.borrow().iter().enumerate() {
            if control.area.overlaps(area) {
                painter.draw(number, control);
            }
        }

        let top = height - self.scale(FOOTER);
        canvas.fill(Rect { left: panel.left, top, right: width, bottom: top + edge }, &theme.border);

        if let Some((area, radius)) = self.focus_line().filter(|_| self.shows_focus.get()) {
            canvas.ring(area, radius, self.scale(2), colors.ink);
        }

        if let Some(Status { text, is_error }) = &*self.status.borrow() {
            let area = Rect {
                left: panel.left + self.scale(PADDING),
                top: top + self.scale(6),
                right: width - self.scale(350),
                bottom: height - self.scale(2),
            };

            // An error is told by its weight and by a sign, which stands in the
            // margin: there is just enough room for the words.
            if *is_error {
                let size = self.scale(16);
                let sign = Rect::at(area.left - self.scale(6) - size, area.top, size, size);
                canvas.sign(&fonts.glyph, glyph::ERROR, sign, colors.ink);
            }

            canvas.font(if *is_error { &fonts.small_bold } else { &fonts.small });
            canvas.text(text, area, Fit::Wrapped, colors.ink);
        }
    }

    fn draw_title(&self, canvas: Canvas, theme: &Theme, fonts: &Fonts, width: i32) {
        let height = self.scale(TITLE);
        let logo = self.scale(16);
        canvas.icon(self.logo.borrow().0, self.scale(14), (height - logo) / 2, logo);

        let title = Rect { left: self.scale(40), top: 0, right: width / 2, bottom: height };
        canvas.font(&fonts.small);
        canvas.text("Glide Options", title, Fit::Left, theme.palette.ink);

        let button = self.scale(TITLE_BUTTON);

        for (place, target) in [(1, Target::Close), (2, Target::Minimize)] {
            let area = Rect::at(width - place * button, 0, button, height);
            let colors = &theme.palette;

            let (ground, color) = match (target, self.touch(target)) {
                (Target::Close, Touch::Hovered) => (colors.ink, colors.on_ink),
                (Target::Close, Touch::Pressed) => (colors.shaded(colors.ink, Touch::Pressed), colors.on_ink),
                (_, touch) => (colors.shaded(colors.side, touch), colors.ink),
            };
            canvas.fill(area, &Brush::new(ground));

            if target == Target::Close {
                canvas.sign(&fonts.glyph_small, glyph::CLOSE, area, color);
            } else {
                // The sign of the font lies between two pixels, where it is pale.
                let (length, thickness) = (self.scale(10), self.scale(1));
                let line =
                    Rect::at(area.left + (button - length) / 2, (height - thickness) / 2, length, thickness);
                canvas.fill(line, &Brush::new(color));
            }
        }
    }

    /// A page in the list on the left.
    fn page_area(&self, number: usize) -> Rect {
        let (edge, gap, height) = (self.scale(8), self.scale(2), self.scale(PAGE_ROW));
        let top = self.scale(TITLE) + self.scale(12) + number as i32 * height;
        Rect { left: edge, top: top + gap, right: self.scale(SIDEBAR) - edge, bottom: top + height - gap }
    }

    fn draw_pages(&self, canvas: Canvas, theme: &Theme, fonts: &Fonts) {
        let colors = &theme.palette;
        let marker = self.page_marker();
        let touched = (0..PAGES.len()).find(|&number| self.touch(Target::Page(number)) != Touch::None);

        // At rest the marker covers all of its row.
        if let Some(number) = touched
            && self.page_area(number) != marker
        {
            let ground = colors.shaded(colors.side, self.touch(Target::Page(number)));
            canvas.rounded(self.page_area(number), self.scale(6), &Brush::new(ground));
        }

        let ground = colors.shaded(colors.side_selection, self.touch(Target::Page(self.page_number())));
        canvas.rounded(marker, self.scale(6), &Brush::new(ground));

        let gap = self.scale(11) - self.scale(2);
        let bar = Rect {
            left: marker.left,
            top: marker.top + gap,
            right: marker.left + self.scale(3),
            bottom: marker.bottom - gap,
        };
        canvas.rounded(bar, self.scale(2), &theme.ink);

        for (number, (_, sign, label)) in PAGES.into_iter().enumerate() {
            let row = self.page_area(number);
            let share = motion::cover(marker.top, row.top, row.height());

            let sign_area = Rect { left: row.left + self.scale(10), right: row.left + self.scale(32), ..row };
            canvas.sign(&fonts.glyph, sign, sign_area, mix(colors.ink, colors.dim, share));
            canvas.font(&fonts.body);
            let label_area = Rect { left: row.left + self.scale(42), ..row };
            let share = if touched == Some(number) { 1.0 } else { share };
            canvas.text(label, label_area, Fit::Left, mix(colors.ink, colors.dim, share));
        }
    }
}

fn text_of(window: HWND) -> String {
    // SAFETY: the window belongs to this thread, and the buffer says how big it
    // is.
    unsafe {
        let mut text = vec![0; GetWindowTextLengthW(window).max(0) as usize + 1];
        let length = GetWindowTextW(window, &mut text).max(0) as usize;
        String::from_utf16_lossy(&text[..length])
    }
}

#[cfg(test)]
mod tests {
    use glide_core::settings::{CustomCommand, Hotkey, Theme as Choice};
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::Controls::EM_REPLACESEL;
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_VOLUME_UP;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, SPI_SETDESKWALLPAPER, SetWindowLongPtrW, WM_GETFONT, WS_POPUP,
    };

    use super::pages::Place;
    use super::*;

    /// The one at 170 is what fits on a screen of 1080 lines at 200%.
    pub(super) const SCALINGS: [i32; 6] = [96, 120, 144, 170, 192, 288];

    /// On a screen with room for it at every scaling.
    pub(super) fn open(settings: Settings, dpi: i32) -> Rc<Options> {
        open_on(Rect::at(0, 0, 4000, 3000), settings, dpi)
    }

    fn open_on(screen: Rect, settings: Settings, dpi: i32) -> Rc<Options> {
        let window = create_window().unwrap();
        // Windows makes one with a caption no larger than the screen.
        // SAFETY: the window belongs to this thread.
        unsafe { SetWindowLongPtrW(window, GWL_STYLE, (WS_POPUP | WS_CLIPCHILDREN).0 as isize) };
        let options = Rc::new(Options::new(window, screen, dpi, settings));
        OPTIONS.set(Some(options.clone()));
        options.place(screen);
        options
    }

    pub(super) fn draw(options: &Options) {
        let (width, height) = options.size();
        let whole = Rect::at(0, 0, width, height);
        gdi::measure(options.window, |canvas| options.draw(canvas, whole, width, height));
    }

    pub(super) fn draw_page(options: &Options, page: Page) {
        options.page.set(page);
        options.build();
        draw(options);
    }

    /// Settings as a hand edit could leave them.
    pub(super) fn odd() -> Settings {
        Settings {
            hotkey: Hotkey { modifiers: Vec::new(), key: String::new(), ..Hotkey::default() },
            theme: Choice::Light,
            max_results: 500,
            search_filters: Vec::new(),
            web_searches: Vec::new(),
            custom_commands: vec![CustomCommand::default(); 40],
            ..Settings::default()
        }
    }

    #[test]
    fn every_page_fits_at_every_scaling() {
        for settings in [Settings::default(), odd()] {
            for dpi in SCALINGS {
                let options = open(settings.clone(), dpi);
                let (width, height) = options.size();
                let (left, bottom) = (options.scale(SIDEBAR), height - options.scale(FOOTER));

                for (page, ..) in PAGES {
                    draw_page(&options, page);

                    let controls = options.controls();
                    let (page_controls, footer) = controls.split_last_chunk::<3>().unwrap();
                    assert!(footer.iter().all(|control| control.area.top > bottom));

                    for Control { area, kind } in page_controls {
                        // The edge of a panel on a full page reaches the line
                        // above the footer. What is in the panel does not.
                        let over = if let Kind::Panel(_) = kind { options.scale(4) } else { 0 };
                        assert!(area.left > left && area.right < width, "{page:?} at {dpi}: {area:?}");
                        assert!(area.bottom <= bottom + over, "{page:?} at {dpi}: {area:?}");
                    }
                }

                options.close();
            }
        }
    }

    /// Every text has the room it needs. Only what the user wrote into a list
    /// is ever shortened.
    #[test]
    fn no_text_is_cut_off() {
        let sized = |rows| {
            let mut settings = Settings::default();
            let layout = &mut settings.layout;

            for spot in [&mut layout.launcher, &mut layout.explorer_bar, &mut layout.dialog_bar] {
                (spot.custom, spot.width, spot.rows) = (true, 1200, rows);
            }

            settings
        };

        let wrong = RefCell::new(Vec::new());
        let check = |options: &Options, what: &str| {
            let mut written = Vec::new();

            for control in &*options.controls() {
                if let Kind::Table(table) = &control.kind {
                    written.extend((table.cells)(&mut options.draft.borrow_mut()).into_iter().flatten());
                }
            }

            for text in gdi::tests::texts(|| draw(options)) {
                if text.is_cut_off() || (text.is_shortened() && !written.contains(&text.text)) {
                    wrong.borrow_mut().push(format!("{what} at {}: {text:?}", options.dpi.get()));
                }
            }
        };

        let all = [Settings::default(), odd(), sized(15), sized(0)];

        for (settings, dpi) in all.iter().flat_map(|settings| SCALINGS.map(|dpi| (settings, dpi))) {
            let options = open(settings.clone(), dpi);

            for (page, _, name) in PAGES {
                draw_page(&options, page);
                check(&options, name);
            }

            draw_page(&options, Page::Window);

            for (name, mode) in controls::TABS {
                options.draft.borrow_mut().tab = mode;
                options.build();
                check(&options, name);
            }

            draw_page(&options, Page::Hotkey);

            for number in 0..options.controls().len() {
                if let Kind::Shortcut { .. } = options.controls()[number].kind {
                    options.recording.set(Some(number));
                    check(&options, "waiting");
                }
            }

            options.record(VK_VOLUME_UP.0);
            check(&options, "a refused combination");
            assert!(gdi::tests::texts(|| draw(&options)).iter().any(|text| text.text == glyph::ERROR));

            for was_restored in [true, false] {
                let longest = Shortcut::from_spec("Ctrl+Shift+Alt+Win+Space").unwrap();
                options.say_how_it_went((Some(launcher::taken(longest, was_restored)), Ok(())), true);
                check(&options, "a taken shortcut");
            }

            options.say_how_it_went((None, Err(std::io::Error::from_raw_os_error(5))), true);
            check(&options, "a file that is locked");
            options.say_how_it_went((None, Ok(())), false);
            check(&options, "no startup entry");
            options.close();
        }

        let wrong = wrong.into_inner();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The window after these parts of it were drawn anew.
    pub(super) fn pixels(options: &Options, parts: &[Rect]) -> Vec<u32> {
        let (width, height) = options.size();
        // The last one draws nothing, and copies the window if nothing else did.
        let parts = parts.iter().copied().chain([Rect::default()]);
        gdi::tests::pixels(width, height, |dc| parts.for_each(|part| options.draw_part(dc, part)))
    }

    #[test]
    fn only_the_logo_has_a_color() {
        gdi::tests::IS_GREY.set(true);

        for theme in [Choice::Dark, Choice::Light] {
            let options = open(Settings { theme, ..odd() }, 96);
            let (width, height) = options.size();
            let logo = Rect::at(options.scale(14), 0, options.scale(16), options.scale(TITLE));

            let check = |what: &str| {
                let pixels = pixels(&options, &[Rect::at(0, 0, width, height)]);
                let colored = (0..).zip(&pixels).find(|&(at, &pixel)| {
                    let (x, y) = (at % width, at / width);
                    !gdi::tests::is_grey(pixel) && !logo.overlaps(Rect::at(x, y, 1, 1))
                });
                assert_eq!(colored, None, "{what}, {theme:?}");
                assert!(pixels.iter().max() > Some(&0xE0E0E0) && pixels.iter().min() < Some(&0x202020));
            };

            for (page, _, name) in PAGES {
                draw_page(&options, page);
                check(name);

                for number in 0..options.controls().len() {
                    for target in [Target::Control(number), Target::Part(number, 1)] {
                        options.hover.set(Some(target));
                        options.pressed.set((number % 2 == 0).then_some(target));
                        options.focus.set(options.focus_of(number));
                        options.shows_focus.set(true);
                        check(name);
                    }
                }
            }

            draw_page(&options, Page::Window);

            for (name, mode) in controls::TABS {
                options.draft.borrow_mut().tab = mode;
                options.build();
                let preview = options.preview().unwrap();
                let settings = &options.draft.borrow().settings.clone();
                let window = preview.view(settings);
                let window = window.map(window.scene.window);
                let middle = (window.left + window.width() / 2, window.top + window.height() / 2);
                options.drag.set(preview.press(settings, middle));
                assert!(options.drag.get().is_some());
                check(name);
                options.drag.set(None);
            }

            for target in [Target::Close, Target::Minimize, Target::Page(1)] {
                options.hover.set(Some(target));
                options.pressed.set(None);
                check("the frame");
                options.pressed.set(Some(target));
                check("the frame, pressed");
            }

            draw_page(&options, Page::Hotkey);
            let shortcut = |control: &Control| matches!(control.kind, Kind::Shortcut { .. });
            options.recording.set(options.controls().iter().position(shortcut));
            check("waiting");
            options.record(VK_VOLUME_UP.0);
            check("refused");
            options.close();
        }
    }

    #[test]
    fn it_is_no_larger_than_its_screen() {
        for screen in [work_area(None), Rect::at(1920, -200, 1920, 984), Rect::at(0, 0, 1024, 720)] {
            for dpi in [96, 144, 192, 288] {
                let options = open_on(screen, Settings::default(), dpi);
                let area = window_rect(options.window).unwrap();
                assert!(area.left >= screen.left && area.right <= screen.right, "{dpi}: {area:?}");
                assert!(area.top >= screen.top && area.bottom <= screen.bottom, "{dpi}: {area:?}");

                // Only as much smaller as it has to be.
                let is_whole = area.width() == gdi::scale(SIZE.0, dpi);
                let is_full = (screen.width() - area.width()).min(screen.height() - area.height()) < 20;
                assert!(is_whole || is_full, "{dpi}: {area:?}");
                options.close();
            }
        }
    }

    /// Tells the window that its screen has this scaling now, as Windows does.
    pub(super) fn rescale(options: &Options, dpi: i32, place: Option<Rect>) {
        let place = place.map(|Rect { left, top, right, bottom }| RECT { left, top, right, bottom });
        let place = place.as_ref().map_or(0, |place| place as *const RECT as isize);
        options.handle(WM_DPICHANGED, WPARAM((dpi << 16 | dpi) as usize), LPARAM(place));
    }

    /// The largest scaling up to 150% at which it fits on the screen of a test.
    pub(super) fn larger() -> i32 {
        placement::fit_dpi(work_area(None), SIZE, 144)
    }

    /// How big everything is. Notes are as tall as their text.
    fn sizes(options: &Options) -> ((i32, i32), Vec<Rect>, i32) {
        let areas = options.controls().iter().map(|control| control.area).collect();
        let line =
            gdi::measure(options.window, |canvas| canvas.wrapped_height(&options.fonts().title, "A", 99));
        (options.size(), areas, line)
    }

    #[test]
    fn it_follows_a_change_of_scaling() {
        let at = |dpi| {
            let options = open(Settings::default(), dpi);
            draw_page(&options, Page::FileSearch);
            let sizes = sizes(&options);
            options.close();
            sizes
        };
        let (small, large) = (at(96), at(larger()));
        assert_ne!(small, large);

        let options = open(Settings::default(), 96);
        draw_page(&options, Page::FileSearch);

        for _ in 0..2 {
            rescale(&options, 144, None);
            draw(&options);
            assert!(options.page.get() == Page::FileSearch);
            assert_eq!(sizes(&options), large);

            for (text_box, _) in &*options.boxes.borrow() {
                // SAFETY: the box belongs to this thread.
                let font = unsafe { SendMessageW(*text_box, WM_GETFONT, None, None) }.0;
                assert_eq!(font, options.fonts().body.0.0 as isize);
            }

            rescale(&options, 96, None);
            draw(&options);
            assert_eq!(sizes(&options), small);
        }

        options.close();
    }

    #[test]
    fn it_goes_where_windows_wants_it() {
        let screen = work_area(None);
        let options = open_on(screen, Settings::default(), 96);
        let place = || window_rect(options.window).unwrap();
        // This has some room around it on the smallest of screens.
        const DPI: i32 = 108;
        let (width, height) = (gdi::scale(SIZE.0, DPI), gdi::scale(SIZE.1, DPI));

        // The middle and the top of what is proposed, which may be larger than
        // what fits.
        let wanted = Rect::at(screen.left + 5, screen.top + 3, width + 40, height + 200);
        rescale(&options, DPI, Some(wanted));
        assert_eq!(place(), Rect::at(screen.left + 25, screen.top + 3, width, height));

        // Off the screen only when the user drags it there.
        let wanted = Rect::at(screen.right - 100, screen.top - 50, 800, 580);
        rescale(&options, 96, Some(wanted));
        assert_eq!(place(), Rect::at(screen.right - 800, screen.top, 800, 580));

        let wanted = Rect::at(screen.right - 100, screen.top - 50, width, height);
        options.handle(WM_ENTERSIZEMOVE, WPARAM(0), LPARAM(0));
        rescale(&options, DPI, Some(wanted));
        assert_eq!(place(), wanted);
        options.close();
    }

    /// A screen can change in ways that come without a word about scaling.
    #[test]
    fn it_looks_again_when_its_screen_may_be_another() {
        let screen = work_area(None);
        let size = |dpi| (gdi::scale(SIZE.0, dpi), gdi::scale(SIZE.1, dpi));
        // What Windows says of the screens of a test.
        let real = size(placement::fit_dpi(screen, SIZE, dpi_at(None)));
        let tell = |options: &Options, message, what: u32| {
            options.handle(message, WPARAM(what as usize), LPARAM(0));
            options.size()
        };

        // The taskbar takes another part of the screen.
        let options = open(Settings::default(), 120);
        assert_eq!(tell(&options, WM_SETTINGCHANGE, SPI_SETDESKWALLPAPER.0), size(120));
        assert_eq!(tell(&options, WM_SETTINGCHANGE, SPI_SETWORKAREA.0), real);
        options.close();

        // It was dragged to a smaller one of the same scaling.
        let options = open(Settings::default(), 120);
        tell(&options, WM_ENTERSIZEMOVE, 0);
        assert_eq!(tell(&options, WM_EXITSIZEMOVE, 0), real);
        options.close();

        // Minimized it has no size, and waits until it comes back.
        let options = open(Settings::default(), 120);
        tell(&options, WM_SIZE, SIZE_MINIMIZED);
        rescale(&options, 144, None);
        assert_eq!(options.size(), size(120));
        assert_eq!(tell(&options, WM_SIZE, 0), real);
        options.close();
    }

    /// Everything but the buttons that save or open something.
    #[test]
    fn everything_can_be_clicked() {
        const HARMLESS: [&str; 6] = ["Add", "Remove", "Move up", "Move down", "Reset", "Reset to default"];

        let click_all = |settings: Settings, page: Page| {
            let options = open(settings, 96);
            options.page.set(page);
            options.build();

            // Clicks change what is on the page, so each looks again.
            for round in 0..400 {
                let controls = options.controls();
                let area = controls[round % controls.len()].area;
                let step = round as i32 * 7;
                let at = (area.left + step % area.width(), area.top + step % area.height());

                let is_harmless = match options.target(at) {
                    Some(Target::Control(number)) => match controls[number].kind {
                        Kind::Button { text, .. } => HARMLESS.contains(&text),
                        _ => true,
                    },
                    Some(Target::Part(..)) => true,
                    _ => false,
                };

                if is_harmless {
                    // Drawing takes far longer than all of the rest.
                    let draw = || {
                        if round % 5 == 0 {
                            draw(&options);
                        }
                    };
                    options.on_mouse_move(at);
                    draw();
                    options.on_press(at);
                    options.on_mouse_move((at.0 + 20, at.1 + 10));
                    options.on_mouse_move(at);
                    draw();
                    options.on_release(at);
                    draw();
                }
            }

            options.close();
        };

        // A window belongs to a thread, so each has its own.
        std::thread::scope(|scope| {
            for settings in [Settings::default(), odd()] {
                for pages in PAGES.chunks(5) {
                    let settings = settings.clone();
                    scope.spawn(move || {
                        for (page, ..) in pages {
                            click_all(settings.clone(), *page);
                        }
                    });
                }
            }
        });
    }

    /// The middle of the button that says this.
    pub(super) fn button(options: &Options, name: &str) -> (i32, i32) {
        let controls = options.controls();
        let is_it = |control: &&Control| matches!(control.kind, Kind::Button { text, .. } if text == name);
        let area = controls.iter().find(is_it).unwrap_or_else(|| panic!("no button {name}")).area;
        ((area.left + area.right) / 2, (area.top + area.bottom) / 2)
    }

    #[test]
    fn a_press_counts_only_where_it_began() {
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::FileSearch);
        let count = || options.draft.borrow().settings.search_filters.len();
        let (add, remove, before) = (button(&options, "Add"), button(&options, "Remove"), count());

        options.on_press(add);
        options.on_mouse_move(remove);
        draw(&options);
        options.on_release(remove);
        assert_eq!(count(), before);

        options.on_press(add);
        options.on_mouse_move(remove);
        options.on_mouse_move(add);
        options.on_release(add);
        assert_eq!(count(), before + 1);

        // The button went down somewhere else.
        options.on_release(add);
        assert_eq!(count(), before + 1);
        options.close();
    }

    fn click(options: &Options, name: &str) {
        let at = button(options, name);
        options.on_press(at);
        options.on_release(at);
        draw(options);
    }

    /// The list on the page: its number among the controls, and where it is.
    pub(super) fn table(options: &Options) -> (usize, Rect) {
        let controls = options.controls();
        let number = controls.iter().position(|control| matches!(control.kind, Kind::Table(_))).unwrap();
        (number, controls[number].area)
    }

    #[test]
    fn the_wheel_reaches_every_row() {
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::FileSearch);
        let (number, area) = table(&options);
        let first = || options.draft.borrow().filter.first;
        let first_row = (area.left + 40, area.top + 35);
        let last_row = (area.left + 40, area.bottom - 15);
        let turn = |delta, at| {
            options.on_wheel(delta, at);
            draw(&options);
            first()
        };

        // A notch is three rows, and nine filters have four in view.
        assert_eq!(options.target(last_row), Some(Target::Part(number, 3)));
        assert_eq!(turn(-120, first_row), 3);
        assert_eq!(turn(-120, last_row), 5);
        assert_eq!(turn(-120, last_row), 5);
        assert_eq!(options.target(last_row), Some(Target::Part(number, 8)));
        assert_eq!(options.hover.get(), Some(Target::Part(number, 8)));

        // The parts of a notch that touchpads send add up.
        assert_eq!(turn(20, first_row), 5);
        assert_eq!(turn(20, first_row), 4);
        assert_eq!(turn(40, first_row), 3);

        // Beside the list there is nothing to move.
        assert_eq!(turn(120, (area.left, area.bottom + 10)), 3);
        assert_eq!(turn(120, (-50, -50)), 3);
        assert_eq!(options.draft.borrow().filter.chosen, 0);
        options.close();
    }

    #[test]
    fn the_chosen_row_comes_into_view() {
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::FileSearch);
        let place = || {
            let Place { chosen, first } = options.draft.borrow().filter;
            (chosen, first)
        };

        click(&options, "Add");
        assert_eq!(place(), (9, 6));

        for expected in [(8, 6), (7, 6), (6, 6), (5, 5)] {
            click(&options, "Move up");
            assert_eq!(place(), expected);
        }

        options.scroll_list(table(&options).0, -5);
        assert_eq!(place(), (5, 0));
        click(&options, "Move down");
        assert_eq!(place(), (6, 3));

        // A shorter list has no empty rows at its end.
        options.scroll_list(table(&options).0, 5);
        assert_eq!(place(), (6, 6));
        click(&options, "Remove");
        assert_eq!(place(), (6, 5));
        options.close();
    }

    #[test]
    fn a_list_that_fits_stays_where_it_is() {
        for count in [0, 1, 5] {
            let custom_commands = vec![CustomCommand::default(); count];
            let options = open(Settings { custom_commands, ..Settings::default() }, 96);
            draw_page(&options, Page::Commands);
            let (_, area) = table(&options);

            for delta in [-120, 120, -1200, -40, 1] {
                options.on_wheel(delta, (area.left + 40, area.top + 40));
                draw(&options);
            }

            assert_eq!(options.draft.borrow().command, Place::default(), "{count}");
            options.close();
        }
    }

    #[test]
    fn typing_reaches_the_settings() {
        let options = open(Settings::default(), 96);
        let typed = |page, number: usize, text: &str| {
            draw_page(&options, page);
            let (text_box, _) = options.boxes.borrow()[number];
            let text = HSTRING::from(text);
            // SAFETY: the text outlives the call.
            unsafe {
                SendMessageW(text_box, EM_REPLACESEL, None, Some(LPARAM(text.as_ptr() as isize)));
            }
        };

        typed(Page::General, 0, "app.exe ");
        typed(Page::Priorities, 0, "C:\\First\r\n\r\n  D:\\Second \r\n");
        typed(Page::FileSearch, 0, " new: ");
        typed(Page::FileSearch, 2, ".ABC; x,");
        typed(Page::WebSearch, 2, " https:");

        let draft = options.draft.borrow();
        let settings = &draft.settings;
        let defaults = Settings::default();
        assert_eq!(settings.open_folder_with.path, "app.exe ");
        assert_eq!(settings.file_search.high_priority_paths[..2], ["C:\\First", "D:\\Second"]);
        assert!(settings.search_filters[0].keyword.starts_with("new: "));
        assert_eq!(settings.search_filters[0].extensions[..2], ["abc", "x"]);
        assert!(settings.web_searches[0].url.starts_with("https:http"));
        assert_eq!(settings.web_searches[1..], defaults.web_searches[1..]);
        drop(draft);
        options.close();
        assert!(OPTIONS.with_borrow(Option::is_none));
    }
}
