//! What a screen reader finds in the Options window, and what it may do there.

use std::cell::RefMut;

use glide_core::access::{Id, Part, Role, SayKind, Saying, State, Tree, WINDOW};
use glide_core::placement::Rect;
use glide_core::{accent, list};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

use super::controls::{Control, Kind, Style, TABS, Table};
use super::keyboard::{Focus, group};
use super::pages::{Draft, PAGES, Page, Place};
use super::{FOOTER, FOOTER_BUTTONS, Options, PADDING, SIDEBAR, TITLE, TITLE_BUTTON, Target, preview};
use crate::access::{Access, Act, Described};

const PAGE_LIST: Id = [1, 0, 0];
/// Followed by the number of the page.
const PAGE_NAME: i32 = 2;
/// These are followed by a number for the page and its tab, so that nothing on
/// it is taken for what was on another one.
const PAGE: i32 = 3;
const CONTROL: i32 = 4;
/// Of a control that has several: a row, a tab, a color.
const PIECE: i32 = 5;
const FOOTER_BUTTON: i32 = 6;
const STATUS: i32 = 7;
const MINIMIZE: Id = [8, 0, 0];
const CLOSE: Id = [9, 0, 0];
/// Only said: that a shortcut is awaited, and which row is chosen.
const RECORDING: Id = [10, 0, 0];
const CHOSEN: i32 = 11;

/// More than there are controls on a page.
const MOST_CONTROLS: i32 = 1000;

/// The dots between the parts of a text are for the eye.
fn plain(text: &str) -> String {
    text.replace("  ·  ", ", ")
}

