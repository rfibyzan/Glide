//! What moves in the Options window: the markers of the chosen page and of the
//! chosen tab, which slide to another one, as the line around what has the
//! keyboard does; a box that is checked; and the field of a shortcut that was
//! refused.

use std::cell::Cell;
use std::time::Instant;

use glide_core::motion::{self, Refusal, Tick};
use glide_core::placement::Rect;
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::controls::{Control, Kind};
use super::keyboard::Focus;
use super::pages::Page;
use super::{Options, SIDEBAR, TITLE};
use crate::gdi::to_win;
use crate::layout::Mode;
use crate::theme;

/// The timer for the next picture.
pub(super) const MOVING: usize = 1;

pub(super) struct Moves {
    /// The moment that is on the screen. All of a picture is of the same one.
    now: Cell<Instant>,
    page: Slide,
    tab: Slide,
    line: Cell<Option<(Line, Instant)>>,
    ticked: Cell<Option<Ticked>>,
    refused: Cell<Option<Refused>>,
}

/// Where a marker was when another place was chosen, and when that was.
type Slide = Cell<Option<(i32, Instant)>>;

/// The area of the line around what has the keyboard, and how round its corners
/// are.
pub(super) type Line = (Rect, i32);

/// The box that was checked or cleared last, and how it looked then.
#[derive(Clone, Copy)]
struct Ticked {
    control: usize,
    from: Tick,
    is_on: bool,
    since: Instant,
}

/// The field that did not take a shortcut.
#[derive(Clone, Copy)]
struct Refused {
    control: usize,
    since: Instant,
    is_moving: bool,
}

impl Moves {
    pub(super) fn new() -> Self {
        Self {
            now: Cell::new(Instant::now()),
            page: Cell::default(),
            tab: Cell::default(),
            line: Cell::default(),
            ticked: Cell::default(),
            refused: Cell::default(),
        }
    }

    fn elapsed(&self, since: Instant) -> u32 {
        self.now.get().duration_since(since).as_millis() as u32
    }

    /// Where a marker is on the way to its place.
    fn marker(&self, slide: &Slide, place: i32) -> i32 {
        slide.get().map_or(place, |(from, since)| motion::slide(from, place, self.elapsed(since)))
    }

    /// How long all of it stays as it is, and nothing once it is at rest.
    fn wait(&self) -> Option<u32> {
        let slides = [&self.page, &self.tab].map(|slide| slide.get().map(|(_, since)| since));
        let is_sliding = slides.into_iter().flatten().any(|since| self.elapsed(since) < motion::SLIDE_MS);
        let is_ticking =
            self.ticked.get().is_some_and(|it| self.elapsed(it.since) < motion::check_ms(it.is_on));

        if is_sliding || is_ticking || self.is_line_on_its_way() {
            return Some(motion::FRAME_MS);
        }

        let Refused { since, is_moving, .. } = self.refused.get()?;
        let elapsed = self.elapsed(since);
        motion::refusal(elapsed, is_moving).map(|_| motion::refusal_wait(elapsed, is_moving))
    }

    fn is_line_on_its_way(&self) -> bool {
        self.line.get().is_some_and(|(_, since)| self.elapsed(since) < motion::LINE_MS)
    }

    /// Everything is at its place at once.
    pub(super) fn stop(&self) {
        self.page.take();
        self.tab.take();
        self.line.take();
        self.ticked.take();
        self.refused.take();
    }
}

impl Options {
    /// What marks the chosen page.
    pub(super) fn page_marker(&self) -> Rect {
        let place = self.page_area(self.page_number());
        let top = self.moves.marker(&self.moves.page, place.top);
        Rect::at(place.left, top, place.width(), place.height())
    }

    /// What marks the chosen tab.
    pub(super) fn tab_marker(&self, strip: Rect, tab: Mode) -> Rect {
        let place = self.tab_area(strip, tab);
        let left = self.moves.marker(&self.moves.tab, place.left);
        Rect::at(left, place.top, place.width(), place.height())
    }

    /// Another page is open: its marker comes from where it was. The tabs of
    /// that page are new, and theirs does not move.
    pub(super) fn slide_page(&self, before: Rect) {
        self.moves.tab.take();
        self.slide(&self.moves.page, before.top);
    }

