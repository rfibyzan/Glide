//! The keyboard in the Options window. Windows knows only of the text boxes, so
//! what has the keyboard is kept here.

use std::iter::once;
use std::ops::Range;

use glide_core::placement::Rect;
use glide_core::{accent, list};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{EM_GETSEL, EM_SCROLLCARET, EM_SETSEL};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_MENU,
    VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{IsChild, MSG, SendMessageW, WM_KEYDOWN};

use super::controls::{Control, Kind, TABS};
use super::pages::{PAGES, Slot};
use super::{FOOTER_BUTTONS, OPTIONS, Options};
use crate::input::is_held;

/// What has the keyboard, in the order of the Tab key.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(super) enum Focus {
    /// The pages on the left.
    Pages,
    Control(usize),
    /// OK, Cancel or Apply, which are the same on every page.
    Footer(usize),
}

/// The keys that are down with another one.
#[derive(Clone, Copy)]
pub(super) struct Held {
    control: bool,
    shift: bool,
    alt: bool,
}

/// Whether a message was a key that the Options window has a use for. It would
/// go to a text box otherwise, which knows nothing of what is around it.
pub(crate) fn takes(message: &MSG) -> bool {
    if message.message != WM_KEYDOWN {
        return false;
    }

    let Some(options) = OPTIONS.with_borrow(Clone::clone) else {
        return false;
    };

    let held = Held { control: is_held(VK_CONTROL), shift: is_held(VK_SHIFT), alt: is_held(VK_MENU) };
    let is_ours = message.hwnd == options.window || options.is_inside(message.hwnd);
    let is_taken = is_ours
        && options.recording.get().is_none()
        && options.on_key(VIRTUAL_KEY(message.wParam.0 as u16), held, is_repeat(message.lParam));

    if is_taken {
        // The window itself does not get to see this message.
        options.access.look_again(message.message);
    }

    is_taken
}

/// Whether a key was down already.
pub(super) fn is_repeat(lparam: LPARAM) -> bool {
    lparam.0 & 1 << 30 != 0
}

fn chosen_in(text_box: HWND) -> (u32, u32) {
    let (mut start, mut end) = (0, 0);
    let places = (WPARAM(&raw mut start as usize), LPARAM(&raw mut end as isize));
    // SAFETY: the box belongs to this thread, and both numbers have a place.
    unsafe { SendMessageW(text_box, EM_GETSEL, Some(places.0), Some(places.1)) };
    (start, end)
}

/// Where a key leads among `count` things of a kind, from the one at `at`.
/// `page` is how far Page Up and Page Down go.
fn led(key: VIRTUAL_KEY, at: usize, count: usize, page: usize) -> Option<usize> {
    let to = match key {
        VK_UP | VK_LEFT => at.saturating_sub(1),
        VK_DOWN | VK_RIGHT => at + 1,
        VK_PRIOR => at.saturating_sub(page),
        VK_NEXT => at + page,
        VK_HOME => 0,
        VK_END => count,
        _ => return None,
    };
    Some(to.min(count.saturating_sub(1)))
}

/// The controls that share a stop with this one: the themes, or the align
/// buttons.
pub(super) fn group(controls: &[Control], number: usize) -> Range<usize> {
    let is_in = |control: &Control| match controls[number].kind {
        Kind::Theme(..) => matches!(control.kind, Kind::Theme(..)),
        Kind::Align(..) => matches!(control.kind, Kind::Align(..)),
        _ => false,
    };
    let before = controls[..number].iter().rev().take_while(|control| is_in(control)).count();
    let after = controls[number + 1..].iter().take_while(|control| is_in(control)).count();
    number - before..number + 1 + after
}

impl Options {
    pub(super) fn is_inside(&self, window: HWND) -> bool {
        // SAFETY: it only compares windows.
        unsafe { IsChild(self.window, window) }.as_bool()
    }

    /// The control with the keyboard, unless that is the list of pages.
    pub(super) fn focused(&self) -> Option<usize> {
        let count = self.controls.borrow().len();

        match self.focus.get() {
            Focus::Pages => None,
            Focus::Control(number) => Some(number),
            Focus::Footer(number) => (count + number).checked_sub(FOOTER_BUTTONS),
        }
        .filter(|&number| number < count)
    }

    fn focus_of(&self, number: usize) -> Focus {
        let on_page = self.controls.borrow().len() - FOOTER_BUTTONS;
        if number < on_page { Focus::Control(number) } else { Focus::Footer(number - on_page) }
    }

    /// The text box with the keyboard, and what it edits.
    fn typing(&self) -> Option<(HWND, Slot)> {
        let focused = self.focused_box.get();
        self.boxes.borrow().iter().find(|(window, _)| *window == focused).copied()
    }

    /// Makes the controls of the page anew. What is chosen in the text boxes,
    /// or where their caret is, stays the same.
    pub(super) fn build_again(&self) {
        let chosen: Vec<_> = self.boxes.borrow().iter().map(|&(text_box, _)| chosen_in(text_box)).collect();
        self.build();

        for (&(text_box, _), (start, end)) in self.boxes.borrow().iter().zip(chosen) {
            // SAFETY: the box belongs to this thread.
            unsafe {
                SendMessageW(text_box, EM_SETSEL, Some(WPARAM(start as usize)), Some(LPARAM(end as isize)));
                SendMessageW(text_box, EM_SCROLLCARET, None, None);
            }
        }
    }

    /// The keyboard goes to what was clicked. Its line is for those who use the
    /// keys.
    pub(super) fn focus_clicked(&self, control: Option<usize>) {
        self.focus.set(control.map_or(Focus::Pages, |number| self.focus_of(number)));
    }