fn around(a: Rect, b: Rect) -> Rect {
    Rect {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

/// The parts of a page while they are being collected.
struct Listing<'a> {
    it: &'a Options,
    draft: RefMut<'a, Draft>,
    /// The number for the page.
    page: i32,
    parts: Vec<Part>,
    says: Vec<Saying>,
    /// The page or the section that controls go into now, among the parts.
    group: usize,
}

impl Listing<'_> {
    /// Adds a part to the group, which grows with it.
    fn add(&mut self, part: Part) {
        let group = &mut self.parts[self.group];

        if group.id != [PAGE, self.page, 0] {
            group.area = around(group.area, part.area);
        }

        self.parts.push(part);
    }

    fn part(&self, id: Id, role: Role, name: impl Into<String>, area: Rect) -> Part {
        Part::new(id, self.parts[self.group].id, role, name, area)
    }

    fn say(&mut self, id: Id, text: String, kind: SayKind) {
        self.says.push(Saying { id, text: Some(text), kind });
    }

    fn control(&mut self, number: usize, control: &Control) {
        let (it, area) = (self.it, control.area);
        let id = [CONTROL, self.page, number as i32];

        match &control.kind {
            Kind::Panel(_) => {}
            Kind::Label(Style::Title, text) => self.parts[self.group].name.clone_from(text),
            Kind::Label(Style::Section, text) => {
                let section = Part::new(id, [PAGE, self.page, 0], Role::Group, text.as_str(), area);
                self.group = self.parts.len();
                self.parts.push(section);
            }
            Kind::Label(style, text) => {
                let text = plain(text);

                if let Style::Note = style {
                    let help = &mut self.parts[self.group].help;
                    help.push_str(if help.is_empty() { "" } else { " " });
                    help.push_str(&text);
                }

                let part = self.part(id, Role::Text, text, area);
                self.add(part);
            }
            Kind::Check(text, switch) => {
                let state = State::On(*switch(&mut self.draft));
                let part = self.part(id, Role::CheckBox, *text, area);
                self.add(Part { state, takes_focus: true, ..part });
            }
            Kind::Theme(text, choice) => {
                let controls = it.controls();
                let group = group(&controls, number);
                let part = self.part(id, Role::RadioButton, *text, area);
                self.add(Part {
                    state: State::Chosen(self.draft.settings.theme == *choice),
                    place: Some(((number - group.start) as i32 + 1, group.len() as i32)),
                    takes_focus: true,
                    ..part
                });
            }
            Kind::Accents => {
                let chosen = accent::find(&self.draft.settings.accent);

                for (at, accent) in accent::ALL.iter().enumerate() {
                    let area = it.accent_area(area, at as i32);
                    let state = State::Chosen(accent == chosen);
                    self.piece(number, (at, accent::ALL.len()), Role::RadioButton, accent.label, area, state);
                }
            }
            Kind::Button { text, is_enabled, .. } => {
                let part = self.part(id, Role::Button, *text, area);
                self.add(Part { is_enabled: *is_enabled, takes_focus: true, takes_press: true, ..part });
            }
            Kind::Choice { label, choices, chosen, .. } => {
                let chosen = chosen(&mut self.draft).min(choices.len() - 1);
                let state = State::Value(choices[chosen].to_owned());
                let part = self.part(id, Role::ComboBox, *label, area);
                self.add(Part { state, takes_focus: true, takes_press: true, ..part });
            }
            Kind::Shortcut { label, name, .. } => {
                let shortcut = name(&self.draft);
                let is_none = shortcut.is_empty();
                let name = if is_none { (*label).to_owned() } else { format!("{label}, {shortcut}") };
                let part = self.part(id, Role::Button, name, area);
                self.add(Part { takes_focus: true, takes_press: true, ..part });
                self.say(id, shortcut, SayKind::State);

                if it.recording.get() == Some(number) {
                    let hint = "Press the new shortcut. Esc cancels.";
                    self.say(RECORDING, hint.to_owned(), SayKind::News);
                }
            }
            Kind::Table(table) => self.table(id, number, area, table),
            Kind::TextBox { label, window, .. } => {
                let part = self.part(id, Role::TextBox, *label, area);
                self.add(Part { takes_focus: true, window: window.0 as isize, ..part });
            }
            Kind::Tabs => {
                let name = self.parts[self.group].name.clone();
                let tabs = self.part(id, Role::Tab, name, area);
                self.add(tabs);

                for (at, (text, mode)) in TABS.into_iter().enumerate() {
                    let (area, state) = (it.tab_area(area, mode), State::Chosen(self.draft.tab == mode));
                    self.piece(number, (at, TABS.len()), Role::TabItem, text, area, state);
                    self.parts.last_mut().unwrap().parent = id;
                }
            }
            Kind::Preview(preview) => {
                let which = TABS.iter().find(|(_, mode)| *mode == preview.mode).map_or("", |(name, _)| name);
                let words = preview.in_words(&self.draft.settings);
                let part = self.part(id, Role::Image, format!("{which}, {words}"), area);
                self.add(Part { takes_focus: true, ..part });
                self.say(id, words, SayKind::State);
            }
            Kind::Align(side, preview) => {
                let state = State::On(preview.is_at(&self.draft.settings, *side));
                let name = format!("Align {}", format!("{side:?}").to_lowercase());
                let part = self.part(id, Role::Button, name, area);
                self.add(Part { state, takes_focus: true, ..part });
            }
            Kind::UnderDialog => {
                let state = State::On(!self.draft.settings.layout.dialog_bar.inside);
                let part = self.part(id, Role::Button, "Under the dialog", area);
                self.add(Part { state, takes_focus: true, ..part });
            }
            Kind::Size => {
                let text = plain(&preview::describe(&self.draft.settings, self.draft.tab));
                let part = self.part(id, Role::Text, text, area);
                self.add(part);
            }
        }
    }

    /// One of several in a control, with its place among them.
    fn piece(
        &mut self,
        control: usize,
        (at, count): (usize, usize),
        role: Role,
        name: &str,
        area: Rect,
        state: State,
    ) {
        let id = [PIECE, self.page * MOST_CONTROLS + control as i32, at as i32];
        let place = Some((at as i32 + 1, count as i32));
        let part = self.part(id, role, name, area);
        self.add(Part { state, place, takes_focus: true, ..part });
    }

    fn table(&mut self, id: Id, number: usize, area: Rect, table: &Table) {
        let it = self.it;
        let rows = (table.cells)(&mut self.draft);
        let Place { chosen, first } = *(table.place)(&mut self.draft);
        let height = it.scale(28);
        let top = area.top + height + it.scale(2);
        let row_area = |at: usize| Rect {
            top: top + (at as i32 - first as i32) * height,
            bottom: top + (at as i32 - first as i32 + 1) * height,
            ..area
        };

        // It has no name on screen. The section over it says what is in it.
        let name = self.parts[self.group].name.clone();
        let part = self.part(id, Role::List, name, area);
        self.add(Part { takes_focus: true, ..part });

        if rows.is_empty() {
            let text = self.part([PIECE, self.page * MOST_CONTROLS + number as i32, 0], Role::Text, "", area);
            let name = "Nothing yet. Add one below.".to_owned();
            self.parts.push(Part { parent: id, name, area: row_area(first), ..text });
        }

        for (at, cells) in rows.iter().enumerate() {
            let cells: Vec<&str> = cells.iter().map(|cell| &**cell).filter(|cell| !cell.is_empty()).collect();
            let name = if cells.is_empty() { "Empty".to_owned() } else { cells.join(", ") };

            if at == chosen {
                // The focus says it in the list, and the letters in the boxes.
                // It is news after a button.
                let is_button = |number: usize| matches!(it.controls()[number].kind, Kind::Button { .. });
                let is_told = it.focused().is_some_and(is_button);
                let kind = if is_told { SayKind::State } else { SayKind::Quiet };
                let text = format!("{name}, {} of {}", at + 1, rows.len());
                self.say([CHOSEN, self.page, number as i32], text, kind);
            }

            let is_in_view = (first..first + table.rows).contains(&at);
            // The list, which has its size, is not to grow with its rows.
            let id_of_row = [PIECE, self.page * MOST_CONTROLS + number as i32, at as i32];
            self.parts.push(Part {
                state: State::Chosen(at == chosen),
                place: Some((at as i32 + 1, rows.len() as i32)),
                is_in_view,
                takes_focus: true,
                ..Part::new(id_of_row, id, Role::ListItem, name, row_area(at))
            });
        }
    }
}

