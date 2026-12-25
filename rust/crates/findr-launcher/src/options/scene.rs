//! Draws the picture on the Window page: a screen, an Explorer window or a
//! dialog in rough shapes, and on it the window at its place.

use glide_core::placement::Rect;
use glide_core::settings::Settings;

use super::Fonts;
use super::preview::{Grip, Preview, View};
use crate::gdi::{Brush, Canvas, Fit, units};
use crate::layout::Mode;
use crate::theme::Theme;

// How light the icons in a list are.
const FOLDER: u32 = 0xC2C2C2;
const SHEET: u32 = 0xA3A3A3;
const OTHER: u32 = 0x8B8B8B;

/// The icons and line lengths of the files in a list.
const FILES: [(u32, i32); 12] = [
    (FOLDER, 260),
    (FOLDER, 200),
    (SHEET, 320),
    (SHEET, 240),
    (OTHER, 180),
    (SHEET, 290),
    (FOLDER, 220),
    (SHEET, 300),
    (SHEET, 170),
    (OTHER, 250),
    (SHEET, 280),
    (FOLDER, 210),
];

/// How much of the window the name in each of its rows takes.
const NAMES: [f64; 9] = [0.55, 0.42, 0.62, 0.38, 0.5, 0.46, 0.58, 0.4, 0.52];

/// The colors of Windows' own windows, as greys.
struct Colors {
    window: u32,
    title: u32,
    pane: u32,
    line: u32,
    field: u32,
}

const DARK: Colors =
    Colors { window: 0x1C1C1C, title: 0x2B2B2B, pane: 0x242424, line: 0x4A4A4A, field: 0x333333 };
const LIGHT: Colors =
    Colors { window: 0xFAFAFA, title: 0xE9E9E9, pane: 0xF1F1F1, line: 0xC4C4C4, field: 0xE6E6E6 };

struct Artist<'a> {
    preview: &'a Preview,
    view: View,
    canvas: Canvas,
    theme: &'a Theme,
}

/// Draws the picture with the guides of the grip in use.
pub(crate) fn draw(
    preview: &Preview,
    settings: &Settings,
    grip: Option<Grip>,
    canvas: Canvas,
    theme: &Theme,
    fonts: &Fonts,
) {
    let it = Artist { preview, view: preview.view(settings), canvas, theme };
    let inside = preview.frame.inset(it.scale(1));
    canvas.rounded(preview.frame, it.scale(8), &Brush::new(theme.palette.card_line));
    canvas.rounded(inside, it.scale(7), &Brush::new(theme.palette.card));

    canvas.clipped(inside, || {
        match preview.mode {
            Mode::Launcher => it.screen(),
            Mode::Explorer => it.explorer(),
            Mode::Dialog => it.dialog(),
        }

        if grip == Some(Grip::Move) {
            it.guides();
        }

        it.window();
        it.size(fonts);
    });
}