    /// Has the text box with the keyboard get it from Windows too. Everything
    /// else leaves it with the window.
    pub(super) fn pass_focus(&self) {
        let controls = self.controls.borrow().clone();
        let window = match self.focused().map(|number| &controls[number].kind) {
            Some(Kind::TextBox { window, .. }) => *window,
            _ => self.window,
        };
        // SAFETY: both belong to this thread.
        let _ = unsafe { SetFocus(Some(window)) };
    }

    /// After the controls were made anew, the keyboard is where it was. If
    /// there is nothing any more, it goes to the stop before.
    pub(super) fn keep_focus(&self) {
        let controls = self.controls();
        let here = self.focus.get();

        if let Focus::Control(number) = here {
            let on_page = &controls[..controls.len() - FOOTER_BUTTONS];
            // A button may be gray now, and still be the one that was pressed.
            let is_there =
                |control: &Control| control.is_stop() || matches!(control.kind, Kind::Button { .. });

            if !on_page.get(number).is_some_and(is_there) {
                let before = self.stops(&controls).into_iter().rfind(|&stop| stop < here);
                self.focus.set(before.unwrap_or(Focus::Pages));
            }
        }

        // Not while another window has it.
        // SAFETY: it only reads.
        let now = unsafe { GetFocus() };

        if now == self.window || self.is_inside(now) {
            self.pass_focus();
        }
    }

    /// The control that stands for its group: the theme that is chosen, or the
    /// first of the align buttons.
    fn stop_of(&self, controls: &[Control], number: usize) -> usize {
        let theme = self.draft.borrow().settings.theme;
        let mut group = group(controls, number);
        let first = group.start;
        group
            .find(|&number| matches!(controls[number].kind, Kind::Theme(_, it) if it == theme))
            .unwrap_or(first)
    }

    /// Where the Tab key stops.
    fn stops(&self, controls: &[Control]) -> Vec<Focus> {
        let is_stop =
            |&number: &usize| controls[number].is_stop() && self.stop_of(controls, number) == number;
        let on_page = (0..controls.len()).filter(is_stop).map(|number| self.focus_of(number));
        once(Focus::Pages).chain(on_page).collect()
    }

