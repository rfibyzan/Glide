//! The picture on the Window page: where the window is on it, and what
//! dragging it does to the settings. The window is placed with the arithmetic
//! of the real ones, in pixels at 100% scaling, and then shrunk to fit.

use findr_core::placement::{self, Rect};
use findr_core::settings::{
    DEFAULT_LAUNCHER_WIDTH, FEWEST_ROWS, Layout, MAX_WIDTH, MIN_BAR_WIDTH, MIN_LAUNCHER_WIDTH, MOST_ROWS,
    Placement, Settings,
};

use crate::gdi;
use crate::layout::Mode;

/// An Explorer window and a dialog, as big as they are drawn.
const EXPLORER: Rect = Rect { left: 0, top: 0, right: 1100, bottom: 700 };
const DIALOG: Rect = Rect { left: 0, top: 0, right: 860, bottom: 520 };

const BAR_HEADER: i32 = 38;
const BAR_ROW: i32 = 30;
/// A bar without its rows.
const BAR_FIXED: i32 = BAR_HEADER + 9;
/// Between a dialog and the bar under it.
const GAP: i32 = 2;

/// What the pointer has hold of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Grip {
    Move,
    Left,
    Right,
    Rows,
}

#[derive(Clone, Copy)]
pub(crate) struct Drag {
    pub(crate) grip: Grip,
    /// Where in the window it was taken.
    at: (i32, i32),
}

/// The buttons under the picture that move the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Side {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

impl Side {
    /// The shares of the room it asks for, across and down.
    fn shares(self) -> (Option<f64>, Option<f64>) {
        match self {
            Self::Left => (Some(0.0), None),
            Self::Center => (Some(0.5), None),
            Self::Right => (Some(1.0), None),
            Self::Top => (None, Some(0.0)),
            Self::Middle => (None, Some(0.5)),
            Self::Bottom => (None, Some(1.0)),
        }
    }
}

/// The picture on the page: which window, where, and on what screen.
#[derive(Clone, Copy)]
pub(crate) struct Preview {
    pub(crate) mode: Mode,
    pub(crate) frame: Rect,
    pub(crate) dpi: i32,
    /// The screen without the taskbar.
    pub(crate) work: Rect,
}

/// A window at its tallest, with what is around it.
pub(crate) struct Scene {
    /// Everything that is drawn.
    pub(crate) area: Rect,
    /// The screen, the Explorer window or the dialog.
    pub(crate) owner: Rect,
    /// The part of it that shares are taken of.
    pub(crate) room: Rect,
    pub(crate) window: Rect,
    pub(crate) is_input_at_bottom: bool,
    /// Under a dialog, where there is no up and down.
    pub(crate) is_below: bool,
    /// Placed by the user in the middle of the room, across and down.
    pub(crate) is_centered: (bool, bool),
    pub(crate) header: i32,
    pub(crate) row_height: i32,
    pub(crate) rows: i32,
    /// The height without the rows.
    fixed: i32,
}

/// A scene shrunk to fit the picture.
pub(crate) struct View {
    pub(crate) scene: Scene,
    pub(crate) scale: f64,
    origin: (f64, f64),
}

impl View {
    pub(crate) fn x(&self, x: f64) -> i32 {
        (self.origin.0 + x * self.scale).round_ties_even() as i32
    }

    pub(crate) fn y(&self, y: f64) -> i32 {
        (self.origin.1 + y * self.scale).round_ties_even() as i32
    }

    pub(crate) fn map(&self, area: Rect) -> Rect {
        Rect {
            left: self.x(area.left.into()),
            top: self.y(area.top.into()),
            right: self.x(area.right.into()),
            bottom: self.y(area.bottom.into()),
        }
    }

    fn back(&self, (x, y): (i32, i32)) -> (f64, f64) {
        ((f64::from(x) - self.origin.0) / self.scale, (f64::from(y) - self.origin.1) / self.scale)
    }
}