impl Options {
    /// The window as it is now, with or without the keyboard.
    fn tree(&self, has_keyboard: bool) -> Tree {
        let (width, height) = self.size();
        let (title, sidebar, button) = (self.scale(TITLE), self.scale(SIDEBAR), self.scale(TITLE_BUTTON));
        let (controls, here) = (self.controls(), self.page_number());
        // There are none before the first page is ready.
        let on_page = controls.len().saturating_sub(FOOTER_BUTTONS);

        let whole = Part::new(WINDOW, WINDOW, Role::Window, "Glide Options", Rect::at(0, 0, width, height));
        let names = Rect { left: 0, top: title, right: sidebar, bottom: height };
        let mut parts = vec![whole, Part::new(PAGE_LIST, WINDOW, Role::Tab, "Pages", names)];

        for (at, (.., name)) in PAGES.into_iter().enumerate() {
            let id = [PAGE_NAME, at as i32, 0];
            parts.push(Part {
                state: State::Chosen(at == here),
                place: Some((at as i32 + 1, PAGES.len() as i32)),
                takes_focus: true,
                ..Part::new(id, PAGE_LIST, Role::TabItem, name, self.page_area(at))
            });
        }

        let page = self.page_and_tab();
        let area = Rect { left: sidebar, top: title, right: width, bottom: height - self.scale(FOOTER) };
        parts.push(Part::new([PAGE, page, 0], WINDOW, Role::Group, "", area));
        let group = parts.len() - 1;
        let mut listing =
            Listing { it: self, draft: self.draft.borrow_mut(), page, parts, says: Vec::new(), group };

        for (number, control) in controls[..on_page].iter().enumerate() {
            listing.control(number, control);
        }

        let (mut parts, mut says) = (listing.parts, listing.says);
        drop(listing.draft);

        for (at, control) in controls[on_page..].iter().enumerate() {
            if let Kind::Button { text, .. } = control.kind {
                let id = [FOOTER_BUTTON, at as i32, 0];
                let part = Part::new(id, WINDOW, Role::Button, text, control.area);
                parts.push(Part { takes_focus: true, takes_press: true, ..part });
            }
        }

        if let Some(status) = &*self.status.borrow() {
            let id = [STATUS, self.statuses.get(), 0];
            let area = Rect {
                left: sidebar + self.scale(PADDING),
                top: height - self.scale(FOOTER),
                right: width - self.scale(350),
                bottom: height,
            };
            parts.push(Part::new(id, WINDOW, Role::Text, &*status.text, area));
            says.push(Saying { id, text: Some(status.text.clone()), kind: SayKind::News });
        }

        for (id, name, place) in [(MINIMIZE, "Minimize", 2), (CLOSE, "Close", 1)] {
            let area = Rect::at(width - place * button, 0, button, title);
            let part = Part::new(id, WINDOW, Role::Button, name, area);
            parts.push(Part { takes_press: true, ..part });
        }

        Tree { focus: has_keyboard.then(|| self.focused_part(&controls)), parts, says, line: None }
    }

    /// A number for the page, and on the Window page for the tab too.
    fn page_and_tab(&self) -> i32 {
        let tab = if self.page.get() == Page::Window { self.draft.borrow().tab as i32 } else { 0 };
        (self.page_number() * TABS.len()) as i32 + tab
    }