    /// Goes to the next stop, or back to the one before, and around.
    fn step(&self, is_back: bool) {
        let controls = self.controls();
        let stops = self.stops(&controls);
        let here = match self.focus.get() {
            Focus::Control(number) => Focus::Control(self.stop_of(&controls, number)),
            here => here,
        };
        let next = if is_back {
            stops.iter().rfind(|&&stop| stop < here).or(stops.last())
        } else {
            stops.iter().find(|&&stop| stop > here)
        };
        self.focus.set(next.copied().unwrap_or(Focus::Pages));
        self.pass_focus();

        // As everywhere in Windows, typing then takes the place of the text.
        if let Some((text_box, _)) = self.typing().filter(|(_, slot)| !slot.has_lines()) {
            // SAFETY: the box belongs to this thread.
            unsafe { SendMessageW(text_box, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
        }
    }

    /// Opens a page. On the page before, the keyboard goes to the first thing
    /// on this one.
    pub(super) fn go_to(&self, page: usize) {
        let (before, marker) = (self.page_number(), self.page_marker());
        let was_on_page = matches!(self.focus.get(), Focus::Control(_));

        if was_on_page {
            self.focus.set(Focus::Pages);
        }

        self.page.set(PAGES[page].0);
        self.status.take();
        self.build();

        if was_on_page {
            self.step(false);
        }

        if page != before {
            self.slide_page(marker);
        }
    }

    pub(super) fn page_number(&self) -> usize {
        PAGES.iter().position(|(page, ..)| *page == self.page.get()).unwrap_or_default()
    }

    /// Whether a key that came to the window or to one of its text boxes meant
    /// something here, and nothing more is to be done about it.
    pub(super) fn on_key(&self, key: VIRTUAL_KEY, held: Held, is_repeat: bool) -> bool {
        if !is_repeat {
            self.forget_refusal();
        }

        if held.alt || held.control && key != VK_TAB {
            return false;
        }

        match (key, self.typing()) {
            (VK_TAB, _) if held.control => {
                let by = if held.shift { PAGES.len() - 1 } else { 1 };
                self.go_to((self.page_number() + by) % PAGES.len());
            }
            (VK_TAB, _) => self.step(held.shift),
            (VK_RETURN, Some((_, slot))) if slot.has_lines() => return false,
            // One that is held down has done its work, here or elsewhere.
            (VK_ESCAPE | VK_RETURN, _) | (VK_SPACE, None) if is_repeat => {}
            (VK_ESCAPE, _) => self.close(),
            (VK_RETURN, _) => self.press(true),
            (VK_SPACE, None) => self.press(false),
            (_, None) if self.lead(key, held.shift) => {}
            _ => return false,
        }

        self.shows_focus.set(true);
        self.redraw();
        true
    }

    /// Space presses what has the keyboard. Enter does the same to a button and
    /// means OK elsewhere.
    fn press(&self, is_enter: bool) {
        let controls = self.controls();
        let Some(number) = self.focused() else {
            return self.step(false);
        };

        match controls[number].kind {
            Kind::Button { is_enabled: false, .. } => {}
            Kind::Button { .. }
            | Kind::Choice { .. }
            | Kind::Shortcut { .. }
            | Kind::Align(..)
            | Kind::UnderDialog => self.click(number, &controls[number], None),
            _ if is_enter => self.accept(),
            Kind::Check(..) => self.click(number, &controls[number], None),
            _ => {}
        }
    }

    /// Follows an arrow, Home, End, Page Up or Page Down. False when it means
    /// nothing where the keyboard is.
    fn lead(&self, key: VIRTUAL_KEY, is_shifted: bool) -> bool {
        let controls = self.controls();
        let is_sideways = matches!(key, VK_LEFT | VK_RIGHT);

        let Some(number) = self.focused() else {
            let here = self.page_number();

            match led(key, here, PAGES.len(), 0) {
                Some(_) if key == VK_RIGHT => self.step(false),
                Some(page) if !is_sideways && page != here => self.go_to(page),
                None => return false,
                Some(_) => {}
            }

            return true;
        };
        let control = &controls[number];

        match &control.kind {
            Kind::Theme(..) | Kind::Align(..) => {
                let group = group(&controls, number);
                let Some(to) = led(key, number - group.start, group.len(), 0) else {
                    return false;
                };
                let to = group.start + to;
                self.focus.set(self.focus_of(to));

                if let Kind::Theme(..) = controls[to].kind {
                    self.click(to, &controls[to], None);
                }
            }
            Kind::Accents => {
                let chosen = accent::find(&self.draft.borrow().settings.accent);
                let here = accent::ALL.iter().position(|accent| accent == chosen).unwrap_or_default();
                let Some(to) = led(key, here, accent::ALL.len(), 0) else {
                    return false;
                };
                self.click(number, control, Some(to));
            }
            Kind::Tabs => {
                let tab = self.draft.borrow().tab;
                let here = TABS.iter().position(|(_, mode)| *mode == tab).unwrap_or_default();
                let Some(to) = led(key, here, TABS.len(), 0) else {
                    return false;
                };
                self.click(number, control, Some(to));
            }
            Kind::Choice { choices, chosen, choose, .. } => {
                let here = chosen(&mut self.draft.borrow_mut());
                let Some(to) = led(key, here, choices.len(), 0) else {
                    return false;
                };

                if to != here {
                    choose(&mut self.draft.borrow_mut(), to);
                    self.build();
                }
            }
            Kind::Table(table) if !is_sideways => {
                let mut draft = self.draft.borrow_mut();
                let count = (table.cells)(&mut draft).len();
                let place = (table.place)(&mut draft);
                let Some(row) = led(key, place.chosen, count, table.rows) else {
                    return false;
                };
                place.first = list::reveal(place.first, row, table.rows);
                drop(draft);
                self.click(number, control, Some(row).filter(|&row| row < count));
            }
            Kind::Preview(preview) => {
                const STEP: i32 = 10;

                let (x, y) = match key {
                    VK_LEFT => (-1, 0),
                    VK_RIGHT => (1, 0),
                    VK_UP => (0, -1),
                    VK_DOWN => (0, 1),
                    _ => return false,
                };
                let settings = &mut self.draft.borrow_mut().settings;

                match (is_shifted, y) {
                    (false, _) => preview.nudge(settings, x * STEP, y * STEP),
                    (true, 0) => preview.widen_by(settings, x),
                    (true, _) => preview.add_rows(settings, y),
                }
            }
            _ => return false,
        }

        true
    }

    /// The line around what has the keyboard, and how round its corners are.
    /// The text boxes have one of their own.
    pub(super) fn focus_line(&self) -> Option<(Rect, i32)> {
        let controls = self.controls();
        let scale = |pixels| self.scale(pixels);
        let Some(number) = self.focused() else {
            return Some((self.page_marker(), scale(6)));
        };
        let control = &controls[number];
        let Control { area, kind } = control;

        Some(match kind {
            Kind::TextBox { .. } => return None,
            Kind::Check(..) | Kind::Theme(..) => {
                let (out, in_) = (scale(8), scale(3));
                let area = Rect {
                    left: area.left - out,
                    top: area.top + in_,
                    right: area.right + out,
                    bottom: area.bottom - in_,
                };
                (area, scale(6))
            }
            Kind::Accents => self.accents_line(*area),
            Kind::Choice { .. } | Kind::Shortcut { .. } => (self.field_area(number, control), scale(5)),
            Kind::Table(_) => (*area, scale(6)),
            Kind::Tabs | Kind::Preview(_) => (*area, scale(8)),
            // There is no room between these.
            Kind::Align(..) => (*area, scale(5)),
            // With a gap, because it would not show on a button of its color.
            _ => (area.inset(-scale(4)), scale(9)),
        })
    }
}

#[cfg(test)]
pub(super) mod tests {
    use glide_core::accent;
    use glide_core::placement::Rect;
    use glide_core::settings::{Settings, Theme};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::Accessibility::UiaRootObjectId;
    use windows::Win32::UI::Controls::EM_GETSEL;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetFocus, SetFocus, VIRTUAL_KEY, VK_A, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F2, VK_HOME,
        VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        MSG, PM_REMOVE, PeekMessageW, SendMessageW, WM_CHAR, WM_GETOBJECT, WM_KEYDOWN, WM_SETFOCUS,
    };

    use super::super::controls::{Kind, Style};
    use super::super::pages::{PAGES, Page, Place};
    use super::super::tests::{SCALINGS, button, draw, draw_page, larger, odd, open, rescale, table};
    use super::super::{FOOTER, OPTIONS, Options, SIDEBAR, TITLE};
    use super::{Focus, Held, takes};
    use crate::access::WM_TELL;
    use crate::layout::Mode;

    pub(in crate::options) const PLAIN: Held = Held { control: false, shift: false, alt: false };
    pub(in crate::options) const SHIFT: Held = Held { shift: true, ..PLAIN };
    const CONTROL: Held = Held { control: true, ..PLAIN };
    const BOTH: Held = Held { control: true, ..SHIFT };

    pub(in crate::options) fn press(options: &Options, key: VIRTUAL_KEY, held: Held) -> bool {
        let is_taken = options.on_key(key, held, false);
        draw(options);
        is_taken
    }

    fn is_open() -> bool {
        OPTIONS.with_borrow(Option::is_some)
    }

    /// What has the keyboard, in words.
    fn name(options: &Options) -> String {
        let controls = options.controls();
        let Some(number) = options.focused() else {
            return "pages".to_owned();
        };

        match &controls[number].kind {
            Kind::Check(text, _) | Kind::Theme(text, _) | Kind::Button { text, .. } => (*text).to_owned(),
            Kind::Choice { label, .. } | Kind::Shortcut { label, .. } | Kind::TextBox { label, .. } => {
                (*label).to_owned()
            }
            Kind::Align(side, _) => format!("{side:?}"),
            Kind::Accents => "accents".to_owned(),
            Kind::Table(_) => "list".to_owned(),
            Kind::Tabs => "tabs".to_owned(),
            Kind::Preview(_) => "picture".to_owned(),
            Kind::UnderDialog => "Under the dialog".to_owned(),
            Kind::Label(..) | Kind::Panel(_) | Kind::Size => panic!("this takes no keys"),
        }
    }

    /// Opens a page and goes to a stop on it with the Tab key.
    pub(in crate::options) fn go(options: &Options, page: Page, stop: &str) {
        options.focus.set(Focus::Pages);
        draw_page(options, page);

        for _ in 0..30 {
            if name(options) == stop {
                return;
            }

            press(options, VK_TAB, PLAIN);
        }

        panic!("{page:?} has no stop {stop}");
    }

    #[test]
    fn tab_stops_at_everything_once_and_comes_around() {
        let pages: [(Page, &[&str]); 10] = [
            (
                Page::General,
                &[
                    "Start Glide when Windows starts",
                    "Show Glide in the notification area",
                    "Hide the search window when it loses focus",
                    "Program",
                    "Arguments",
                ],
            ),
            (Page::Appearance, &["Use the Windows setting", "accents"]),
            (Page::Window, &["tabs", "picture", "Left", "Reset"]),
            (
                Page::Hotkey,
                &[
                    "Show Glide",
                    "Reset to default",
                    "Pressing it while Glide is open",
                    "Ignore the hotkey while a full-screen app is in front",
                    "Jump a dialog to the Explorer folder",
                ],
            ),
            (
                Page::FileSearch,
                &[
                    "list",
                    "Add",
                    "Remove",
                    "Move down",
                    "Keyword",
                    "Name",
                    "Extensions",
                    "Finds",
                    "Hide system and hidden files when browsing a folder",
                ],
            ),
            (Page::Priorities, &["High priority: listed first", "Low priority: listed last", "Never shown"]),
            (Page::WebSearch, &["list", "Add", "Remove", "Move down", "Keyword", "Name", "URL"]),
            (Page::Commands, &["list", "Add"]),
            (
                Page::Integration,
                &[
                    "Type in a folder to search",
                    "Keep a search bar under the dialog while it is open",
                    "Type in the file list to search",
                    "Send the chosen file or folder to the dialog",
                    "Quick Switch to the folder open in Explorer (shortcut on the Hotkey page)",
                ],
            ),
            (Page::About, &["Open settings folder", "Open index folder"]),
        ];
        let options = open(Settings::default(), 96);

        for (page, stops) in pages {
            draw_page(&options, page);
            let stops = stops.iter().copied().chain(["OK", "Cancel", "Apply"]);

            for stop in stops.clone().chain(["pages"]) {
                assert!(press(&options, VK_TAB, PLAIN));
                assert_eq!(name(&options), stop, "{page:?}");
            }

            for stop in stops.rev().chain(["pages"]) {
                assert!(press(&options, VK_TAB, SHIFT));
                assert_eq!(name(&options), stop, "{page:?}, back");
            }
        }

        options.close();
    }

    /// The line must not be cut off, nor run over something else.
    fn check_line(options: &Options) {
        let (width, height) = options.size();
        let (side, footer) = (options.scale(SIDEBAR), height - options.scale(FOOTER));
        let controls = options.controls();
        let focus = options.focused();
        let is_text = focus.is_some_and(|number| matches!(controls[number].kind, Kind::TextBox { .. }));
        let line = options.focus_line().map(|(area, _)| area);
        assert_eq!(line.is_none(), is_text, "{}", name(options));

        let Some(line) = line else {
            return;
        };

        let (left, right) = if focus.is_none() { (0, side) } else { (side, width) };
        let is_footer = matches!(options.focus.get(), Focus::Footer(_));
        let (top, bottom) = if is_footer { (footer, height) } else { (options.scale(TITLE), footer) };
        let is_inside = left < line.left && line.right <= right && top < line.top && line.bottom <= bottom;
        assert!(is_inside, "{} at {}: {line:?}", name(options), options.dpi.get());

        for (number, control) in controls.iter().enumerate() {
            let Rect { left, top, right, bottom } = control.area;
            let is_over = left < line.right && line.left < right && top < line.bottom && line.top < bottom;
            let is_other = control.is_stop() && Some(number) != focus;
            assert!(!(is_other && is_over), "{} at {}: {:?}", name(options), options.dpi.get(), control.area);
        }
    }

    #[test]
    fn the_line_around_a_stop_is_in_sight() {
        for (settings, tab) in [(Settings::default(), Mode::Launcher), (odd(), Mode::Dialog)] {
            for dpi in SCALINGS {
                let options = open(settings.clone(), dpi);
                options.draft.borrow_mut().tab = tab;

                for (page, ..) in PAGES {
                    draw_page(&options, page);
                    check_line(&options);
                    options.on_key(VK_TAB, PLAIN, false);

                    while options.focused().is_some() {
                        check_line(&options);

                        if name(&options) == "Left" {
                            for side in ["Center", "Right", "Top", "Middle", "Bottom"] {
                                options.on_key(VK_RIGHT, PLAIN, false);
                                assert_eq!(name(&options), side);
                                check_line(&options);
                            }
                        }

                        options.on_key(VK_TAB, PLAIN, false);
                    }
                }

                options.close();
            }
        }
    }

    #[test]
    fn space_and_enter_press_what_has_the_keyboard() {
        let options = open(Settings::default(), 96);
        let is_on = || options.draft.borrow().settings.show_tray_icon;
        go(&options, Page::General, "Show Glide in the notification area");
        assert!(press(&options, VK_SPACE, PLAIN) && !is_on());
        assert!(press(&options, VK_SPACE, PLAIN) && is_on());

        let count = || options.draft.borrow().settings.search_filters.len();
        let before = count();
        go(&options, Page::FileSearch, "Add");
        assert!(press(&options, VK_SPACE, PLAIN) && press(&options, VK_RETURN, PLAIN));
        assert_eq!((count(), name(&options).as_str()), (before + 2, "Add"));

        // A menu that a test opens picks what comes next.
        let hides = || options.draft.borrow().settings.hotkey.press_again_hides;
        go(&options, Page::Hotkey, "Pressing it while Glide is open");
        assert!(press(&options, VK_SPACE, PLAIN) && !hides());
        assert!(press(&options, VK_RETURN, PLAIN) && hides());

        for key in [VK_SPACE, VK_RETURN] {
            go(&options, Page::Hotkey, "Show Glide");
            press(&options, key, PLAIN);
            assert!(options.recording.get().is_some());
            assert_eq!(options.recording.take(), options.focused());
        }

        let place = || options.draft.borrow().settings.layout.launcher.clone();
        go(&options, Page::Window, "Left");
        press(&options, VK_SPACE, PLAIN);
        assert_eq!((place().custom, place().x), (true, 0.0));
        press(&options, VK_RIGHT, PLAIN);
        press(&options, VK_RIGHT, PLAIN);
        assert_eq!(place().x, 0.0);
        press(&options, VK_RETURN, PLAIN);
        assert_eq!((place().x, name(&options).as_str()), (1.0, "Right"));

        // From the pages they go into the one that is open.
        for key in [VK_SPACE, VK_RETURN, VK_RIGHT] {
            options.focus.set(Focus::Pages);
            press(&options, key, PLAIN);
            assert_eq!(name(&options), "tabs");
        }

        options.close();
    }

    #[test]
    fn enter_is_ok_and_escape_is_cancel() {
        let stops = [
            (Page::General, "Show Glide in the notification area"),
            (Page::General, "Program"),
            (Page::Appearance, "Use the Windows setting"),
            (Page::Appearance, "accents"),
            (Page::Window, "tabs"),
            (Page::Window, "picture"),
            (Page::FileSearch, "list"),
            (Page::FileSearch, "Name"),
            (Page::About, "OK"),
        ];

        // OK leaves a word about the settings; Cancel does not.
        for (key, is_ok) in [(VK_RETURN, true), (VK_ESCAPE, false)] {
            for (page, stop) in stops {
                let options = open(Settings::default(), 96);
                go(&options, page, stop);
                assert!(options.on_key(key, PLAIN, false));
                assert!(!is_open(), "{stop}");
                assert_eq!(options.status.borrow().is_some(), is_ok, "{stop}");
            }
        }

        // In a box of several lines it is a new line.
        let options = open(Settings::default(), 96);
        go(&options, Page::Priorities, "Never shown");
        assert!(!press(&options, VK_RETURN, PLAIN) && is_open());
        go(&options, Page::Priorities, "Cancel");
        assert!(options.on_key(VK_RETURN, PLAIN, false));
        assert!(!is_open() && options.status.borrow().is_none());
    }

    #[test]
    fn arrows_choose_among_things_of_one_kind() {
        let options = open(Settings { theme: Theme::System, ..Settings::default() }, 96);
        let theme = || options.draft.borrow().settings.theme;
        go(&options, Page::Appearance, "Use the Windows setting");

        for (key, expected, label) in [
            (VK_UP, Theme::System, "Use the Windows setting"),
            (VK_DOWN, Theme::Light, "Light"),
            (VK_RIGHT, Theme::Dark, "Dark"),
            (VK_DOWN, Theme::Dark, "Dark"),
            (VK_LEFT, Theme::Light, "Light"),
            (VK_END, Theme::Dark, "Dark"),
            (VK_HOME, Theme::System, "Use the Windows setting"),
            (VK_DOWN, Theme::Light, "Light"),
        ] {
            assert!(press(&options, key, PLAIN));
            assert_eq!((theme(), name(&options).as_str()), (expected, label));
        }

        // The group is one stop, wherever it was left.
        press(&options, VK_TAB, PLAIN);
        assert_eq!(name(&options), "accents");
        press(&options, VK_TAB, SHIFT);
        assert_eq!(name(&options), "Light");
        press(&options, VK_TAB, PLAIN);

        let accent = || accent::find(&options.draft.borrow().settings.accent).name;
        let first = accent::ALL[0].name;
        press(&options, VK_HOME, PLAIN);
        assert_eq!(accent(), first);
        press(&options, VK_LEFT, PLAIN);
        assert_eq!(accent(), first);
        press(&options, VK_RIGHT, PLAIN);
        assert_eq!((accent(), name(&options).as_str()), (accent::ALL[1].name, "accents"));

        go(&options, Page::Window, "tabs");
        for (key, expected) in [
            (VK_RIGHT, Mode::Explorer),
            (VK_RIGHT, Mode::Dialog),
            (VK_RIGHT, Mode::Dialog),
            (VK_HOME, Mode::Launcher),
        ] {
            press(&options, key, PLAIN);
            assert!(options.draft.borrow().tab == expected);
            assert_eq!(name(&options), "tabs");
        }

        let hides = || options.draft.borrow().settings.hotkey.press_again_hides;
        go(&options, Page::Hotkey, "Pressing it while Glide is open");
        assert!(press(&options, VK_UP, PLAIN) && hides());
        assert!(press(&options, VK_DOWN, PLAIN) && !hides());
        assert_eq!(name(&options), "Pressing it while Glide is open");
        options.close();
    }

    #[test]
    fn keys_reach_every_row_of_a_list() {
        let options = open(Settings::default(), 96);
        go(&options, Page::FileSearch, "list");
        let place = || {
            let Place { chosen, first } = options.draft.borrow().filter;
            (chosen, first)
        };

        // Nine filters, four in view.
        for (key, expected) in [
            (VK_UP, (0, 0)),
            (VK_DOWN, (1, 0)),
            (VK_NEXT, (5, 2)),
            (VK_NEXT, (8, 5)),
            (VK_DOWN, (8, 5)),
            (VK_PRIOR, (4, 4)),
            (VK_END, (8, 5)),
            (VK_HOME, (0, 0)),
        ] {
            assert!(press(&options, key, PLAIN));
            assert_eq!((place(), name(&options).as_str()), (expected, "list"));
        }

        assert!(!press(&options, VK_RIGHT, PLAIN) && !press(&options, VK_F2, PLAIN));

        // What the wheel has hidden comes back.
        options.scroll_list(table(&options).0, 5);
        press(&options, VK_UP, PLAIN);
        assert_eq!(place(), (0, 0));

        // The fields under the list are those of the row.
        press(&options, VK_DOWN, PLAIN);
        go(&options, Page::FileSearch, "Keyword");
        assert_eq!(options.draft.borrow().filter.chosen, 1);

        go(&options, Page::Commands, "list");
        for key in [VK_UP, VK_DOWN, VK_PRIOR, VK_NEXT, VK_HOME, VK_END] {
            press(&options, key, PLAIN);
            assert_eq!(options.draft.borrow().command, Place::default());
        }

        options.close();
    }

    #[test]
    fn pages_change_from_anywhere() {
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::General);
        let last = PAGES.len() - 1;

        for (key, expected) in [
            (VK_UP, 0),
            (VK_DOWN, 1),
            (VK_DOWN, 2),
            (VK_UP, 1),
            (VK_END, last),
            (VK_DOWN, last),
            (VK_HOME, 0),
        ] {
            assert!(press(&options, key, PLAIN));
            assert!(options.page.get() == PAGES[expected].0 && name(&options) == "pages");
        }

        // On a page the keyboard goes to the first thing on the other one.
        go(&options, Page::Hotkey, "Reset to default");
        press(&options, VK_TAB, CONTROL);
        assert!(options.page.get() == Page::FileSearch && name(&options) == "list");
        press(&options, VK_TAB, CONTROL);
        assert!(options.page.get() == Page::Priorities && name(&options) == "High priority: listed first");
        press(&options, VK_TAB, BOTH);
        assert!(options.page.get() == Page::FileSearch && name(&options) == "list");

        // The buttons at the bottom are the same on all of them.
        go(&options, Page::General, "Cancel");
        press(&options, VK_TAB, BOTH);
        assert!(options.page.get() == Page::About && name(&options) == "Cancel");
        press(&options, VK_TAB, CONTROL);
        assert!(options.page.get() == Page::General && name(&options) == "Cancel");
        options.close();
    }