    pub(super) fn slide_tab(&self, before: Rect) {
        self.slide(&self.moves.tab, before.left);
    }

    fn slide(&self, slide: &Slide, from: i32) {
        let now = Instant::now();
        slide.set(theme::may_move().then_some((from, now)));
        self.move_on(now);
        self.redraw();
    }

    /// Where the line around what has the keyboard is at this moment.
    pub(super) fn line(&self) -> Line {
        let (place, round) = self.focus_place();
        let Some(((from, from_round), since)) = self.moves.line.get() else {
            return (place, round);
        };
        let at = |from, to| motion::follow(from, to, self.moves.elapsed(since));
        let area = Rect {
            left: at(from.left, place.left),
            top: at(from.top, place.top),
            right: at(from.right, place.right),
            bottom: at(from.bottom, place.bottom),
        };
        (area, at(from_round, round))
    }

    pub(super) fn line_is_on_its_way(&self) -> bool {
        self.moves.is_line_on_its_way()
    }

    /// Shows the line after a key, which may have moved the keyboard. If it was
    /// to be seen `before`, it comes from there, unless its page is gone.
    pub(super) fn show_line(&self, before: Option<(Page, Line)>) {
        let is_here = |page| page == self.page.get() || self.focus.get() == Focus::Pages;
        self.shows_focus.set(true);

        match before.filter(|&(page, _)| is_here(page)) {
            Some((_, line)) if line != self.line() => {
                let now = Instant::now();
                self.moves.line.set(theme::may_move().then_some((line, now)));
                self.move_on(now);
            }
            Some(_) => {}
            None => _ = self.moves.line.take(),
        }

        self.redraw();
    }

    /// The line is for those who use the keys, and this was the mouse.
    pub(super) fn hide_line(&self) {
        self.shows_focus.set(false);
        self.moves.line.take();
    }

    /// A box was checked or cleared, and looks like it from now on.
    pub(super) fn slide_tick(&self, control: usize, is_on: bool) {
        let (from, now) = (self.tick(control, !is_on), Instant::now());
        let ticked = Ticked { control, from, is_on, since: now };
        self.moves.ticked.set(theme::may_move().then_some(ticked));
        self.move_on(now);
        self.redraw();
    }

    /// How a box looks that is on or off.
    pub(super) fn tick(&self, control: usize, is_on: bool) -> Tick {
        match self.moves.ticked.get() {
            Some(it) if it.control == control => motion::check(it.from, is_on, self.moves.elapsed(it.since)),
            _ => Tick::at_rest(is_on),
        }
    }

    /// The controls are other ones now, and nothing of the old ones moves on.
    pub(super) fn forget_controls(&self) {
        self.moves.ticked.take();
        self.forget_refusal();
    }

    /// A field says that it cannot take the shortcut it was given.
    pub(super) fn refuse(&self, control: usize) {
        let now = Instant::now();
        self.moves.refused.set(Some(Refused { control, since: now, is_moving: theme::may_move() }));
        self.move_on(now);
        self.redraw();
    }

    /// The next key or click is another try.
    pub(super) fn forget_refusal(&self) {
        if self.moves.refused.take().is_some() {
            self.redraw();
        }
    }

    /// How a control looks that refused a shortcut.
    pub(super) fn refusal(&self, control: usize) -> Option<Refusal> {
        let refused = self.moves.refused.get().filter(|refused| refused.control == control)?;
        motion::refusal(self.moves.elapsed(refused.since), refused.is_moving)
    }

    /// Draws what moves as it is now, until all of it is at rest.
    pub(super) fn go_on_moving(&self) {
        for part in self.go_on_to(Instant::now()) {
            // SAFETY: the window belongs to this thread.
            let _ = unsafe { InvalidateRect(Some(self.window), Some(&to_win(part)), false) };
        }
    }

    /// Goes on to another moment, and returns the parts of the window that look
    /// different then.
    fn go_on_to(&self, now: Instant) -> Vec<Rect> {
        let mut parts = self.moving();
        let line = self.moves.line.get().map(|_| self.line().0);
        self.move_on(now);
        parts.extend(line.into_iter().flat_map(|before| [before, self.line().0]));
        parts
    }