    /// What has the keyboard. In a control with several parts, that is the one
    /// that is chosen.
    fn focused_part(&self, controls: &[Control]) -> Id {
        let page = self.page_and_tab();
        let Some(number) = self.focused() else {
            return [PAGE_NAME, self.page_number() as i32, 0];
        };

        if let Focus::Footer(at) = self.focus.get() {
            return [FOOTER_BUTTON, at as i32, 0];
        }

        let mut draft = self.draft.borrow_mut();
        let chosen = match &controls[number].kind {
            Kind::Accents => {
                let chosen = accent::find(&draft.settings.accent);
                accent::ALL.iter().position(|accent| accent == chosen)
            }
            Kind::Tabs => TABS.iter().position(|(_, mode)| *mode == draft.tab),
            Kind::Table(table) if !(table.cells)(&mut draft).is_empty() => {
                Some((table.place)(&mut draft).chosen)
            }
            _ => None,
        };
        let number = number as i32;

        match chosen {
            Some(chosen) => [PIECE, page * MOST_CONTROLS + number, chosen as i32],
            None => [CONTROL, page, number],
        }
    }

    /// The control with this number that is still there, and which of its
    /// parts.
    fn control_of(&self, [what, page, number]: Id) -> Option<(usize, Option<usize>)> {
        let on_page = self.controls.borrow().len().checked_sub(FOOTER_BUTTONS)?;
        let here = self.page_and_tab();
        let (number, piece) = match what {
            FOOTER_BUTTON => return Some((on_page + usize::try_from(page).ok()?, None)),
            CONTROL if page == here => (number, None),
            PIECE if page / MOST_CONTROLS == here => (page % MOST_CONTROLS, usize::try_from(number).ok()),
            _ => return None,
        };
        usize::try_from(number).ok().filter(|&number| number < on_page).map(|number| (number, piece))
    }

    /// Brings the window to the front, and the keyboard to a control.
    fn take_keyboard(&self) {
        self.shows_focus.set(true);
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { SetForegroundWindow(self.window) };
        self.pass_focus();
        self.redraw();
    }
}

impl Described for Options {
    fn access(&self) -> &Access {
        &self.access
    }

    fn describe(&self) -> Tree {
        // SAFETY: it only returns a handle.
        let focus = unsafe { GetFocus() };
        self.tree(focus == self.window || focus != HWND::default() && self.is_inside(focus))
    }

    fn act(&self, id: Id, act: Act) -> bool {
        match (id, &act) {
            (MINIMIZE, Act::Press) => self.on_click(Target::Minimize),
            (CLOSE, Act::Press) => self.close(),
            ([PAGE_NAME, page, _], Act::Choose | Act::Focus) => {
                self.focus_clicked(None);
                self.go_to(page as usize);

                if act == Act::Focus {
                    self.take_keyboard();
                }
            }
            _ => {
                let Some((number, piece)) = self.control_of(id) else {
                    return false;
                };
                let controls = self.controls();
                let control = &controls[number];

                let is_possible = match (&act, &control.kind) {
                    (Act::Focus, _) => control.is_stop(),
                    (Act::Switch, Kind::Check(..) | Kind::Align(..) | Kind::UnderDialog) => true,
                    (Act::Choose, Kind::Theme(..)) => true,
                    (Act::Choose, Kind::Accents | Kind::Table(_) | Kind::Tabs) => piece.is_some(),
                    (Act::Reveal, Kind::Table(_)) => piece.is_some(),
                    (Act::Press, Kind::Button { is_enabled, .. }) => *is_enabled,
                    (Act::Press, Kind::Choice { .. } | Kind::Shortcut { .. }) => true,
                    _ => false,
                };

                if !is_possible {
                    return false;
                }

                if let Kind::Table(table) = &control.kind
                    && let Some(row) = piece
                {
                    let mut draft = self.draft.borrow_mut();
                    let place = (table.place)(&mut draft);
                    place.first = list::reveal(place.first, row, table.rows);
                }

                if act != Act::Reveal {
                    self.recording.set(None);
                    self.forget_refusal();
                    self.focus_clicked(Some(number));
                    let is_choice = matches!(control.kind, Kind::Theme(..)) || piece.is_some();

                    if act == Act::Focus {
                        // One of several is chosen by going to it.
                        if is_choice {
                            self.click(number, control, piece);
                        }

                        self.take_keyboard();
                    } else {
                        self.click(number, control, piece);
                    }
                }
            }
        }

        self.redraw();
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::HashSet;
    use std::rc::Rc;

    use glide_core::access::{Change, Part, Role, State, WINDOW, changes};
    use glide_core::settings::{Settings, Theme};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetFocus, SetKeyboardState, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_F9, VK_LEFT, VK_RETURN, VK_SPACE,
        VK_TAB, VK_VOLUME_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CWPSTRUCT, CallNextHookEx, SendMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_CALLWNDPROC,
        WM_CHAR, WM_KEYDOWN, WM_PARENTNOTIFY,
    };