    #[test]
    fn a_key_that_is_held_down_presses_once() {
        let options = open(Settings::default(), 96);
        let count = || options.draft.borrow().settings.search_filters.len();
        let before = count();
        go(&options, Page::FileSearch, "Add");
        press(&options, VK_SPACE, PLAIN);

        for key in [VK_SPACE, VK_RETURN, VK_ESCAPE] {
            assert!(options.on_key(key, PLAIN, true));
            assert!(is_open() && count() == before + 1);
        }

        // It may have been held down since another window was in front.
        go(&options, Page::FileSearch, "list");
        assert!(options.on_key(VK_RETURN, PLAIN, true) && is_open());

        // Moving goes on.
        for _ in 0..3 {
            options.on_key(VK_UP, PLAIN, true);
        }

        assert_eq!(options.draft.borrow().filter.chosen, before - 3);

        // The key that asked for a shortcut is not that shortcut.
        const REPEAT: LPARAM = LPARAM(1 << 30);
        go(&options, Page::Hotkey, "Show Glide");
        press(&options, VK_SPACE, PLAIN);
        options.handle(WM_KEYDOWN, WPARAM(VK_SPACE.0.into()), REPEAT);
        assert!(options.recording.get().is_some() && options.status.borrow().is_none());
        options.handle(WM_KEYDOWN, WPARAM(VK_ESCAPE.0.into()), LPARAM(0));
        assert!(options.recording.get().is_none() && is_open());
        options.close();
    }

