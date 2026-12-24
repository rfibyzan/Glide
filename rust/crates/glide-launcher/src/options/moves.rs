//! What moves in the Options window: the markers of the chosen page and of the
//! chosen tab, which slide to another one, and the field of a shortcut that was
//! refused.

use std::cell::Cell;
use std::time::Instant;

use glide_core::motion::{self, Refusal};
use glide_core::placement::Rect;
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::controls::{Control, Kind};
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
    refused: Cell<Option<Refused>>,
}

/// Where a marker was when another place was chosen, and when that was.
type Slide = Cell<Option<(i32, Instant)>>;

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
        let is_sliding =
            |slide: &Slide| slide.get().is_some_and(|(_, since)| self.elapsed(since) < motion::SLIDE_MS);

        if is_sliding(&self.page) || is_sliding(&self.tab) {
            return Some(motion::FRAME_MS);
        }

        let Refused { since, is_moving, .. } = self.refused.get()?;
        let elapsed = self.elapsed(since);
        motion::refusal(elapsed, is_moving).map(|_| motion::refusal_wait(elapsed, is_moving))
    }

    /// Everything is at its place at once.
    pub(super) fn stop(&self) {
        self.page.take();
        self.tab.take();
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
        let parts = self.moving();
        self.move_on(Instant::now());

        for part in parts {
            // SAFETY: the window belongs to this thread.
            let _ = unsafe { InvalidateRect(Some(self.window), Some(&to_win(part)), false) };
        }
    }

    /// The parts of the window in which something moves.
    fn moving(&self) -> Vec<Rect> {
        let controls = self.controls.borrow();
        let tabs = controls.iter().find(|control| matches!(control.kind, Kind::Tabs));
        let tabs = tabs.filter(|_| self.moves.tab.get().is_some());
        let field = self.moves.refused.get().and_then(|refused| controls.get(refused.control));
        // A field shakes to both sides of its place.
        let around = |control: &Control| control.area.inset(-self.scale(8));

        let pages = self.moves.page.get().map(|_| Rect {
            left: 0,
            top: self.scale(TITLE),
            right: self.scale(SIDEBAR),
            bottom: self.size().1,
        });

        tabs.into_iter().chain(field).map(around).chain(pages).collect()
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

    use glide_core::motion::{refusal, slide};
    use glide_core::settings::Settings;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GdiFlush, SelectObject,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_A, VK_CONTROL, VK_RETURN, VK_TAB};
    use windows::Win32::UI::WindowsAndMessaging::{KillTimer, MSG, WM_KEYDOWN};

    use super::super::controls::Kind;
    use super::super::keyboard::takes;
    use super::super::pages::{PAGES, Page};
    use super::super::tests::{draw, draw_page, larger, open, rescale};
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

    /// Its places are others then.
    #[test]
    fn a_change_of_scaling_ends_every_movement() {
        let options = open(Settings::default(), 96);
        draw_page(&options, Page::General);
        options.go_to(4);
        rescale(&options, larger(), None);
        assert_eq!(options.page_marker(), options.page_area(4));
        options.close();
    }

    /// The window after these parts of it were drawn anew.
    fn pixels(options: &Options, parts: &[Rect]) -> Vec<u32> {
        let (width, height) = options.size();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        // SAFETY: the pixels are read before their bitmap goes.
        unsafe {
            let mut pixels = std::ptr::null_mut();
            let dc = CreateCompatibleDC(None);
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0).unwrap();
            SelectObject(dc, bitmap.into());

            for &part in parts {
                options.draw_part(dc, part);
            }

            let _ = GdiFlush();
            let answer = std::slice::from_raw_parts(pixels.cast::<u32>(), (width * height) as usize).to_vec();
            let _ = DeleteDC(dc);
            let _ = DeleteObject(bitmap.into());
            answer
        }
    }

    /// It looks as if all of the window were drawn for every picture.
    #[test]
    fn only_what_moves_is_drawn_again() {
        for dpi in [96, 144] {
            let options = open(Settings::default(), dpi);
            let (width, height) = options.size();
            let whole = [Rect::at(0, 0, width, height)];
            let inside = |area: Rect, part: Rect| {
                part.left >= area.left
                    && part.top >= area.top
                    && part.right <= area.right
                    && part.bottom <= area.bottom
            };

            // Moves on until all is at rest, with all of it in `area`.
            let watch = |area: Rect| {
                pixels(&options, &whole);
                let mut pictures = 0;

                while let Some(wait) = options.moves.wait() {
                    let parts = options.moving();
                    assert!(!parts.is_empty() && parts.iter().all(|&part| inside(area, part)), "{parts:?}");
                    let before = pixels(&options, &[]);
                    options.move_on(options.moves.now.get() + Duration::from_millis(wait.max(40).into()));
                    let now = pixels(&options, &parts);
                    assert!(now == pixels(&options, &whole), "picture {pictures} at {dpi}");
                    pictures += usize::from(now != before);
                }

                assert!(options.moving().is_empty());
                pictures
            };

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
            assert!(watch(whole[0]) > 6);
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