    /// The parts of the window in which something moves, but for the line around
    /// what has the keyboard.
    fn moving(&self) -> Vec<Rect> {
        let controls = self.controls.borrow();
        let tabs = controls.iter().find(|control| matches!(control.kind, Kind::Tabs));
        let tabs = tabs.filter(|_| self.moves.tab.get().is_some());
        let field = self.moves.refused.get().and_then(|refused| controls.get(refused.control));
        let ticked = self.moves.ticked.get().and_then(|ticked| controls.get(ticked.control));
        // A field shakes to both sides of its place.
        let around = |control: &Control| control.area.inset(-self.scale(8));

        let pages = self.moves.page.get().map(|_| Rect {
            left: 0,
            top: self.scale(TITLE),
            right: self.scale(SIDEBAR),
            bottom: self.size().1,
        });

        tabs.into_iter().chain(field).chain(ticked).map(around).chain(pages).collect()
    }

    /// Another moment is on the screen from now on, with a timer for the next
    /// one.
    fn move_on(&self, now: Instant) {
        self.moves.now.set(now);

        // SAFETY: the window belongs to this thread.
        unsafe {
            if let Some(wait) = self.moves.wait() {
                SetTimer(Some(self.window), MOVING, wait, None);
            } else {
                self.moves.stop();
                let _ = KillTimer(Some(self.window), MOVING);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use glide_core::motion::{LINE_MS, Tick, check, follow, refusal, slide};
    use glide_core::settings::Settings;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VIRTUAL_KEY, VK_A, VK_CONTROL, VK_DOWN, VK_RETURN, VK_SPACE, VK_TAB,
    };
    use windows::Win32::UI::WindowsAndMessaging::{KillTimer, MSG, WM_KEYDOWN};

    use super::super::controls::Kind;
    use super::super::keyboard::tests::{CONTROL, PLAIN, SHIFT};
    use super::super::keyboard::{Focus, takes};
    use super::super::pages::{PAGES, Page};
    use super::super::tests::{draw, draw_page, larger, open, pixels, rescale};
    use super::*;
    use crate::theme::MAY_MOVE;

    /// Lets time pass, and then the timer go off.
    fn wait(options: &Options, milliseconds: u64) {
        options.move_on(options.moves.now.get() + Duration::from_millis(milliseconds));
        draw(options);
    }

    /// Whether the window is to be woken for another picture. It is not after
    /// this question.
    fn is_moving(options: &Options) -> bool {
        // SAFETY: the window belongs to this thread.
        unsafe { KillTimer(Some(options.window), MOVING) }.is_ok()
    }

    /// The first control of a kind.
    fn number(options: &Options, is_it: fn(&Kind) -> bool) -> usize {
        options.controls().iter().position(|control| is_it(&control.kind)).unwrap()
    }

    fn press(options: &Options, key: VIRTUAL_KEY) {
        send(options, key, LPARAM(1));
    }

    fn send(options: &Options, key: VIRTUAL_KEY, lparam: LPARAM) {
        let wparam = WPARAM(key.0.into());
        let message = MSG {
            hwnd: options.window,
            message: WM_KEYDOWN,
            wParam: wparam,
            lParam: lparam,
            ..MSG::default()
        };

        if !takes(&message) {
            options.handle(WM_KEYDOWN, wparam, lparam);
        }

        draw(options);
    }

    #[test]
    fn the_marker_slides_to_another_page() {
        let options = open(Settings::default(), 96);
        let place = |page| options.page_area(page).top;
        let marker = || options.page_marker().top;
        draw_page(&options, Page::General);
        assert_eq!(marker(), place(0));
        assert!(!is_moving(&options));

        // The page itself changes at once.
        options.go_to(5);
        assert!(options.page.get() == PAGES[5].0);
        assert_eq!(marker(), place(0));
        wait(&options, 60);
        let here = marker();
        assert_eq!(here, slide(place(0), place(5), 60));
        assert!(place(0) < here && here < place(5));
        assert!(is_moving(&options));

        // To another one it goes from where it is.
        options.go_to(1);
        assert_eq!(marker(), here);
        wait(&options, 100);
        assert_eq!(marker(), slide(here, place(1), 100));

        // The page that is open already is no reason to begin again.
        options.go_to(1);
        wait(&options, 50);
        assert_eq!(marker(), slide(here, place(1), 150));
        assert!(is_moving(&options));
        wait(&options, 100);
        assert_eq!(marker(), place(1));
        assert!(!is_moving(&options));
        options.go_to(1);
        assert!(!is_moving(&options));
        options.close();
    }

    #[test]
    fn the_marker_slides_to_another_tab() {
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::Window);
        let tabs = number(&options, |kind| matches!(kind, Kind::Tabs));
        let click = |tab| options.click(tabs, &options.controls()[tabs], Some(tab));
        let strip = options.controls()[tabs].area;
        let place = |tab| options.tab_area(strip, tab).left;
        let marker = || options.tab_marker(strip, options.draft.borrow().tab).left;
        assert_eq!(marker(), place(Mode::Launcher));

        click(2);
        assert_eq!(marker(), place(Mode::Launcher));
        wait(&options, 60);
        let here = marker();
        assert_eq!(here, slide(place(Mode::Launcher), place(Mode::Dialog), 60));
        assert!(place(Mode::Launcher) < here && here < place(Mode::Dialog));
        click(1);
        assert_eq!(marker(), here);
        wait(&options, 60);
        assert_eq!(marker(), slide(here, place(Mode::Explorer), 60));
        wait(&options, 190);
        assert_eq!(marker(), place(Mode::Explorer));
        assert!(!is_moving(&options));

        // On a page that was opened just now, only the marker of the pages
        // moves.
        click(0);
        options.go_to(0);
        options.go_to(2);
        assert_eq!(marker(), place(Mode::Launcher));
        assert!(is_moving(&options));
        options.close();
    }

    /// Where a line is that left `from` for `to` some time ago.
    fn between(from: Line, to: Line, elapsed: u32) -> Line {
        let at = |from, to| follow(from, to, elapsed);
        let area = Rect {
            left: at(from.0.left, to.0.left),
            top: at(from.0.top, to.0.top),
            right: at(from.0.right, to.0.right),
            bottom: at(from.0.bottom, to.0.bottom),
        };
        (area, at(from.1, to.1))
    }

    #[test]
    fn the_line_slides_to_another_control() {
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::General);

        // On the first key it is simply there.
        press(&options, VK_TAB);
        let first = options.focus_place();
        assert_eq!(options.line(), first);
        assert!(!is_moving(&options));

        press(&options, VK_TAB);
        let second = options.focus_place();
        assert!(second != first);
        assert_eq!(options.line(), first);
        wait(&options, 40);
        let here = options.line();
        assert_eq!(here, between(first, second, 40));
        assert!(here != first && here != second);
        assert!(is_moving(&options));

        // It turns back from where it is.
        options.on_key(VK_TAB, SHIFT, false);
        assert_eq!(options.focus_place(), first);
        assert_eq!(options.line(), here);
        wait(&options, 50);
        assert_eq!(options.line(), between(here, first, 50));
        wait(&options, 100);
        assert_eq!(options.line(), first);
        assert!(!is_moving(&options));

        // Around the end, from the buttons to the pages.
        options.on_key(VK_TAB, SHIFT, false);
        wait(&options, LINE_MS.into());
        options.on_key(VK_TAB, SHIFT, false);
        let last = options.focus_place();
        assert!(matches!(options.focus.get(), Focus::Footer(_)));
        wait(&options, LINE_MS.into());
        press(&options, VK_TAB);
        assert!(options.focus.get() == Focus::Pages);
        assert_eq!(options.line(), last);
        options.close();
    }