    #[test]
    fn a_button_that_turns_gray_keeps_the_keyboard() {
        let options = open(Settings::default(), 96);
        let chosen = || options.draft.borrow().filter.chosen;
        go(&options, Page::FileSearch, "list");
        press(&options, VK_DOWN, PLAIN);
        press(&options, VK_TAB, PLAIN);
        press(&options, VK_TAB, PLAIN);
        press(&options, VK_TAB, PLAIN);
        assert_eq!(name(&options), "Move up");

        for key in [VK_SPACE, VK_SPACE, VK_RETURN] {
            assert!(press(&options, key, PLAIN) && is_open());
            assert_eq!((chosen(), name(&options).as_str()), (0, "Move up"));
        }

        press(&options, VK_TAB, SHIFT);
        assert_eq!(name(&options), "Remove");
        press(&options, VK_TAB, PLAIN);
        assert_eq!(name(&options), "Move down");
        press(&options, VK_TAB, SHIFT);

        // The last one is gone, and with it the fields.
        while !options.draft.borrow().settings.search_filters.is_empty() {
            press(&options, VK_SPACE, PLAIN);
            assert_eq!(name(&options), "Remove");
        }

        press(&options, VK_SPACE, PLAIN);
        press(&options, VK_TAB, PLAIN);
        assert_eq!(name(&options), "Hide system and hidden files when browsing a folder");
        options.close();
    }