impl Preview {
    pub(crate) fn view(&self, settings: &Settings) -> View {
        let scene = self.scene(settings);
        let room = self.frame.inset(gdi::scale(14, self.dpi));
        let (width, height) = (f64::from(scene.area.width()), f64::from(scene.area.height()));
        let scale = (f64::from(room.width()) / width).min(f64::from(room.height()) / height);
        let start =
            |start: i32, space: i32, size: f64| f64::from(start) + (f64::from(space) - size * scale) / 2.0;
        let origin = (
            start(self.frame.left, self.frame.width(), width),
            start(self.frame.top, self.frame.height(), height),
        );
        View { scene, scale, origin }
    }

    fn scene(&self, settings: &Settings) -> Scene {
        let spot = spot(&settings.layout, self.mode);
        let limited = |rows: i32| if spot.rows > 0 { rows.min(spot.rows) } else { rows };
        let width = |own: i32, most: i32| (if spot.width > 0 { spot.width } else { own }).min(most);

        let is_middle = |share: f64| spot.custom && (share - 0.5).abs() < 1e-6;
        let is_centered = (is_middle(spot.x), is_middle(spot.y));

        if self.mode == Mode::Launcher {
            let (header, row_height) = (54, 50);
            let fixed = header + 12 + 1 + 34;
            let wanted = settings.max_results.clamp(1, MOST_ROWS);
            let rows = placement::fit_rows(self.work.height(), fixed, row_height, 1, wanted);
            let width = width(DEFAULT_LAUNCHER_WIDTH, self.work.width() - 40);
            return Scene {
                area: self.work,
                owner: self.work,
                room: self.work,
                window: placement::launcher(self.work, spot, width, fixed + rows * row_height),
                is_input_at_bottom: false,
                is_below: false,
                is_centered,
                header,
                row_height,
                rows,
                fixed,
            };
        }

        let is_dialog = self.mode == Mode::Dialog;
        let is_below = is_dialog && !spot.inside;
        let owner = if is_dialog { DIALOG } else { EXPLORER };
        let mut area = owner;

        // With room for a full bar under the dialog, so that the picture does
        // not jump when the bar goes inside.
        if is_dialog {
            area.bottom += GAP + BAR_FIXED + MOST_ROWS * BAR_ROW;
        }

        let (room, rows, window);

        if is_below {
            room = owner;
            rows = limited(MOST_ROWS);
            let width = width(480, room.width());
            window = placement::below(owner, spot, width, BAR_FIXED + rows * BAR_ROW, GAP);
        } else {
            // A dialog has its name box and buttons along the bottom.
            let (bottom, own_width) = if is_dialog { (88, 344) } else { (32, 440) };
            room = Rect {
                left: owner.left + 14,
                top: owner.top + 130,
                right: owner.right - 14,
                bottom: owner.bottom - bottom,
            };
            let fitting = placement::fit_rows(room.height(), BAR_FIXED, BAR_ROW, FEWEST_ROWS, MOST_ROWS);
            rows = limited(fitting);
            let width = width(own_width, room.width());
            window = placement::inside(room, spot, width, BAR_FIXED + rows * BAR_ROW);
        }

        Scene {
            area,
            owner,
            room,
            window,
            is_input_at_bottom: !is_below && placement::input_at_bottom(spot),
            is_below,
            is_centered: (is_centered.0, is_centered.1 && !is_below),
            header: BAR_HEADER,
            row_height: BAR_ROW,
            rows,
            fixed: BAR_FIXED,
        }
    }

    pub(crate) fn grip_at(&self, settings: &Settings, (x, y): (i32, i32)) -> Option<Grip> {
        let view = self.view(settings);
        let window = view.map(view.scene.window);
        let reach = gdi::scale(5, self.dpi);
        let is_near = |a: i32, b: i32| (a - b).abs() <= reach;
        let is_across = (window.left - reach..=window.right + reach).contains(&x);
        let is_along = (window.top - reach..=window.bottom + reach).contains(&y);
        let last_row = if view.scene.is_input_at_bottom { window.top } else { window.bottom };

        if is_across && is_near(y, last_row) {
            Some(Grip::Rows)
        } else if is_along && is_near(x, window.left) {
            Some(Grip::Left)
        } else if is_along && is_near(x, window.right) {
            Some(Grip::Right)
        } else {
            window.contains((x, y)).then_some(Grip::Move)
        }
    }