impl Artist<'_> {
    fn scale(&self, pixels: i32) -> i32 {
        crate::gdi::scale(pixels, self.preview.dpi)
    }

    /// A box of the scene, at least a pixel big.
    fn part(&self, area: [i32; 4], color: u32) {
        let [left, top, right, bottom] = area;
        let mut area = self.view.map(Rect { left, top, right, bottom });
        area.right = area.right.max(area.left + 1);
        area.bottom = area.bottom.max(area.top + 1);
        self.canvas.fill(area, &Brush::new(color));
    }

    fn colors(&self) -> &'static Colors {
        if self.theme.palette.is_dark { &DARK } else { &LIGHT }
    }

    fn screen(&self) {
        let (width, height) = (self.view.scene.area.width(), self.view.scene.area.height());
        let part = |left, top, right, bottom| {
            [width * left / 100, height * top / 100, width * right / 100, height * bottom / 100]
        };
        self.part(part(0, 0, 100, 100), 0x282828);
        self.part(part(8, 28, 46, 78), 0x333333);
        self.part(part(58, 46, 92, 88), 0x333333);

        let taskbar = (height * 45 / 1000).max(24);
        self.part([0, height - taskbar, width, height], 0x202020);
        let icons = [width / 2 - 90, height - taskbar * 2 / 3, width / 2 + 90, height - taskbar / 3];
        self.part(icons, 0x4A4A4A);
    }

    fn frame(&self) {
        let frame = self.view.map(self.view.scene.owner);
        self.canvas.rounded(frame, self.corner(), &Brush::new(self.colors().window));
    }

    fn corner(&self) -> i32 {
        ((8.0 * self.view.scale) as i32).max(2)
    }

    fn explorer(&self) {
        let (width, height) = (self.view.scene.owner.width(), self.view.scene.owner.height());
        let Colors { window, title, pane, line, field } = *self.colors();
        self.frame();
        self.part([0, 0, width, 44], title);
        self.part([10, 10, 210, 44], window);
        self.part([150, 54, 840, 82], field);
        self.part([860, 54, width - 16, 82], field);
        self.part([0, 90, width, 124], pane);
        self.part([0, 124, 220, height - 32], pane);

        for i in 0..6 {
            self.part([24, 146 + i * 32, 114 + i * 37 % 60, 156 + i * 32], line);
        }

        for (top, (color, length)) in (146..146 + 440).step_by(34).zip(FILES.into_iter().cycle()) {
            self.part([250, top, 270, top + 16], color);
            self.part([284, top + 4, 284 + length, top + 12], line);
        }

        self.part([0, height - 32, width, height], pane);
        self.part([16, height - 20, 90, height - 12], line);
    }

    fn dialog(&self) {
        let Colors { window, title, pane, line, field } = *self.colors();
        self.frame();
        self.part([0, 0, self.view.scene.owner.width(), 36], title);
        self.part([16, 46, 560, 72], field);
        self.part([0, 84, 160, 410], pane);

        for (top, (color, length)) in (100..100 + 290).step_by(30).zip(FILES) {
            self.part([180, top, 198, top + 14], color);
            self.part([210, top + 3, 210 + length, top + 11], line);
        }

        self.part([200, 426, 290, 436], line);
        self.part([300, 418, 840, 446], line);
        self.part([301, 419, 839, 445], window);
        self.part([580, 466, 700, 496], 0x696969);
        self.part([716, 466, 840, 496], field);
    }

    fn window(&self) {
        let (canvas, theme, scene, scale) = (self.canvas, self.theme, &self.view.scene, self.view.scale);
        let window = self.view.map(scene.window);
        let ring = self.scale(2);
        let radius = ((8.0 * scale) as i32 + ring).max(2);
        canvas.rounded(window.inset(-ring), radius, &theme.ink);
        canvas.rounded(window, (radius - ring).max(2), &theme.background);

        // The search line, then the rows, growing away from it.
        let header = (f64::from(scene.header) * scale).round_ties_even() as i32;
        let top = if scene.is_input_at_bottom { window.bottom - header } else { window.top };
        let lens = (header / 3).max(4);
        let edge = (header / 3).max(3);
        let circle = Rect::at(window.left + edge, top + (header - lens) / 2, lens, lens);
        canvas.rounded(circle, lens / 2, &theme.ink);
        canvas.rounded(circle.inset(1), lens / 2, &theme.background);

        let height = (header / 6).max(2);
        let left = circle.right + (lens / 2).max(3);
        let text = Rect {
            left,
            top: top + (header - height) / 2,
            right: left + (window.width() / 4).max(8),
            bottom: top + (header + height) / 2,
        };
        canvas.fill(text, &theme.border);

        let line = if scene.is_input_at_bottom { top - 1 } else { top + header };
        let line = Rect { left: window.left + 1, top: line, right: window.right - 1, bottom: line + 1 };
        canvas.fill(line, &theme.border);

        let row = f64::from(scene.row_height) * scale;
        let list = if scene.is_input_at_bottom {
            f64::from(window.top) + 4.0 * scale
        } else {
            f64::from(top + header) + 6.0 * scale
        };
        let height = ((row / 6.0) as i32).max(2);
        let padding = if self.preview.mode == Mode::Launcher { 16.0 } else { 10.0 };
        let left = window.left + (padding * scale).round_ties_even() as i32 + edge;
        let dim = Brush::new(theme.palette.dim);

        for (number, name) in (0..scene.rows).zip(NAMES) {
            let middle = (list + (f64::from(number) + 0.5) * row).round_ties_even() as i32;
            let width = (f64::from(window.width()) * name * 0.8) as i32;
            canvas.fill(Rect::at(left, middle - height / 2, width, height), &dim);
        }

        let (middle, last_row) = if scene.is_input_at_bottom {
            ((window.top + top) / 2, window.top)
        } else {
            ((top + header + window.bottom) / 2, window.bottom)
        };
        self.handle(window.left, middle);
        self.handle(window.right, middle);
        self.handle((window.left + window.right) / 2, last_row);
    }

    fn handle(&self, x: i32, y: i32) {
        let (width, height) = (self.scale(4), self.scale(6));
        let area = Rect::at(x - width, y - height, 2 * width, 2 * height);
        self.canvas.rounded(area, self.scale(3), &self.theme.ink);
        self.canvas.rounded(area.inset(self.scale(2)), self.scale(2), &self.theme.on_ink);
    }

    /// Dashed lines through the middle of the room, when the window is there.
    fn guides(&self) {
        let scene = &self.view.scene;
        let area = self.view.map(scene.area);
        let (dash, step, thickness) = (self.scale(4), self.scale(4) + self.scale(3), self.scale(1));
        // The screen is dark in both themes; a window is as light as its own.
        let is_on_screen = self.preview.mode == Mode::Launcher;
        let brush = Brush::new(if is_on_screen { 0xFFFFFF } else { self.theme.palette.ink });
        let middle = |start: i32, size: i32| f64::from(start) + f64::from(size) / 2.0;

        if scene.is_centered.0 {
            let x = self.view.x(middle(scene.room.left, scene.room.width()));

            for top in (area.top..area.bottom).step_by(step.max(1) as usize) {
                let bottom = area.bottom.min(top + dash);
                self.canvas.fill(Rect { left: x, top, right: x + thickness, bottom }, &brush);
            }
        }

        if scene.is_centered.1 {
            let y = self.view.y(middle(scene.room.top, scene.room.height()));

            for left in (area.left..area.right).step_by(step.max(1) as usize) {
                let right = area.right.min(left + dash);
                self.canvas.fill(Rect { left, top: y, right, bottom: y + thickness }, &brush);
            }
        }
    }

    /// The size in words, past the last row, or in the window when there is no
    /// room.
    fn size(&self, fonts: &Fonts) {
        let (canvas, scene, frame) = (self.canvas, &self.view.scene, self.preview.frame);
        let text = format!("{} × {} rows", scene.window.width(), scene.rows);
        canvas.font(&fonts.small);
        let (width, height) = canvas.size(&units(&text));
        let (width, height) = (width + self.scale(12), height + self.scale(4));

        let window = self.view.map(scene.window);
        let edge = self.scale(4);
        let left = ((window.left + window.right) / 2 - width / 2)
            .min(frame.right - width - edge)
            .max(frame.left + edge);

        let gap = self.scale(8);
        let is_up = scene.is_input_at_bottom;
        let mut top = if is_up { window.top - gap - height } else { window.bottom + gap };

        if top < frame.top + self.scale(2) || top + height > frame.bottom - self.scale(2) {
            top = if is_up { window.top + gap } else { window.bottom - gap - height };
        }

        let area = Rect::at(left, top, width, height);
        canvas.rounded(area, self.scale(4), &self.theme.ink);
        canvas.text(&text, area, Fit::Center, self.theme.palette.on_ink);
    }
}