    #[test]
    fn a_click_moves_the_keyboard_and_hides_its_line() {
        let options = open(Settings::default(), 96);
        go(&options, Page::FileSearch, "Remove");
        assert!(options.shows_focus.get());

        let at = button(&options, "Add");
        options.on_press(at);
        options.on_release(at);
        assert!(!options.shows_focus.get());
        assert_eq!(name(&options), "Add");
        press(&options, VK_TAB, PLAIN);
        assert!(options.shows_focus.get());
        assert_eq!(name(&options), "Remove");

        // Beside everything, it stays where it was.
        options.on_press((options.scale(SIDEBAR) + 5, options.scale(TITLE) + 5));
        assert_eq!(name(&options), "Remove");
        options.on_press((20, options.scale(TITLE) + 30));
        assert_eq!(name(&options), "pages");
        options.close();
    }

    #[test]
    fn a_text_box_has_the_keyboard_itself() {
        // SAFETY: it only reads which window of this thread has the keyboard.
        let focus = || unsafe { GetFocus() };
        let options = open(Settings::default(), 96);
        go(&options, Page::FileSearch, "Name");
        let text_box = focus();
        assert!(options.focused_box.get() == text_box && !text_box.is_invalid());

        // All of its text is chosen, so that typing takes its place.
        // SAFETY: the box belongs to this thread.
        let selection = unsafe { SendMessageW(text_box, EM_GETSEL, None, None) }.0;
        assert_eq!(selection, ("Folders".len() as isize) << 16);

        for key in [VK_SPACE, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_HOME, VK_END, VK_PRIOR, VK_DELETE, VK_A] {
            assert!(!press(&options, key, PLAIN) && !press(&options, key, SHIFT));
            assert!(!press(&options, key, CONTROL));
        }

        // Coming back from another window.
        options.on_press((0, options.scale(TITLE) + 1));
        assert!(focus() == options.window && options.focused_box.get().is_invalid());
        assert_eq!(name(&options), "Name");
        options.handle(WM_SETFOCUS, WPARAM(0), LPARAM(0));
        assert!(focus() == text_box);

        press(&options, VK_TAB, SHIFT);
        assert_eq!(name(&options), "Keyword");
        assert!(focus() != text_box && focus() == options.focused_box.get());
        press(&options, VK_TAB, SHIFT);
        assert!(focus() == options.window);
        options.close();
    }