    pub(crate) fn press(&self, settings: &Settings, at: (i32, i32)) -> Option<Drag> {
        let grip = self.grip_at(settings, at)?;
        let view = self.view(settings);
        let window = view.map(view.scene.window);
        Some(Drag { grip, at: (at.0 - window.left, at.1 - window.top) })
    }

    pub(crate) fn drag(&self, settings: &mut Settings, drag: Drag, at: (i32, i32)) {
        match drag.grip {
            Grip::Move => self.move_to(settings, drag, at),
            Grip::Left | Grip::Right => self.resize(settings, drag.grip == Grip::Right, at),
            Grip::Rows => {
                let view = self.view(settings);
                let (scene, y) = (&view.scene, view.back(at).1);
                let list = if scene.is_input_at_bottom {
                    f64::from(scene.window.bottom) - y
                } else {
                    y - f64::from(scene.window.top)
                };
                let rows = (list - f64::from(scene.fixed)) / f64::from(scene.row_height);
                self.set_rows(settings, rows.round_ties_even() as i32);
            }
        }
    }

    fn set_rows(&self, settings: &mut Settings, rows: i32) {
        if self.mode == Mode::Launcher {
            settings.max_results = rows.clamp(1, MOST_ROWS);
        } else {
            spot_mut(&mut settings.layout, self.mode).rows = rows.clamp(FEWEST_ROWS, MOST_ROWS);
        }
    }

    /// Adds rows with the keyboard, or takes some away.
    pub(crate) fn add_rows(&self, settings: &mut Settings, by: i32) {
        let shown = self.scene(settings).rows;
        let wanted = match self.mode {
            Mode::Launcher => settings.max_results,
            _ => spot(&settings.layout, self.mode).rows,
        };
        // Where they do not all fit, there are fewer than were asked for.
        self.set_rows(settings, if by > 0 { shown.max(wanted) } else { shown } + by);
    }

    /// Moves the window with the keyboard, as far as the edges.
    pub(crate) fn nudge(&self, settings: &mut Settings, x: i32, y: i32) {
        let Scene { room, window, is_below, .. } = self.scene(settings);

        // Under a dialog there is no up and down.
        if is_below && x == 0 {
            return;
        }

        let moved = Rect::at(window.left + x, window.top + y, window.width(), window.height());
        let (x, y) = placement::capture(room, moved);
        let spot = spot_mut(&mut settings.layout, self.mode);
        spot.custom = true;
        spot.x = x;

        if !is_below {
            spot.y = y;
        }
    }

    /// Makes the window wider with the keyboard, by tens of pixels. The side
    /// that is nearer to an edge stays where it is.
    pub(crate) fn widen_by(&self, settings: &mut Settings, steps: i32) {
        let is_right = self.shares(settings).0 <= 0.5;
        let width = self.scene(settings).window.width() + 10 * steps;
        self.widen(settings, is_right, width.into());
    }

    fn move_to(&self, settings: &mut Settings, drag: Drag, at: (i32, i32)) {
        let mut view = self.view(settings);

        // Past the lower edge of the dialog the bar goes under it. A few pixels
        // of play keep a pointer that rests on the edge from flipping it.
        if self.mode == Mode::Dialog {
            let play = f64::from(gdi::scale(8, self.dpi)) / view.scale;
            let is_inside = settings.layout.dialog_bar.inside;
            let edge = f64::from(DIALOG.bottom) + if is_inside { play } else { -play };
            let goes_inside = view.back(at).1 <= edge;

            if goes_inside != is_inside {
                settings.layout.dialog_bar.inside = goes_inside;
                view = self.view(settings);
            }
        }

        let Scene { room, window, is_below, .. } = view.scene;
        let (left, top) = view.back((at.0 - drag.at.0, at.1 - drag.at.1));
        let (left, top) = (left.round_ties_even() as i32, top.round_ties_even() as i32);
        let (x, y) = placement::capture(room, Rect::at(left, top, window.width(), window.height()));
        let spot = spot_mut(&mut settings.layout, self.mode);
        spot.custom = true;
        spot.x = self.snap(x, room.width() - window.width(), view.scale);

        if !is_below {
            spot.y = self.snap(y, room.height() - window.height(), view.scale);
        }
    }