    use super::super::controls::{Kind, Style};
    use super::super::keyboard::tests::{PLAIN, SHIFT, go, press};
    use super::super::pages::{PAGES, Page};
    use super::super::tests::{draw_page, odd, open};
    use super::*;
    use crate::layout::Mode;

    fn opened(page: Page) -> Rc<Options> {
        let options = open(Settings::default(), 96);
        draw_page(&options, page);
        options
    }

    fn part(options: &Options, role: Role, name: &str) -> Part {
        let tree = options.tree(true);
        let found: Vec<&Part> =
            tree.parts.iter().filter(|part| part.role == role && part.name == name).collect();
        assert_eq!(found.len(), 1, "{role:?} {name} among {:#?}", names(&tree));
        found[0].clone()
    }

    fn names(tree: &Tree) -> Vec<(Role, &str)> {
        tree.parts.iter().map(|part| (part.role, &*part.name)).collect()
    }

    /// What is told of something that happens, in words.
    fn told<T>(options: &Options, happens: impl FnOnce() -> T) -> Vec<String> {
        let mut known = Tree::default();
        changes(&mut known, &options.tree(true));
        happens();
        let now = options.tree(true);
        let name = |id| now.find(id).unwrap().name.clone();
        let words = |change| match change {
            Change::Focus(id) => format!("focus {}", name(id)),
            Change::On(id, is_on) => format!("{} {is_on}", name(id)),
            Change::Value(id, text) => format!("{} = {text}", name(id)),
            Change::Say(saying) => saying.text.unwrap(),
            Change::Structure => "structure".to_owned(),
            Change::Typed | Change::Caret => panic!("there is no search line"),
        };
        changes(&mut known, &now).into_iter().map(words).collect()
    }

    /// A key that goes to the window itself, as while it waits for a shortcut.
    fn send(options: &Options, key: VIRTUAL_KEY) {
        // SAFETY: the window belongs to this thread.
        unsafe {
            SendMessageW(options.window, WM_KEYDOWN, Some(WPARAM(key.0.into())), Some(LPARAM(0)));
        }
    }