    /// As when the window is dragged to another screen halfway through a word.
    #[test]
    fn typing_goes_on_after_a_change_of_scaling() {
        let options = open(Settings::default(), 96);
        go(&options, Page::FileSearch, "Name");
        let type_in = |text: &str| {
            for letter in text.encode_utf16() {
                // SAFETY: the box belongs to this thread.
                unsafe { SendMessageW(GetFocus(), WM_CHAR, Some(WPARAM(letter.into())), None) };
            }
        };
        let written = || options.draft.borrow().settings.search_filters[0].name.clone();

        type_in("My fol");
        rescale(&options, 144, None);
        assert_eq!((name(&options).as_str(), options.dpi.get()), ("Name", larger()));
        type_in("ders");
        rescale(&options, 96, None);
        type_in("!");
        assert_eq!(written(), "My folders!");

        // What was chosen in the text still is.
        press(&options, VK_TAB, PLAIN);
        press(&options, VK_TAB, SHIFT);
        rescale(&options, 144, None);
        type_in("New");
        assert_eq!(written(), "New");

        // Another window is in front meanwhile.
        // SAFETY: the box had the keyboard from this thread.
        let _ = unsafe { SetFocus(None) };
        rescale(&options, 96, None);
        options.handle(WM_SETFOCUS, WPARAM(0), LPARAM(0));
        type_in("er");
        assert_eq!(written(), "Newer");
        rescale(&options, 144, None);

        // The row, and what else has the keyboard.
        go(&options, Page::FileSearch, "list");
        press(&options, VK_END, PLAIN);
        rescale(&options, 96, None);
        assert_eq!((name(&options).as_str(), options.draft.borrow().filter.chosen), ("list", 8));
        assert!(options.shows_focus.get());
        options.close();
    }