    /// Pulls a share onto an edge or the middle when it is a few pixels away.
    fn snap(&self, share: f64, space: i32, scale: f64) -> f64 {
        let pixels = (f64::from(space.abs()) * scale).max(0.0001);
        let reach = f64::from(gdi::scale(6, self.dpi)) / pixels;
        [0.0, 0.5, 1.0].into_iter().find(|target| (share - target).abs() <= reach).unwrap_or(share)
    }

    fn grows_both_ways(&self, settings: &Settings) -> bool {
        let spot = spot(&settings.layout, self.mode);
        if spot.custom { (spot.x - 0.5).abs() < 1e-9 } else { self.mode == Mode::Launcher }
    }

    /// The side follows the pointer.
    fn resize(&self, settings: &mut Settings, is_right: bool, at: (i32, i32)) {
        let view = self.view(settings);
        let window = view.scene.window;
        let x = view.back(at).0;

        let wanted = if self.grows_both_ways(settings) {
            2.0 * (x - (f64::from(window.left) + f64::from(window.width()) / 2.0)).abs()
        } else if is_right {
            x - f64::from(window.left)
        } else {
            f64::from(window.right) - x
        };
        self.widen(settings, is_right, wanted);
    }

    /// Gives the window about this width. One in the middle grows both ways and
    /// stays there; otherwise the other side stays where it is.
    fn widen(&self, settings: &mut Settings, is_right: bool, wanted: f64) {
        let is_centered = self.grows_both_ways(settings);
        let Scene { area, room, window, is_below, .. } = self.scene(settings);
        let spot = spot_mut(&mut settings.layout, self.mode);

        let (least, mut most) = if self.mode == Mode::Launcher {
            (MIN_LAUNCHER_WIDTH, MAX_WIDTH.min(area.width() - 40))
        } else {
            (MIN_BAR_WIDTH, MAX_WIDTH.min(room.width()))
        };

        if !is_centered {
            most = most.min(if is_right { room.right - window.left } else { window.right - room.left });
        }

        let width =
            ((wanted / 10.0).round_ties_even() as i32).saturating_mul(10).clamp(least, most.max(least));
        spot.width = width;

        if is_centered {
            return;
        }

        let left = if is_right { window.left } else { window.right - width };
        let (x, y) = placement::capture(room, Rect::at(left, window.top, width, window.height()));

        // Findr's own spot becomes one of the user's, at the same height.
        if !spot.custom && !is_below {
            spot.y = y;
        }

        spot.custom = true;
        spot.x = x;
    }

    /// Where the window is, as shares of its room.
    fn shares(&self, settings: &Settings) -> (f64, Option<f64>) {
        let scene = self.scene(settings);
        let (x, y) = placement::capture(scene.room, scene.window);
        (x, (!scene.is_below).then_some(y))
    }

    /// Where the window is and how big, for those who do not see it.
    pub(crate) fn in_words(&self, settings: &Settings) -> String {
        let percent = |share: f64| (share * 100.0).round_ties_even() as i32;
        let (x, y) = self.shares(settings);
        let down = y.map_or("under the dialog".to_owned(), |y| format!("{}% down", percent(y)));
        let size = describe(settings, self.mode).replace("  ·  ", ", ").to_lowercase();
        format!("{}% across, {down}, {size}", percent(x))
    }

    pub(crate) fn is_at(&self, settings: &Settings, side: Side) -> bool {
        let (x, y) = self.shares(settings);
        let is_met = |wanted: Option<f64>, share: Option<f64>| {
            wanted.is_none_or(|wanted| share.is_some_and(|share| (share - wanted).abs() < 0.002))
        };
        let wanted = side.shares();
        is_met(wanted.0, Some(x)) && is_met(wanted.1, y)
    }