    /// Windows tells the window of each text box that it makes, and passes on
    /// what others ask while it is at it.
    extern "system" fn ask(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // SAFETY: that is what Windows passes to such a hook.
        if unsafe { &*(lparam.0 as *const CWPSTRUCT) }.message == WM_PARENTNOTIFY {
            super::super::with(|options| {
                ASKED.set(ASKED.get() + 1);
                let tree = options.describe();
                assert!(tree.find(WINDOW).is_some());
            });
        }
        // SAFETY: passes on what came in.
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    thread_local! { static ASKED: Cell<usize> = const { Cell::new(0) }; }

    #[test]
    fn a_page_that_is_not_ready_can_be_asked_about() {
        // The window is there a little before its first page.
        let options = open(Settings::default(), 96);
        let tree = options.describe();
        assert_eq!(names(&tree)[..2], [(Role::Window, "Glide Options"), (Role::Tab, "Pages")]);
        assert_eq!(tree.parts.iter().filter(|part| part.role == Role::Button).count(), 2);
        assert!(!options.act([FOOTER_BUTTON, 1, 0], Act::Press));

        // SAFETY: the hook is for this thread and is gone before the test ends.
        let hook =
            unsafe { SetWindowsHookExW(WH_CALLWNDPROC, Some(ask), None, GetCurrentThreadId()) }.unwrap();

        for (page, ..) in PAGES {
            draw_page(&options, page);
        }

        // SAFETY: as above.
        unsafe { UnhookWindowsHookEx(hook) }.unwrap();
        assert!(ASKED.get() > 10, "asked {} times", ASKED.get());
        options.close();
    }

    #[test]
    fn everything_with_the_keyboard_has_a_name() {
        for settings in [Settings::default(), odd()] {
            let options = open(settings, 96);

            for (page, _, label) in PAGES {
                for tab in [Mode::Launcher, Mode::Explorer, Mode::Dialog] {
                    options.draft.borrow_mut().tab = tab;
                    draw_page(&options, page);
                    let tree = options.tree(true);
                    let mut ids = HashSet::new();

                    for part in &tree.parts {
                        assert!(ids.insert(part.id), "{label}: {part:?} is there twice");
                        assert!(!part.name.is_empty(), "{label}: {part:?} has no name");
                        assert!(part.id == WINDOW || ids.contains(&part.parent), "{label}: {part:?}");
                        assert!(part.area.width() > 0 && part.area.height() > 0, "{label}: {part:?}");
                    }

                    // Around once with the Tab key.
                    options.focus_clicked(None);
                    let mut stops = HashSet::new();

                    while stops.insert(options.tree(true).focus.unwrap()) {
                        let tree = options.tree(true);
                        let here = tree.find(tree.focus.unwrap()).expect(label);
                        assert!(here.takes_focus, "{label}: {here:?}");
                        assert_ne!(here.state, State::Chosen(false), "{label}: {here:?}");
                        press(&options, VK_TAB, PLAIN);
                    }

                    assert!(stops.len() >= 4, "{label}");
                    assert_eq!(options.tree(false).focus, None);
                }
            }
        }
    }

    #[test]
    fn the_window_begins_with_its_pages() {
        let options = opened(Page::General);
        let tree = options.tree(true);
        assert_eq!(
            names(&tree)[..3],
            [(Role::Window, "Glide Options"), (Role::Tab, "Pages"), (Role::TabItem, "General")]
        );
        assert_eq!(
            names(&tree)[12..15],
            [
                (Role::Group, "General"),
                (Role::CheckBox, "Start Glide when Windows starts"),
                (Role::CheckBox, "Show Glide in the notification area")
            ]
        );
        let end = tree.parts.len() - 5;
        let last = ["OK", "Cancel", "Apply", "Minimize", "Close"].map(|name| (Role::Button, name));
        assert_eq!(names(&tree)[end..], last);

        let second = &tree.parts[3];
        assert_eq!((second.place, &second.state), (Some((2, 10)), &State::Chosen(false)));
        assert_eq!(tree.focus, Some(tree.parts[2].id));
        // The pages come first where they are, and so does what is on one.
        assert_eq!(tree.at((20, 70)).unwrap().name, "General");
        let check = &tree.parts[13];
        assert_eq!(tree.at((check.area.left, check.area.top)), Some(check));
    }

    #[test]
    fn a_section_holds_its_controls_and_its_notes() {
        let options = opened(Page::General);
        let section = part(&options, Role::Group, "Open folder with");
        assert!(section.help.starts_with("Leave the program empty"));
        assert_eq!(section.parent, part(&options, Role::Group, "General").id);
        let program = part(&options, Role::TextBox, "Program");
        assert_eq!(program.parent, section.id);
        assert!(section.area.contains((program.area.left, program.area.bottom - 1)));
        assert!(options.is_inside(HWND(program.window as *mut _)));

        let options = opened(Page::Hotkey);
        let keys = part(&options, Role::Group, "In the search window");
        assert!(keys.help.starts_with("Enter open, Ctrl+Enter open folder, "));

        // Without a section, they belong to the page.
        let options = opened(Page::Priorities);
        assert!(part(&options, Role::Group, "Priorities").help.starts_with("One folder per line."));
    }

    #[test]
    fn check_boxes_choices_and_themes_say_what_they_are_set_to() {
        let options = opened(Page::General);
        go(&options, Page::General, "Show Glide in the notification area");
        let tray = || part(&options, Role::CheckBox, "Show Glide in the notification area");
        assert_eq!(tray().state, State::On(true));
        assert_eq!(
            told(&options, || press(&options, VK_SPACE, PLAIN)),
            ["Show Glide in the notification area false"]
        );

        go(&options, Page::Hotkey, "Pressing it while Glide is open");
        let choice = part(&options, Role::ComboBox, "Pressing it while Glide is open");
        assert_eq!((choice.state, choice.takes_press), (State::Value("Hides Glide".into()), true));
        assert_eq!(
            told(&options, || press(&options, VK_DOWN, PLAIN)),
            ["Pressing it while Glide is open = Keeps Glide open"]
        );

        options.draft.borrow_mut().settings.theme = Theme::Light;
        go(&options, Page::Appearance, "Light");
        let light = part(&options, Role::RadioButton, "Light");
        assert_eq!((light.state, light.place), (State::Chosen(true), Some((2, 3))));
        assert_eq!(told(&options, || press(&options, VK_DOWN, PLAIN)), ["focus Dark"]);
        press(&options, VK_TAB, PLAIN);
        let accents: Vec<Part> =
            options.tree(true).parts.into_iter().filter(|part| part.role == Role::RadioButton).collect();
        assert_eq!(accents.len(), 3 + 8);
        assert_eq!(accents[4].place, Some((2, 8)));
        assert_eq!(accents[3].parent, part(&options, Role::Group, "Accent color").id);
    }

    #[test]
    fn a_shortcut_is_told_when_it_changes() {
        let options = opened(Page::Hotkey);
        go(&options, Page::Hotkey, "Show Glide");
        assert_eq!(part(&options, Role::Button, "Show Glide, Ctrl+Shift+Alt+/").place, None);
        let waits = told(&options, || press(&options, VK_RETURN, PLAIN));
        assert_eq!(waits, ["Press the new shortcut. Esc cancels."]);

        // It says so each time.
        let refused = "That combination cannot be a shortcut. Hold Ctrl, Alt, Shift or Win with a letter, \
                       digit, F-key, Space or /.";
        let status =
            |told: Vec<String>| told.into_iter().filter(|text| text != "structure").collect::<Vec<_>>();
        assert_eq!(status(told(&options, || send(&options, VK_VOLUME_UP))), [refused]);
        assert_eq!(status(told(&options, || send(&options, VK_VOLUME_UP))), [refused]);
        assert_eq!(part(&options, Role::Text, refused).parent, WINDOW);

        let hold = |state: u8| {
            let mut keys = [0; 256];
            keys[usize::from(VK_CONTROL.0)] = state;
            // SAFETY: these are the keys of this thread only.
            unsafe { SetKeyboardState(&keys) }.unwrap();
        };
        hold(0x80);
        let taken = status(told(&options, || send(&options, VK_F9)));
        hold(0);
        assert_eq!(taken, ["Ctrl+F9"]);
        go(&options, Page::Hotkey, "Reset to default");
        assert_eq!(told(&options, || press(&options, VK_SPACE, PLAIN)), ["Ctrl+Shift+Alt+/"]);
    }

    #[test]
    fn a_list_tells_the_row_that_is_chosen() {
        let options = opened(Page::WebSearch);
        go(&options, Page::WebSearch, "list");
        let list = part(&options, Role::List, "Web Search");
        let tree = options.tree(true);
        let rows: Vec<&Part> = tree.children(list.id).collect();
        let count = options.draft.borrow().settings.web_searches.len();
        assert_eq!((rows.len(), rows[0].place), (count, Some((1, count as i32))));
        assert_eq!((tree.focus, &rows[0].state), (Some(rows[0].id), &State::Chosen(true)));
        let second = rows[1].name.clone();
        assert!(second.matches(", ").count() == 2);

        // The focus says it there.
        assert_eq!(told(&options, || press(&options, VK_DOWN, PLAIN)), [format!("focus {second}")]);

        press(&options, VK_TAB, PLAIN);
        let added = told(&options, || press(&options, VK_SPACE, PLAIN));
        let new = "new, New site, https://example.com/search?q={query}";
        assert_eq!(added, ["structure", &format!("{new}, {0} of {0}", count + 1)]);
        go(&options, Page::WebSearch, "Move up");
        let moved = told(&options, || press(&options, VK_SPACE, PLAIN));
        assert_eq!(moved, [format!("{new}, {count} of {}", count + 1)]);

        // Typing in its fields says nothing more than the letters.
        go(&options, Page::WebSearch, "Name");
        let typed = told(&options, || {
            // SAFETY: the box belongs to this thread.
            unsafe { SendMessageW(options.focused_box.get(), WM_CHAR, Some(WPARAM(0x78)), Some(LPARAM(1))) };
        });
        assert_eq!(typed, [""; 0]);

        options.draft.borrow_mut().settings.web_searches.clear();
        go(&options, Page::WebSearch, "list");
        let tree = options.tree(true);
        assert_eq!(tree.focus, Some(list.id));
        let rows: Vec<_> = tree.children(list.id).map(|part| (part.role, &*part.name)).collect();
        assert_eq!(rows, [(Role::Text, "Nothing yet. Add one below.")]);
    }

    #[test]
    fn the_picture_is_told_in_words() {
        let options = opened(Page::Window);
        go(&options, Page::Window, "picture");
        let picture = options.tree(true).parts.into_iter().find(|part| part.role == Role::Image).unwrap();
        assert!(picture.name.starts_with("Search window, 50% across, "), "{}", picture.name);
        assert!(picture.name.ends_with("% down, width auto, 9 rows"), "{}", picture.name);

        let moved = told(&options, || press(&options, VK_LEFT, PLAIN));
        assert!(moved.contains(&"Align center false".to_owned()), "{moved:?}");
        assert!(moved.last().unwrap().ends_with("% down, width auto, 9 rows"), "{moved:?}");
        let sized = told(&options, || press(&options, VK_LEFT, SHIFT));
        assert!(sized.last().unwrap().contains(" down, width "), "{sized:?}");

        press(&options, VK_TAB, PLAIN);
        let aligned = told(&options, || press(&options, VK_SPACE, PLAIN));
        assert_eq!(aligned[0], "Align left true");
        assert!(aligned[1].starts_with("0% across, "), "{aligned:?}");

        // Another tab is another picture, and says no more than its name.
        go(&options, Page::Window, "tabs");
        assert_eq!(told(&options, || press(&options, VK_DOWN, PLAIN)), ["structure", "focus Explorer bar"]);
        press(&options, VK_DOWN, PLAIN);
        assert_eq!(part(&options, Role::Button, "Under the dialog").state, State::On(true));
        let name = options.tree(true).parts.into_iter().find(|part| part.role == Role::Image).unwrap().name;
        assert!(name.starts_with("Dialog bar, ") && name.contains(", under the dialog, "), "{name}");
    }

    #[test]
    fn a_reader_can_do_what_a_click_does() {
        let options = opened(Page::General);
        let tray = part(&options, Role::CheckBox, "Show Glide in the notification area").id;
        assert!(options.act(tray, Act::Switch));
        assert!(!options.draft.borrow().settings.show_tray_icon);
        assert_eq!(options.tree(true).focus, Some(tray));
        assert!(!options.act(tray, Act::Press) && !options.act(tray, Act::Choose));

        let appearance = part(&options, Role::TabItem, "Appearance").id;
        assert!(options.act(appearance, Act::Choose));
        assert_eq!((options.page.get(), options.tree(true).focus), (Page::Appearance, Some(appearance)));
        // What was on the page before is not there any more.
        assert!(!options.act(tray, Act::Switch));

        let light = part(&options, Role::RadioButton, "Light").id;
        assert!(options.act(light, Act::Choose));
        assert_eq!(options.draft.borrow().settings.theme, Theme::Light);
        let last = options.tree(true).parts.into_iter().rfind(|part| part.role == Role::RadioButton).unwrap();
        assert!(options.act(last.id, Act::Choose));
        assert_eq!(options.tree(true).focus, Some(last.id));

        // The menu picks the next one in a test.
        draw_page(&options, Page::Hotkey);
        let choice = part(&options, Role::ComboBox, "Pressing it while Glide is open");
        assert!(options.act(choice.id, Act::Press));
        assert_eq!(
            options.tree(true).find(choice.id).unwrap().state,
            State::Value("Keeps Glide open".into())
        );

        draw_page(&options, Page::WebSearch);
        let list = part(&options, Role::List, "Web Search").id;
        let tree = options.tree(true);
        let row = tree.children(list).last().unwrap().id;
        assert!(options.act(row, Act::Reveal) && options.act(row, Act::Choose));
        let count = options.draft.borrow().settings.web_searches.len();
        assert_eq!(options.draft.borrow().site.chosen, count - 1);
        let up = part(&options, Role::Button, "Move up").id;
        assert!(options.act(up, Act::Press));
        assert_eq!(options.draft.borrow().site.chosen, count - 2);

        let name = part(&options, Role::TextBox, "Name");
        assert!(options.act(name.id, Act::Focus));
        // SAFETY: it only returns a handle.
        assert_eq!(unsafe { GetFocus() }.0 as isize, part(&options, Role::TextBox, "Name").window);
        let is_gray = |part: &&Part| !part.is_enabled;
        options.draft.borrow_mut().settings.web_searches.clear();
        draw_page(&options, Page::WebSearch);
        let gray = options.tree(true).parts.iter().find(is_gray).unwrap().clone();
        assert_eq!(gray.name, "Remove");
        assert!(!options.act(gray.id, Act::Press));

        let close = part(&options, Role::Button, "Close").id;
        assert!(options.act(close, Act::Press));
        assert!(super::super::OPTIONS.with_borrow(Option::is_none));
    }

    #[test]
    fn no_control_is_forgotten() {
        for (page, ..) in PAGES {
            let options = opened(page);
            let tree = options.tree(true);

            for control in options.controls().iter() {
                let is_there = |part: &Part| {
                    part.area == control.area
                        || control.area.contains((part.area.left, part.area.top)) && part.role != Role::Group
                };
                let is_plain =
                    matches!(control.kind, Kind::Panel(_) | Kind::Label(Style::Title | Style::Section, _));
                assert!(is_plain || tree.parts.iter().any(is_there), "{page:?}");
            }
        }
    }
}