    #[test]
    fn only_keys_of_this_window_are_taken() {
        let key = |window: HWND, message, key: VIRTUAL_KEY| {
            takes(&MSG { hwnd: window, message, wParam: WPARAM(key.0.into()), ..MSG::default() })
        };
        let options = open(Settings::default(), 96);
        go(&options, Page::General, "Program");
        let text_box = options.focused_box.get();

        assert!(!key(HWND(0x1234 as _), WM_KEYDOWN, VK_TAB));
        assert!(!key(HWND::default(), WM_KEYDOWN, VK_TAB));
        assert!(!key(options.window, WM_CHAR, VK_TAB));
        assert!(!key(text_box, WM_KEYDOWN, VK_A));
        assert_eq!(name(&options), "Program");
        assert!(key(text_box, WM_KEYDOWN, VK_TAB));
        assert_eq!(name(&options), "Arguments");
        assert!(key(options.window, WM_KEYDOWN, VK_TAB));
        assert_eq!(name(&options), "OK");

        // While it waits for a shortcut, every key is one.
        go(&options, Page::Hotkey, "Show Glide");
        assert!(key(options.window, WM_KEYDOWN, VK_SPACE));
        assert!(!key(options.window, WM_KEYDOWN, VK_TAB));
        options.recording.take();

        let alt = Held { alt: true, ..PLAIN };
        assert!(!press(&options, VK_TAB, alt) && !press(&options, VK_SPACE, alt));
        let window = options.window;
        assert!(key(window, WM_KEYDOWN, VK_ESCAPE) && !is_open());
        assert!(!key(window, WM_KEYDOWN, VK_TAB));
    }

    /// These keys never reach the window itself.
    #[test]
    fn a_screen_reader_hears_of_a_key_at_once() {
        let tells = || {
            let mut message = MSG::default();
            // SAFETY: the structure is a message.
            let mut next = || unsafe { PeekMessageW(&mut message, None, WM_TELL, WM_TELL, PM_REMOVE) };
            std::iter::from_fn(|| next().as_bool().then_some(())).count()
        };
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::General);
        let tab = MSG {
            hwnd: options.window,
            message: WM_KEYDOWN,
            wParam: WPARAM(VK_TAB.0.into()),
            ..MSG::default()
        };
        assert!(takes(&tab));
        assert_eq!(tells(), 0, "nobody asked");

        options.access.handle(&*options, WM_GETOBJECT, WPARAM(0), LPARAM(UiaRootObjectId as isize));
        options.access.handle(&*options, WM_TELL, WPARAM(0), LPARAM(0));
        tells();
        assert!(takes(&tab));
        assert_eq!(tells(), 1);
        options.close();
    }

    /// Nobody would find these keys otherwise.
    #[test]
    fn the_note_below_the_picture_names_its_keys() {
        for dpi in SCALINGS {
            let options = open(Settings::default(), dpi);

            for tab in [Mode::Launcher, Mode::Explorer, Mode::Dialog] {
                options.draft.borrow_mut().tab = tab;
                draw_page(&options, Page::Window);

                let controls = options.controls();
                let note = controls.iter().find_map(|control| match &control.kind {
                    Kind::Label(Style::Note, text) => Some((text, control.area.width())),
                    _ => None,
                });
                let (text, width) = note.unwrap();
                let line = options.note_height("Drag", width);
                assert!(text.contains("arrow keys") && text.contains("Shift"), "{text}");
                assert!(options.note_height(text, width) <= 2 * line, "{tab:?} at {dpi}: {text}");
            }

            options.close();
        }
    }

    /// Whatever is pressed, there is something with the keyboard afterwards.
    #[test]
    fn every_key_works_everywhere() {
        const KEYS: [VIRTUAL_KEY; 10] =
            [VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_PRIOR, VK_NEXT, VK_END, VK_HOME, VK_DELETE, VK_SPACE];
        const THREADS: usize = 4;

        let press_all = |settings: &Settings, dpi: i32, (page, tab): (Page, Mode)| {
            let show = || {
                let options = open(settings.clone(), dpi);
                options.draft.borrow_mut().tab = tab;
                draw_page(&options, page);
                options
            };
            let mut options = show();
            let mut stops = options.stops(&options.controls());

            // The buttons at the bottom are the same on every page.
            if page != Page::General {
                stops.retain(|stop| !matches!(stop, Focus::Footer(_)));
            }

            let moving = [PLAIN, SHIFT, CONTROL].into_iter().flat_map(|held| KEYS.map(|key| (key, held)));
            let closing = [(VK_RETURN, PLAIN), (VK_ESCAPE, SHIFT)];
            let presses: Vec<_> = moving.chain(closing).collect();

            for (round, (stop, (key, held))) in
                stops.iter().flat_map(|stop| presses.iter().map(move |press| (*stop, *press))).enumerate()
            {
                if !is_open() {
                    options = show();
                } else if options.page.get() != page {
                    draw_page(&options, page);
                }

                options.focus.set(stop);
                options.keep_focus();

                // These open a folder in Explorer.
                if !name(&options).starts_with("Open ") {
                    options.on_key(key, held, round % 9 == 0);
                }

                if is_open() && round % 7 == 0 {
                    name(&options);
                    draw(&options);
                }
            }

            if is_open() {
                options.close();
            }
        };

        let tabs = [Mode::Explorer, Mode::Dialog].map(|tab| (Page::Window, tab));
        let places: Vec<_> = PAGES.into_iter().map(|(page, ..)| (page, Mode::Launcher)).chain(tabs).collect();
        let settings = [Settings::default(), odd()];

        // A window belongs to a thread, so each has its own.
        std::thread::scope(|scope| {
            for thread in 0..THREADS {
                let (places, settings) = (&places, &settings);

                scope.spawn(move || {
                    for number in (thread..places.len() * settings.len()).step_by(THREADS) {
                        let (place, settings) = (number / settings.len(), &settings[number % settings.len()]);
                        press_all(settings, SCALINGS[(place + number) % SCALINGS.len()], places[place]);
                    }
                });
            }
        });
    }
}