    pub(crate) fn align(&self, settings: &mut Settings, side: Side) {
        let wanted = side.shares();

        // Up and down only mean something inside the dialog.
        if wanted.1.is_some() && self.mode == Mode::Dialog {
            settings.layout.dialog_bar.inside = true;
        }

        let (x, y) = self.shares(settings);
        let spot = spot_mut(&mut settings.layout, self.mode);
        spot.custom = true;
        spot.x = wanted.0.unwrap_or(x);
        spot.y = wanted.1.or(y).unwrap_or(spot.y);
    }
}

fn spot(layout: &Layout, mode: Mode) -> &Placement {
    match mode {
        Mode::Launcher => &layout.launcher,
        Mode::Explorer => &layout.explorer_bar,
        Mode::Dialog => &layout.dialog_bar,
    }
}

fn spot_mut(layout: &mut Layout, mode: Mode) -> &mut Placement {
    match mode {
        Mode::Launcher => &mut layout.launcher,
        Mode::Explorer => &mut layout.explorer_bar,
        Mode::Dialog => &mut layout.dialog_bar,
    }
}

/// Back to Findr's own place and size.
pub(crate) fn reset(settings: &mut Settings, mode: Mode) {
    *spot_mut(&mut settings.layout, mode) = Placement::default();

    if mode == Mode::Launcher {
        settings.max_results = MOST_ROWS;
    }
}

/// Opens the window where the user last moved it to.
pub(crate) fn use_move(settings: &mut Settings, mode: Mode, to: &Placement) {
    let spot = spot_mut(&mut settings.layout, mode);
    spot.custom = true;
    (spot.x, spot.y) = (to.x, to.y);

    if mode == Mode::Dialog {
        spot.inside = to.inside;
    }
}