    #[test]
    fn the_line_goes_with_the_marker_of_the_pages() {
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::General);
        press(&options, VK_DOWN);
        press(&options, VK_DOWN);
        wait(&options, 60);
        assert_eq!(options.line().0, options.page_marker());
        assert!(options.page_marker() != options.page_area(2));

        // It is still on the way there when the marker moves on.
        press(&options, VK_TAB);
        wait(&options, 300);
        options.on_key(VK_TAB, SHIFT, false);
        wait(&options, 40);
        let here = options.line();
        press(&options, VK_DOWN);
        assert_eq!(options.line(), here);
        wait(&options, 300);
        assert_eq!(options.line().0, options.page_area(3));
        options.close();
    }

    #[test]
    fn the_line_is_simply_there_after_a_click_and_on_another_page() {
        let options = open(Settings::default(), 96);
        let is_there = || options.line() == options.focus_place() && !options.line_is_on_its_way();
        let on_the_way = || {
            draw_page(&options, Page::General);
            press(&options, VK_TAB);
            press(&options, VK_TAB);
            wait(&options, 40);
            assert!(!is_there());
        };

        on_the_way();
        options.on_press((0, 0));
        assert!(is_there());
        press(&options, VK_TAB);
        assert!(is_there());

        on_the_way();
        options.on_key(VK_TAB, CONTROL, false);
        assert!(options.page.get() == PAGES[1].0 && options.focus.get() != Focus::Pages);
        assert!(is_there());
        options.close();
    }

    /// Its own frame looks like the line, and there are never two of them.
    #[test]
    fn a_text_box_has_its_frame_when_the_line_arrives() {
        let options = open(Settings::default(), 96);
        let (width, height) = options.size();
        let ink = options.theme().palette.ink;
        draw_page(&options, Page::Priorities);
        let number = number(&options, |kind| matches!(kind, Kind::TextBox { .. }));
        let area = options.controls()[number].area;

        let has_frame = || {
            let picture = pixels(&options, &[Rect::at(0, 0, width, height)]);
            let at = (area.top + 1) * width + (area.left + area.right) / 2;
            picture[at as usize] & 0xFF_FFFF == ink
        };

        options.shows_focus.set(true);
        press(&options, VK_TAB);
        assert!(options.focus.get() == Focus::Control(number));
        assert!(!has_frame());
        wait(&options, 20);
        assert!(!has_frame());
        wait(&options, 130);
        assert!(has_frame());

        // The line comes out of the frame.
        press(&options, VK_TAB);
        assert_eq!(options.line().0, area);
        wait(&options, 20);
        assert!(!has_frame());

        // A click gives it to the box at once.
        options.on_key(VK_TAB, SHIFT, false);
        options.on_press((0, 0));
        options.focus.set(Focus::Control(number));
        options.pass_focus();
        assert!(has_frame());
        options.close();
    }

    #[test]
    fn a_box_fills_and_turns_back() {
        let options = open(Settings::default(), 96);
        let (width, height) = options.size();
        let picture = || pixels(&options, &[Rect::at(0, 0, width, height)]);
        draw_page(&options, Page::General);
        let is_check = |&number: &usize| matches!(options.controls()[number].kind, Kind::Check(..));
        let checks: Vec<_> = (0..options.controls().len()).filter(is_check).collect();
        let (one, other) = (checks[0], checks[1]);
        let click = |number: usize| options.click(number, &options.controls()[number], None);
        let is_on = |number: usize| match options.controls()[number].kind {
            Kind::Check(_, switch) => *switch(&mut options.draft.borrow_mut()),
            _ => unreachable!(),
        };
        let tick = |number| options.tick(number, is_on(number));

        if is_on(one) {
            click(one);
            wait(&options, 400);
        }

        let clear = picture();
        click(one);
        assert!(is_on(one));
        assert!(picture() == clear);
        wait(&options, 60);
        let here = tick(one);
        assert_eq!(here, check(Tick::at_rest(false), true, 60));
        let halfway = picture();
        assert!(is_moving(&options));

        // Clicked again, it goes back from where it is.
        click(one);
        assert!(!is_on(one));
        assert_eq!(tick(one), here);
        assert!(picture() == halfway);
        wait(&options, 150);
        assert!(picture() == clear);
        assert!(!is_moving(&options));

        click(one);
        wait(&options, 340);
        assert!(is_moving(&options));
        wait(&options, 10);
        assert_eq!(tick(one), Tick::at_rest(true));
        assert!(!is_moving(&options));
        let full = picture();
        assert!(full != clear && full != halfway);

        // Another box puts the first at its end.
        click(one);
        wait(&options, 20);
        click(other);
        assert_eq!(tick(one), Tick::at_rest(is_on(one)));
        assert_eq!(tick(other), Tick::at_rest(!is_on(other)));

        // So does making the page anew.
        options.build();
        assert_eq!(tick(other), Tick::at_rest(is_on(other)));
        options.close();
    }

    /// Its places are others then.
    #[test]
    fn a_change_of_scaling_ends_every_movement() {
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::General);
        options.go_to(4);
        press(&options, VK_TAB);
        press(&options, VK_TAB);
        assert!(options.line_is_on_its_way());
        rescale(&options, larger(), None);
        assert_eq!(options.page_marker(), options.page_area(4));
        assert_eq!(options.line(), options.focus_place());
        options.close();
    }

    /// Moves on until all is at rest, with all that changes in `area`. It must
    /// look as if all of the window were drawn for every picture. Returns how
    /// many of them there were.
    fn watch(options: &Options, area: Rect) -> usize {
        let (width, height) = options.size();
        let whole = [Rect::at(0, 0, width, height)];
        let inside = |part: &Rect| {
            part.left >= area.left
                && part.top >= area.top
                && part.right <= area.right
                && part.bottom <= area.bottom
        };
        let (mut before, mut pictures) = (pixels(options, &whole), 0);

        while let Some(wait) = options.moves.wait() {
            let parts =
                options.go_on_to(options.moves.now.get() + Duration::from_millis(wait.max(40).into()));
            assert!(!parts.is_empty() && parts.iter().all(inside), "{parts:?}");
            let now = pixels(options, &parts);
            let (page, focus) = (options.page.get(), options.focus.get());
            assert!(now == pixels(options, &whole), "{page:?}, {focus:?}: picture {pictures}, {parts:?}");
            pictures += usize::from(now != before);
            before = now;
        }

        assert!(options.moving().is_empty() && !options.line_is_on_its_way());
        pictures
    }

    /// From the pages into each page, and through it.
    #[test]
    fn only_where_the_line_was_and_is_is_drawn_again() {
        let walk = |page, dpi| {
            let options = open(Settings::default(), dpi);
            draw_page(&options, page);
            options.shows_focus.set(true);

            for _ in 0..options.controls().len() {
                let (from, _) = options.focus_place();
                options.on_key(VK_TAB, PLAIN, false);
                let (to, _) = options.focus_place();
                let around = Rect {
                    left: from.left.min(to.left),
                    top: from.top.min(to.top),
                    right: from.right.max(to.right),
                    bottom: from.bottom.max(to.bottom),
                };
                assert!(watch(&options, around) > 2);
            }

            options.close();
        };

        // A window belongs to a thread, so each has its own.
        std::thread::scope(|scope| {
            for pages in PAGES.chunks(3) {
                scope.spawn(move || {
                    for (number, (page, ..)) in pages.iter().enumerate() {
                        walk(*page, [96, 144][number % 2]);
                    }
                });
            }
        });
    }

    #[test]
    fn only_what_moves_is_drawn_again() {
        for dpi in [96, 144] {
            let options = open(Settings::default(), dpi);
            let (width, height) = options.size();
            let watch = |area| watch(&options, area);

            // Boxes are filled and cleared, with the line around them.
            draw_page(&options, Page::General);
            let first = number(&options, |kind| matches!(kind, Kind::Check(..)));
            options.focus.set(Focus::Control(first));
            let area = options.controls()[first].area;

            for is_on in [true, false] {
                options.on_key(VK_SPACE, PLAIN, false);
                assert!(watch(area.inset(-options.scale(10))) > 2, "{is_on}");
            }

            // The keyboard's line goes with the marker.
            draw_page(&options, Page::Window);
            options.shows_focus.set(true);
            options.go_to(6);
            let pages =
                Rect { left: 0, top: options.scale(TITLE), right: options.scale(SIDEBAR), bottom: height };
            assert!(watch(pages) > 3);

            draw_page(&options, Page::Window);
            let tabs = number(&options, |kind| matches!(kind, Kind::Tabs));
            let strip = options.controls()[tabs].area;
            options.click(tabs, &options.controls()[tabs], Some(2));
            assert!(watch(strip.inset(-options.scale(10))) > 3);

            draw_page(&options, Page::Hotkey);
            let field = number(&options, |kind| matches!(kind, Kind::Shortcut { .. }));
            let area = options.controls()[field].area;
            options.refuse(field);
            assert!(watch(area.inset(-options.scale(10))) > 6);

            // Two at the same time.
            options.refuse(field);
            options.slide_page(options.page_area(0));
            assert!(watch(Rect::at(0, 0, width, height)) > 6);
            options.close();
        }
    }

    #[test]
    fn a_refused_combination_marks_its_field() {
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::Hotkey);
        let field = number(&options, |kind| matches!(kind, Kind::Shortcut { .. }));
        let left = || options.field_area(field, &options.controls()[field]).left;
        let place = left();

        options.click(field, &options.controls()[field], None);
        press(&options, VK_CONTROL);
        assert_eq!(options.refusal(field), None);
        press(&options, VK_A);
        assert_eq!(options.recording.get(), Some(field));
        assert_eq!(options.refusal(field), refusal(0, true));
        assert_eq!(options.refusal(field + 1), None);

        // It shakes, and keeps the color for a while.
        for (milliseconds, shift) in [(80, 6), (80, -6), (60, 4), (60, 0), (2700, 0)] {
            wait(&options, milliseconds);
            assert_eq!(left(), place + shift);
            assert_eq!(options.refusal(field).unwrap().color, 1.0);
            assert!(is_moving(&options));
        }

        wait(&options, 100);
        assert!(options.refusal(field).unwrap().color < 1.0);
        wait(&options, 200);
        assert_eq!(options.refusal(field), None);
        assert!(!is_moving(&options));

        // The next key is another try, and so is a click.
        press(&options, VK_A);
        assert!(options.refusal(field).is_some());
        press(&options, VK_CONTROL);
        assert_eq!(options.refusal(field), None);
        press(&options, VK_A);
        assert!(options.refusal(field).is_some());
        options.on_press((0, 0));
        assert_eq!(options.refusal(field), None);
        options.close();
    }

    #[test]
    fn a_shortcut_of_another_program_marks_its_field() {
        let options = open(Settings::default(), 96);
        let refuse = || options.say_how_it_went((Some("It is taken.".to_owned()), Ok(())), true);
        draw_page(&options, Page::Hotkey);
        let field = number(&options, |kind| matches!(kind, Kind::Shortcut { .. }));

        assert!(!refuse());
        assert!(options.refusal(field).is_some());

        // The Enter that pressed Apply may still be down.
        send(&options, VK_RETURN, LPARAM(1 << 30 | 1));
        assert!(options.refusal(field).is_some());
        press(&options, VK_TAB);
        assert_eq!(options.refusal(field), None);
        assert!(!refuse());
        options.build();
        assert_eq!(options.refusal(field), None);

        // Elsewhere only the words at the bottom say so.
        draw_page(&options, Page::Commands);
        assert!(!refuse());
        assert!(options.status.borrow().is_some());
        assert!((0..options.controls().len()).all(|control| options.refusal(control).is_none()));
        options.close();
    }

    #[test]
    fn without_animation_effects_nothing_moves() {
        MAY_MOVE.set(Some(false));
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::General);
        options.go_to(2);
        assert_eq!(options.page_marker(), options.page_area(2));
        let tabs = number(&options, |kind| matches!(kind, Kind::Tabs));
        let strip = options.controls()[tabs].area;
        options.click(tabs, &options.controls()[tabs], Some(1));
        assert_eq!(options.tab_marker(strip, Mode::Explorer), options.tab_area(strip, Mode::Explorer));
        assert!(!is_moving(&options));

        options.shows_focus.set(true);
        press(&options, VK_TAB);
        press(&options, VK_TAB);
        assert_eq!(options.line(), options.focus_place());
        draw_page(&options, Page::General);
        let first = number(&options, |kind| matches!(kind, Kind::Check(..)));
        options.click(first, &options.controls()[first], None);
        let is_on = [true, false].map(|is_on| options.tick(first, is_on));
        assert_eq!(is_on, [true, false].map(Tick::at_rest));
        assert!(!is_moving(&options));

        // The color says it alone, and goes at once.
        draw_page(&options, Page::Hotkey);
        let field = number(&options, |kind| matches!(kind, Kind::Shortcut { .. }));
        options.refuse(field);

        for milliseconds in [0, 100, 2800] {
            wait(&options, milliseconds);
            assert_eq!(options.refusal(field), Some(Refusal { shift: 0.0, color: 1.0 }));
            assert!(is_moving(&options));
        }

        wait(&options, 100);
        assert_eq!(options.refusal(field), None);
        assert!(!is_moving(&options));
        options.close();
    }
}