/// The size in words.
pub(crate) fn describe(settings: &Settings, mode: Mode) -> String {
    let spot = spot(&settings.layout, mode);
    let width = if spot.width > 0 { format!("Width {} px", spot.width) } else { "Width auto".to_owned() };
    let rows = match mode {
        Mode::Launcher => settings.max_results.clamp(1, MOST_ROWS),
        _ => spot.rows,
    };
    let rows = if rows > 0 { format!("{rows} rows") } else { "rows auto".to_owned() };
    format!("{width}  ·  {rows}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(mode: Mode) -> (Preview, Settings) {
        let frame = Rect::at(224, 150, 548, 250);
        (Preview { mode, frame, dpi: 96, work: Rect::at(0, 0, 1920, 1040) }, Settings::default())
    }

    /// The window in the picture, and its middle.
    fn window(preview: &Preview, settings: &Settings) -> (Rect, (i32, i32)) {
        let view = preview.view(settings);
        let window = view.map(view.scene.window);
        (window, ((window.left + window.right) / 2, (window.top + window.bottom) / 2))
    }

    fn pull(preview: &Preview, settings: &mut Settings, from: (i32, i32), to: (i32, i32)) {
        let drag = preview.press(settings, from).expect("nothing to take hold of");
        preview.drag(settings, drag, to);
    }

    #[test]
    fn the_edges_resize_and_the_middle_moves() {
        for mode in [Mode::Launcher, Mode::Explorer, Mode::Dialog] {
            let (preview, settings) = preview(mode);
            let (area, middle) = window(&preview, &settings);
            let is_up = preview.view(&settings).scene.is_input_at_bottom;
            let last_row = if is_up { area.top } else { area.bottom };

            assert_eq!(preview.grip_at(&settings, middle), Some(Grip::Move));
            assert_eq!(preview.grip_at(&settings, (area.left - 3, middle.1)), Some(Grip::Left));
            assert_eq!(preview.grip_at(&settings, (area.right + 3, middle.1)), Some(Grip::Right));
            assert_eq!(preview.grip_at(&settings, (middle.0, last_row)), Some(Grip::Rows));
            assert_eq!(preview.grip_at(&settings, (area.left - 9, middle.1)), None);
        }
    }

    #[test]
    fn a_moved_window_snaps_to_the_middle_and_the_edges() {
        let (preview, mut settings) = preview(Mode::Launcher);
        let (_, middle) = window(&preview, &settings);

        pull(&preview, &mut settings, middle, (middle.0 + 4, middle.1));
        assert_eq!(settings.layout.launcher.x, 0.5);
        assert!(settings.layout.launcher.custom);

        let (_, middle) = window(&preview, &settings);
        pull(&preview, &mut settings, middle, (middle.0 + 40, middle.1));
        assert!((0.55..0.95).contains(&settings.layout.launcher.x));

        let (_, middle) = window(&preview, &settings);
        pull(&preview, &mut settings, middle, (-500, 5000));
        assert_eq!((settings.layout.launcher.x, settings.layout.launcher.y), (0.0, 1.0));
    }

    #[test]
    fn a_bar_goes_into_a_dialog_and_out_again() {
        let (preview, mut settings) = preview(Mode::Dialog);
        let view = preview.view(&settings);
        let inside = (view.x(400.0), view.y(300.0));
        let below = (view.x(400.0), view.y(700.0));
        let edge = (view.x(400.0), view.y(520.0));

        let (_, middle) = window(&preview, &settings);
        pull(&preview, &mut settings, middle, inside);
        assert!(settings.layout.dialog_bar.inside);

        // Resting on the edge changes nothing, from either side.
        let (_, middle) = window(&preview, &settings);
        pull(&preview, &mut settings, middle, edge);
        assert!(settings.layout.dialog_bar.inside);

        let (_, middle) = window(&preview, &settings);
        pull(&preview, &mut settings, middle, below);
        assert!(!settings.layout.dialog_bar.inside);
        let (_, middle) = window(&preview, &settings);
        pull(&preview, &mut settings, middle, edge);
        assert!(!settings.layout.dialog_bar.inside);
    }

    #[test]
    fn a_window_in_the_middle_grows_both_ways() {
        let (preview, mut settings) = preview(Mode::Launcher);
        let (area, middle) = window(&preview, &settings);
        pull(&preview, &mut settings, (area.right, middle.1), (area.right + 10, middle.1));

        let spot = &settings.layout.launcher;
        assert!(spot.width > DEFAULT_LAUNCHER_WIDTH && spot.width % 10 == 0 && !spot.custom);
        assert_eq!(window(&preview, &settings).1.0, middle.0);
    }

    #[test]
    fn the_other_side_of_a_bar_stays_where_it_is() {
        let (preview, mut settings) = preview(Mode::Explorer);
        let (before, middle) = window(&preview, &settings);
        pull(&preview, &mut settings, (before.left, middle.1), (before.left - 40, middle.1));
        let (after, _) = window(&preview, &settings);

        assert!(after.left < before.left - 30);
        assert_eq!((after.right, after.bottom), (before.right, before.bottom));
        assert!(settings.layout.explorer_bar.custom);
    }

    /// Where the window is on its screen, not in the picture.
    fn real(preview: &Preview, settings: &Settings) -> Rect {
        preview.scene(settings).window
    }

    #[test]
    fn keys_move_the_window_as_far_as_the_edges() {
        for mode in [Mode::Launcher, Mode::Explorer, Mode::Dialog] {
            let (preview, mut settings) = preview(mode);
            settings.layout.dialog_bar.inside = true;
            let before = real(&preview, &settings);

            // Up and to the left there is room for all three.
            preview.nudge(&mut settings, -10, 0);
            preview.nudge(&mut settings, 0, -10);
            let after = real(&preview, &settings);
            assert_eq!((after.left, after.top), (before.left - 10, before.top - 10), "{mode:?}");
            assert_eq!((after.width(), after.height()), (before.width(), before.height()));

            preview.nudge(&mut settings, 10, 0);
            preview.nudge(&mut settings, 0, 10);
            assert_eq!(real(&preview, &settings), before, "{mode:?}");

            for _ in 0..300 {
                preview.nudge(&mut settings, 10, 10);
            }

            assert_eq!((spot(&settings.layout, mode).x, spot(&settings.layout, mode).y), (1.0, 1.0));

            for _ in 0..300 {
                preview.nudge(&mut settings, -10, -10);
            }

            assert_eq!((spot(&settings.layout, mode).x, spot(&settings.layout, mode).y), (0.0, 0.0));
        }
    }

    #[test]
    fn keys_move_a_bar_under_a_dialog_only_sideways() {
        let (preview, mut settings) = preview(Mode::Dialog);
        let before = real(&preview, &settings);
        preview.nudge(&mut settings, 0, -10);
        preview.nudge(&mut settings, 0, 10);
        assert_eq!(settings, Settings::default());
        preview.nudge(&mut settings, 10, 0);
        assert_eq!(
            real(&preview, &settings),
            Rect::at(before.left + 10, before.top, before.width(), before.height())
        );
        assert!(!settings.layout.dialog_bar.inside);
    }

    #[test]
    fn keys_set_the_width_and_the_rows_within_the_limits_of_the_mouse() {
        for mode in [Mode::Launcher, Mode::Explorer, Mode::Dialog] {
            let (preview, mut settings) = preview(mode);
            let (least, fewest) =
                if mode == Mode::Launcher { (MIN_LAUNCHER_WIDTH, 1) } else { (MIN_BAR_WIDTH, FEWEST_ROWS) };
            let before = real(&preview, &settings);

            preview.widen_by(&mut settings, 1);
            let after = real(&preview, &settings);
            assert!((1..=10).contains(&(after.width() - before.width())) && after.width() % 10 == 0);

            for _ in 0..300 {
                preview.widen_by(&mut settings, -1);
            }

            assert_eq!(real(&preview, &settings).width(), least, "{mode:?}");

            // It takes all the room there is, also when one side is at the edge.
            for _ in 0..300 {
                preview.widen_by(&mut settings, 1);
            }

            let scene = preview.scene(&settings);
            let most = scene.room.width() - if mode == Mode::Launcher { 40 } else { 0 };
            assert_eq!(scene.window.width(), most.min(MAX_WIDTH), "{mode:?}");

            for _ in 0..20 {
                preview.add_rows(&mut settings, -1);
            }

            assert_eq!(preview.scene(&settings).rows, fewest, "{mode:?}");
            preview.add_rows(&mut settings, 1);
            assert_eq!(preview.scene(&settings).rows, fewest + 1, "{mode:?}");

            for _ in 0..20 {
                preview.add_rows(&mut settings, 1);
            }

            let rows =
                if mode == Mode::Launcher { settings.max_results } else { spot(&settings.layout, mode).rows };
            assert_eq!(rows, MOST_ROWS, "{mode:?}");
        }
    }

    /// A screen of 1080 lines at 200%.
    #[test]
    fn a_launcher_shows_only_the_rows_that_fit() {
        let (large, mut settings) = preview(Mode::Launcher);
        let small = Preview { work: Rect::at(0, 0, 960, 500), ..large };
        let rows = |settings: &Settings| (small.scene(settings).rows, settings.max_results);
        assert_eq!((large.scene(&settings).rows, rows(&settings)), (9, (7, 9)));

        for side in [None, Some(Side::Top), Some(Side::Bottom)] {
            if let Some(side) = side {
                small.align(&mut settings, side);
            }

            let window = real(&small, &settings);
            assert!(window.top >= 0 && window.bottom <= 500, "{side:?}: {window:?}");
        }

        // One fewer than can be seen, and one more than were asked for.
        small.add_rows(&mut settings, -1);
        assert_eq!(rows(&settings), (6, 6));
        small.add_rows(&mut settings, 1);
        small.add_rows(&mut settings, 1);
        assert_eq!(rows(&settings), (7, 8));
    }

    #[test]
    fn a_window_grows_with_the_keys_as_with_the_mouse() {
        // In the middle both ways.
        let (preview_, mut settings) = preview(Mode::Launcher);
        let before = real(&preview_, &settings);
        preview_.widen_by(&mut settings, 2);
        assert_eq!(
            real(&preview_, &settings),
            Rect { left: before.left - 10, right: before.right + 10, ..before }
        );

        // At the right edge to the left, and at the left edge to the right.
        let (preview, mut settings) = preview(Mode::Explorer);
        let before = real(&preview, &settings);
        preview.widen_by(&mut settings, 2);
        assert_eq!(real(&preview, &settings), Rect { left: before.left - 20, ..before });
        preview.align(&mut settings, Side::Left);
        let before = real(&preview, &settings);
        preview.widen_by(&mut settings, 2);
        assert_eq!(real(&preview, &settings), Rect { right: before.right + 20, ..before });
    }

    #[test]
    fn sizes_stay_within_their_limits() {
        for mode in [Mode::Launcher, Mode::Explorer, Mode::Dialog] {
            let (preview, mut settings) = preview(mode);
            let least = if mode == Mode::Launcher { (MIN_LAUNCHER_WIDTH, 1) } else { (MIN_BAR_WIDTH, 3) };

            let size = |settings: &Settings| {
                let scene = preview.scene(settings);
                (scene.window.width(), scene.rows)
            };
            let last_row = |settings: &Settings| {
                let (area, middle) = window(&preview, settings);
                let is_up = preview.view(settings).scene.is_input_at_bottom;
                ((middle.0, if is_up { area.top } else { area.bottom }), if is_up { 1 } else { -1 })
            };

            let (area, middle) = window(&preview, &settings);
            pull(&preview, &mut settings, (area.right, middle.1), middle);
            let (from, smaller) = last_row(&settings);
            pull(&preview, &mut settings, from, (from.0, from.1 + 5000 * smaller));
            assert_eq!(size(&settings), least, "{mode:?}");

            let (from, smaller) = last_row(&settings);
            pull(&preview, &mut settings, from, (from.0, from.1 - 5000 * smaller));
            let rows =
                if mode == Mode::Launcher { settings.max_results } else { spot(&settings.layout, mode).rows };
            assert_eq!(rows, MOST_ROWS);

            let (area, middle) = window(&preview, &settings);
            pull(&preview, &mut settings, (area.right, middle.1), (90_000, middle.1));
            let scene = preview.scene(&settings);
            assert!(scene.window.width() <= scene.room.width(), "{mode:?}");
        }
    }

    #[test]
    fn a_window_is_where_a_button_put_it() {
        const SIDES: [Side; 6] =
            [Side::Left, Side::Center, Side::Right, Side::Top, Side::Middle, Side::Bottom];

        for mode in [Mode::Launcher, Mode::Explorer, Mode::Dialog] {
            let (preview, mut settings) = preview(mode);

            for side in SIDES {
                preview.align(&mut settings, side);
                // The space above and below a bar is an odd number of pixels, so
                // that it is never quite in the middle.
                let is_met = mode == Mode::Launcher || side != Side::Middle;
                assert_eq!(preview.is_at(&settings, side), is_met, "{mode:?} {side:?}");
            }

            assert!(preview.is_at(&settings, Side::Right) && !preview.is_at(&settings, Side::Top));
            reset(&mut settings, mode);
            assert_eq!(settings, Settings::default());
        }

        // Under a dialog there is no up and down, until one is asked for.
        let (preview, mut settings) = preview(Mode::Dialog);
        assert!(SIDES[3..].iter().all(|&side| !preview.is_at(&settings, side)));
        preview.align(&mut settings, Side::Top);
        assert!(settings.layout.dialog_bar.inside);
    }

    #[test]
    fn a_move_keeps_the_size() {
        let (_, mut settings) = preview(Mode::Explorer);
        settings.layout.explorer_bar.width = 500;
        let to = Placement { custom: true, x: 0.25, y: 0.75, inside: true, ..Placement::default() };
        use_move(&mut settings, Mode::Explorer, &to);
        use_move(&mut settings, Mode::Dialog, &to);

        let expected = Placement { custom: true, x: 0.25, y: 0.75, width: 500, ..Placement::default() };
        assert_eq!(settings.layout.explorer_bar, expected);
        assert_eq!(settings.layout.dialog_bar, to);
        assert_eq!(describe(&settings, Mode::Explorer), "Width 500 px  ·  rows auto");
        assert_eq!(describe(&settings, Mode::Launcher), "Width auto  ·  9 rows");
    }
}
