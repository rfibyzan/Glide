//! What a page is made of. Each control draws itself and answers a click.

use glide_core::placement::Rect;
use glide_core::settings::Theme as Choice;
use glide_core::{accent, list, motion, shortcut::Shortcut};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, MF_CHECKED, MF_STRING, TPM_NONOTIFY, TPM_RETURNCMD,
    TrackPopupMenuEx,
};
use windows::core::HSTRING;

use super::pages::{Draft, Place};
use super::preview::{self, Preview, Side};
use super::{Fonts, Options, Target, scene};
use crate::gdi::{Brush, Canvas, Fit, Font};
use crate::layout::Mode;
use crate::theme::{Theme, Touch, glyph};

/// The label of a field takes this much of its row. The longest just fits,
/// also at 125%.
pub(super) const LABEL_WIDTH: i32 = 236;

pub(super) const TABS: [(&str, Mode); 3] =
    [("Search window", Mode::Launcher), ("Explorer bar", Mode::Explorer), ("Dialog bar", Mode::Dialog)];

/// What a button does.
pub(super) type Click = fn(&Options);

pub(super) struct Control {
    pub(super) area: Rect,
    pub(super) kind: Kind,
}

pub(super) enum Kind {
    Label(Style, String),
    /// The panel behind a run of rows, with a line at each of these heights.
    Panel(Vec<i32>),
    Check(&'static str, fn(&mut Draft) -> &mut bool),
    Theme(&'static str, Choice),
    Accents,
    Button {
        text: &'static str,
        click: Click,
        is_primary: bool,
        is_enabled: bool,
    },
    /// A label and a box; a click opens the choices as a menu.
    Choice {
        label: &'static str,
        choices: &'static [&'static str],
        chosen: fn(&mut Draft) -> usize,
        choose: fn(&mut Draft, usize),
    },
    /// A label and a shortcut; after a click it waits for another one.
    Shortcut {
        label: &'static str,
        name: fn(&Draft) -> String,
        set: fn(&mut Draft, Shortcut),
    },
    Table(Table),
    /// The label and the frame of one of Windows' text boxes.
    TextBox {
        label: &'static str,
        label_area: Rect,
        window: HWND,
    },
    /// Which window the Window page is about.
    Tabs,
    Preview(Preview),
    Align(Side, Preview),
    /// Lit while the dialog bar goes under the dialog.
    UnderDialog,
    /// The size of the window in words.
    Size,
}

#[derive(Clone, Copy)]
pub(super) enum Style {
    Title,
    Section,
    /// As many lines as it takes.
    Note,
    SmallLine,
}

/// A list with a row that is chosen, whose fields are under it.
pub(super) struct Table {
    pub(super) columns: [(&'static str, f64); 3],
    /// How many rows are in view.
    pub(super) rows: usize,
    pub(super) cells: fn(&mut Draft) -> Vec<[String; 3]>,
    pub(super) place: fn(&mut Draft) -> &mut Place,
}

impl Control {
    /// Whether the pointer does anything here.
    pub(super) fn is_live(&self) -> bool {
        match self.kind {
            Kind::Label(..) | Kind::Panel(_) | Kind::TextBox { .. } | Kind::Size => false,
            Kind::Button { is_enabled, .. } => is_enabled,
            _ => true,
        }
    }

    /// Whether the keyboard can go here.
    pub(super) fn is_stop(&self) -> bool {
        self.is_live() || matches!(self.kind, Kind::TextBox { .. })
    }
}

/// One painting of the controls.
pub(super) struct Painter<'a> {
    pub(super) it: &'a Options,
    pub(super) theme: &'a Theme,
    pub(super) fonts: &'a Fonts,
    pub(super) canvas: Canvas,
    pub(super) draft: &'a mut Draft,
}

impl Painter<'_> {
    pub(super) fn draw(&mut self, number: usize, control: &Control) {
        let (it, theme, canvas, area) = (self.it, self.theme, self.canvas, control.area);
        let (fonts, colors) = (self.fonts, &theme.palette);
        let touch = it.touch(Target::Control(number));
        let quiet = colors.shaded(colors.raised, touch);

        match &control.kind {
            Kind::Label(style, text) => {
                let (font, fit, color) = match style {
                    Style::Title => (&fonts.title, Fit::Left, colors.ink),
                    Style::Section => (&fonts.section, Fit::Left, colors.ink),
                    Style::Note => (&fonts.small, Fit::Wrapped, colors.dim),
                    Style::SmallLine => (&fonts.small, Fit::Left, colors.dim),
                };
                self.text(font, text, area, fit, color);
            }
            Kind::Panel(lines) => {
                let edge = it.scale(1);
                self.framed(area, it.scale(8), edge, colors.border, colors.raised);

                for &top in lines {
                    let line = Rect { top, bottom: top + edge, ..area };
                    canvas.fill(
                        Rect { left: line.left + edge, right: line.right - edge, ..line },
                        &theme.border,
                    );
                }
            }
            Kind::Check(text, switch) => {
                let is_on = *switch(self.draft);
                let mark = self.mark(area, it.scale(4), is_on, touch);

                if is_on {
                    self.text(&fonts.glyph_small, glyph::CHECK, mark, Fit::Center, colors.background);
                }

                self.mark_text(text, area, mark);
            }
            Kind::Theme(text, choice) => {
                let is_on = self.draft.settings.theme == *choice;
                let mark = self.mark(area, it.scale(18) / 2, is_on, touch);

                if is_on {
                    let dot = it.scale(6);
                    let edge = (mark.width() - dot) / 2;
                    let dot = Rect::at(mark.left + edge, mark.top + edge, dot, dot);
                    canvas.rounded(dot, dot.width() / 2, &theme.background);
                }

                self.mark_text(text, area, mark);
            }
            Kind::Accents => self.accents(number, area),
            Kind::Button { text, is_primary, is_enabled, .. } => {
                let (ground, color) = match (is_primary, is_enabled) {
                    (true, _) => (colors.shaded(colors.accent, touch), colors.background),
                    (false, true) => (quiet, colors.ink),
                    (false, false) => (quiet, colors.placeholder),
                };
                canvas.rounded(area, it.scale(5), &Brush::new(ground));
                self.text(&fonts.body, text, area, Fit::Center, color);
            }
            Kind::Choice { label, choices, chosen, .. } => {
                let field = self.field(number, label, control);
                let chosen = chosen(self.draft).min(choices.len() - 1);
                let sign = it.scale(30);
                self.boxed(field, touch);
                let text = Rect {
                    left: field.left + it.scale(12),
                    top: area.top,
                    right: field.right - sign,
                    bottom: area.bottom,
                };
                self.text(&fonts.body, choices[chosen], text, Fit::Left, colors.ink);
                let sign = Rect { left: text.right, right: field.right - it.scale(6), ..text };
                self.text(&fonts.glyph_small, glyph::DOWN, sign, Fit::Center, colors.dim);
            }
            Kind::Shortcut { label, name, .. } => {
                let field = self.field(number, label, control);
                let is_waiting = it.recording.get() == Some(number);
                let (line, ground, color) = if is_waiting {
                    (colors.accent, colors.accent_soft, colors.accent)
                } else {
                    (colors.dim, colors.shaded(colors.background, touch), colors.ink)
                };
                self.framed(field, it.scale(5), it.scale(1), it.line_color(number, line), ground);

                let text = Rect {
                    left: field.left + it.scale(12),
                    top: area.top,
                    right: field.right - it.scale(8),
                    bottom: area.bottom,
                };

                let hint = "Press the new shortcut…   Esc cancels";
                let words = if is_waiting { hint } else { &name(self.draft) };
                self.text(&fonts.body, words, text, Fit::Left, color);
            }
            Kind::Table(table) => self.table(number, area, table),
            Kind::TextBox { label, label_area, window } => {
                self.text(&fonts.body, label, *label_area, Fit::Left, colors.ink);

                // The caret alone is easy to miss, so the frame says which box
                // has the keyboard.
                if it.focused_box.get() == *window {
                    self.framed(area, it.scale(6), it.scale(2), colors.accent, colors.background);
                } else {
                    self.boxed(area, Touch::None);
                }
            }
            Kind::Tabs => self.tabs(number, area),
            Kind::Preview(preview) => {
                let grip = it.drag.get().map(|drag| drag.grip);
                scene::draw(preview, &self.draft.settings, grip, canvas, theme, fonts);
            }
            Kind::Align(side, preview) => {
                let is_lit = preview.is_at(&self.draft.settings, *side);
                let ground = if is_lit { colors.shaded(colors.accent_soft, touch) } else { quiet };
                canvas.rounded(area, it.scale(5), &Brush::new(ground));
                self.align_sign(area, *side, is_lit);
            }
            Kind::UnderDialog => {
                let is_lit = !self.draft.settings.layout.dialog_bar.inside;

                if is_lit {
                    let ground = colors.shaded(colors.accent_soft, touch);
                    self.framed(area, it.scale(5), it.scale(1), colors.accent, ground);
                } else {
                    canvas.rounded(area, it.scale(5), &Brush::new(quiet));
                }

                let color = if is_lit && touch == Touch::None { colors.accent } else { colors.ink };
                self.text(&fonts.body, "Under the dialog", area, Fit::Center, color);
            }
            Kind::Size => {
                let text = preview::describe(&self.draft.settings, self.draft.tab);
                self.text(&fonts.small, &text, area, Fit::Right, colors.dim);
            }
        }
    }

    fn text(&self, font: &Font, text: &str, area: Rect, fit: Fit, color: u32) {
        self.canvas.font(font);
        self.canvas.text(text, area, fit, color);
    }

    /// A rounded box with an outline, drawn as one box in another.
    fn framed(&self, area: Rect, radius: i32, edge: i32, outline: u32, inside: u32) {
        self.canvas.rounded(area, radius, &Brush::new(outline));
        self.canvas.rounded(area.inset(edge), (radius - edge).max(1), &Brush::new(inside));
    }

    /// The box of something to type in or to choose from. Its color is close to
    /// that of what it lies on, so the line has to show where it is.
    fn boxed(&self, area: Rect, touch: Touch) {
        let (it, colors) = (self.it, &self.theme.palette);
        self.framed(area, it.scale(5), it.scale(1), colors.dim, colors.shaded(colors.background, touch));
    }

    /// Draws the box or the circle at the start of a row, and returns where it
    /// is.
    fn mark(&self, area: Rect, radius: i32, is_on: bool, touch: Touch) -> Rect {
        let colors = &self.theme.palette;
        let size = self.it.scale(18);
        let mark = Rect::at(area.left, area.top + (area.height() - size) / 2, size, size);

        if is_on {
            self.canvas.rounded(mark, radius, &Brush::new(colors.shaded(colors.accent, touch)));
        } else {
            let outline = if touch == Touch::None { colors.dim } else { colors.accent };
            self.framed(mark, radius, self.it.scale(1), outline, colors.shaded(colors.background, touch));
        }

        mark
    }

    fn mark_text(&self, text: &str, area: Rect, mark: Rect) {
        let area = Rect { left: mark.right + self.it.scale(10), ..area };
        self.text(&self.fonts.body, text, area, Fit::Left, self.theme.palette.ink);
    }

    /// Draws the label of a row and returns the box after it.
    fn field(&self, number: usize, label: &str, control: &Control) -> Rect {
        let it = self.it;
        let field = it.field_area(number, control);
        let label_area = Rect { right: field.left - it.scale(12), ..control.area };
        self.text(&self.fonts.body, label, label_area, Fit::Left, self.theme.palette.ink);
        field
    }

    /// The accents as circles, with a ring around the chosen one and its name
    /// after them.
    fn accents(&self, control: usize, area: Rect) {
        let (it, theme, canvas) = (self.it, self.theme, self.canvas);
        let (size, step, start) = it.accent_places(area);
        let chosen = accent::find(&self.draft.settings.accent);

        for (number, accent) in (0..).zip(&accent::ALL) {
            let circle = it.accent_area(area, number);

            let ring = match it.touch(Target::Part(control, number as usize)) {
                _ if accent == chosen => Some(theme.palette.ink),
                Touch::None => None,
                Touch::Hovered => Some(theme.palette.dim),
                Touch::Pressed => Some(theme.palette.ink),
            };

            if let Some(color) = ring {
                let (ring, gap) = (it.scale(5), it.scale(3));
                canvas.rounded(circle.inset(-ring), size / 2 + ring, &Brush::new(color));
                canvas.rounded(circle.inset(-gap), size / 2 + gap, &theme.surface);
            }

            let color = if theme.palette.is_dark { accent.dark } else { accent.light };
            canvas.rounded(circle, size / 2, &Brush::new(color));
        }

        let left = start + accent::ALL.len() as i32 * step + it.scale(6);
        self.text(&self.fonts.body, chosen.label, Rect { left, ..area }, Fit::Left, theme.palette.dim);
    }

    fn table(&mut self, control: usize, area: Rect, table: &Table) {
        let (it, theme, canvas) = (self.it, self.theme, self.canvas);
        let colors = &theme.palette;
        let height = it.scale(28);
        let rows = (table.cells)(self.draft);
        let Place { chosen, first } = *(table.place)(self.draft);

        // The mark of a long list takes a little from the end of its rows.
        let mark = list::thumb(height * table.rows as i32, it.scale(24), first, table.rows, rows.len());
        let right = area.right - if mark.is_some() { it.scale(6) } else { 0 };

        let width = f64::from(area.width() - it.scale(16));
        let line = |top: i32, cells: [&str; 3], color: [u32; 3]| {
            let mut left = area.left + it.scale(12);

            for ((text, color), (_, share)) in cells.into_iter().zip(color).zip(table.columns) {
                let next = left + (width * share) as i32;
                let end = (next - it.scale(8)).min(right - it.scale(12));
                canvas.text(text, Rect { left, top, right: end, bottom: top + height }, Fit::Left, color);
                left = next;
            }
        };

        self.framed(area, it.scale(6), it.scale(1), colors.dim, colors.background);
        canvas.font(&self.fonts.small);
        line(area.top, table.columns.map(|(title, _)| title), [colors.dim; 3]);

        let edge = it.scale(6);
        let mut top = area.top + height;
        canvas.fill(Rect::at(area.left + edge, top, area.width() - 2 * edge, it.scale(1)), &theme.border);
        top += it.scale(2);
        canvas.font(&self.fonts.body);

        if let Some((offset, height)) = mark {
            let width = it.scale(3);
            let area = Rect::at(area.right - it.scale(4) - width, top + offset, width, height);
            canvas.rounded(area, it.scale(2), &theme.thumb);
        }

        for (row, cells) in rows.iter().enumerate().skip(first).take(table.rows) {
            let touch = it.touch(Target::Part(control, row));
            let is_chosen = row == chosen;

            if is_chosen || touch != Touch::None {
                let edge = it.scale(4);
                let row = Rect { left: area.left + edge, top, right: right - edge, bottom: top + height };
                let ground = if is_chosen { colors.selection } else { colors.background };
                canvas.rounded(row, it.scale(4), &Brush::new(colors.shaded(ground, touch)));
            }

            if is_chosen {
                let sign = Rect {
                    left: area.left + it.scale(6),
                    top: top + it.scale(8),
                    right: area.left + it.scale(9),
                    bottom: top + height - it.scale(8),
                };
                canvas.rounded(sign, it.scale(1), &theme.accent);
            }

            let faint = if touch == Touch::None { colors.dim } else { colors.ink };
            line(top, cells.each_ref().map(String::as_str), [colors.ink, faint, faint]);
            top += height;
        }

        if rows.is_empty() {
            let area = Rect { left: area.left + it.scale(12), top, right: area.right, bottom: top + height };
            canvas.text("Nothing yet. Add one below.", area, Fit::Left, colors.dim);
        }
    }

    fn tabs(&self, control: usize, area: Rect) {
        let (it, colors) = (self.it, &self.theme.palette);
        self.framed(area, it.scale(8), it.scale(1), colors.border, colors.background);

        let marker = it.tab_marker(area, self.draft.tab);
        let touch = |tab| it.touch(Target::Part(control, tab));
        let lit = |area: Rect, ground: u32, touch: Touch| {
            self.canvas.rounded(area, it.scale(6), &Brush::new(colors.shaded(ground, touch)));
        };

        // At rest the marker covers all of its tab.
        for (number, (_, mode)) in TABS.into_iter().enumerate() {
            let tab = it.tab_area(area, mode);

            if touch(number) != Touch::None && tab != marker {
                lit(tab, colors.background, touch(number));
            }
        }

        let chosen = TABS.iter().position(|(_, mode)| *mode == self.draft.tab).unwrap_or_default();
        lit(marker, colors.raised, touch(chosen));

        for (number, (text, mode)) in TABS.into_iter().enumerate() {
            let tab = it.tab_area(area, mode);
            let is_touched = touch(number) != Touch::None;
            let share = if is_touched { 1.0 } else { motion::cover(marker.left, tab.left, tab.width()) };
            let font = if number == chosen { &self.fonts.section } else { &self.fonts.body };
            self.text(font, text, tab, Fit::Center, accent::mix(colors.ink, colors.dim, share));
        }
    }

    /// An edge or a middle as a thin line, with two bars against it, on a grid
    /// of 16 by 16.
    fn align_sign(&self, area: Rect, side: Side, is_lit: bool) {
        const SIZE: i32 = 16;

        let colors = &self.theme.palette;
        let unit = self.it.scale(SIZE);
        let left = area.left + (area.width() - unit) / 2;
        let top = area.top + (area.height() - unit) / 2;
        let (line, bars) = if is_lit { (colors.accent, colors.accent) } else { (colors.dim, colors.ink) };

        let parts = match side {
            Side::Left => [[0, 0, 2, 16], [3, 3, 14, 7], [3, 9, 10, 13]],
            Side::Center => [[7, 0, 9, 16], [2, 3, 14, 7], [4, 9, 12, 13]],
            Side::Right => [[14, 0, 16, 16], [2, 3, 13, 7], [6, 9, 13, 13]],
            Side::Top => [[0, 0, 16, 2], [3, 3, 7, 14], [9, 3, 13, 10]],
            Side::Middle => [[0, 7, 16, 9], [3, 2, 7, 14], [9, 4, 13, 12]],
            Side::Bottom => [[0, 14, 16, 16], [3, 2, 7, 13], [9, 6, 13, 13]],
        };

        for (part, color) in parts.into_iter().zip([line, bars, bars]) {
            let [x1, y1, x2, y2] = part.map(|at| at * unit / SIZE);
            let part = Rect { left: left + x1, top: top + y1, right: left + x2, bottom: top + y2 };
            self.canvas.fill(part, &Brush::new(color));
        }
    }
}

impl Options {
    /// The row, tab or color at a place in a control that has several.
    pub(super) fn part_at(&self, control: &Control, (x, y): (i32, i32)) -> Option<usize> {
        let area = control.area;

        match &control.kind {
            Kind::Accents => {
                let (_, step, start) = self.accent_places(area);
                let number = (x - start + self.scale(6)).div_euclid(step);
                usize::try_from(number).ok().filter(|&number| number < accent::ALL.len())
            }
            Kind::Table(table) => {
                let height = self.scale(28);
                let row = usize::try_from(y - area.top - height - self.scale(2)).ok()? / height as usize;
                let mut draft = self.draft.borrow_mut();
                let count = (table.cells)(&mut draft).len();
                let first = (table.place)(&mut draft).first;
                (row < table.rows).then_some(first + row).filter(|&row| row < count)
            }
            Kind::Tabs => {
                let (edge, width) = self.tab_places(area);
                Some(((x - area.left - edge) / width.max(1)).clamp(0, TABS.len() as i32 - 1) as usize)
            }
            _ => None,
        }
    }

    pub(super) fn click(&self, number: usize, control: &Control, part: Option<usize>) {
        let area = control.area;

        match &control.kind {
            Kind::Check(_, switch) => {
                let mut draft = self.draft.borrow_mut();
                let is_on = switch(&mut draft);
                *is_on = !*is_on;
            }
            Kind::Theme(_, theme) => {
                self.draft.borrow_mut().settings.theme = *theme;
                self.apply_theme();
            }
            Kind::Accents => {
                if let Some(accent) = part.and_then(|part| accent::ALL.get(part)) {
                    self.draft.borrow_mut().settings.accent = accent.name.to_owned();
                    self.apply_theme();
                }
            }
            Kind::Button { click, .. } => click(self),
            Kind::Choice { choices, chosen, choose, .. } => {
                let chosen = chosen(&mut self.draft.borrow_mut());
                let place = (area.left + self.scale(LABEL_WIDTH), area.bottom);

                if let Some(choice) = self.menu(choices, chosen, place) {
                    choose(&mut self.draft.borrow_mut(), choice);
                    self.build();
                }
            }
            Kind::Shortcut { .. } => self.recording.set(Some(number)),
            Kind::Table(table) => {
                let Some(row) = part else {
                    return;
                };

                if std::mem::replace(&mut (table.place)(&mut self.draft.borrow_mut()).chosen, row) != row {
                    self.build();
                }
            }
            Kind::Tabs => {
                let Some((_, mode)) = part.and_then(|part| TABS.get(part)) else {
                    return;
                };
                let before = std::mem::replace(&mut self.draft.borrow_mut().tab, *mode);

                if before != *mode {
                    let marker = self.tab_marker(area, before);
                    self.build();
                    self.slide_tab(marker);
                }
            }
            Kind::Align(side, preview) => preview.align(&mut self.draft.borrow_mut().settings, *side),
            Kind::UnderDialog => {
                let bar = &mut self.draft.borrow_mut().settings.layout.dialog_bar;
                bar.inside = !bar.inside;
            }
            Kind::Label(..) | Kind::Panel(_) | Kind::TextBox { .. } | Kind::Preview(_) | Kind::Size => {}
        }
    }

    /// The box after the label of a choice or a shortcut. That of a shortcut is
    /// beside its place while it shakes.
    pub(super) fn field_area(&self, number: usize, Control { area, kind }: &Control) -> Rect {
        let width = if let Kind::Choice { .. } = kind { 260 } else { 320 };
        let (left, edge) = (area.left + self.scale(LABEL_WIDTH), self.scale(2));
        let right = area.right.min(left + self.scale(width));
        let shift = self.refusal(number).map_or(0.0, |refusal| refusal.shift);
        let shift = (shift * f64::from(self.dpi.get()) / 96.0).round_ties_even() as i32;
        Rect { left: left + shift, top: area.top + edge, right: right + shift, bottom: area.bottom - edge }
    }

    /// The line around a control: that of an error while it refuses something.
    pub(super) fn line_color(&self, number: usize, color: u32) -> u32 {
        let share = self.refusal(number).map_or(0.0, |refusal| refusal.color);
        accent::mix(self.theme.borrow().palette.warning, color, share)
    }

    /// Moves the rows of a list, with the same one chosen.
    pub(super) fn scroll_list(&self, number: usize, rows: isize) {
        let controls = self.controls();

        if let Some(Control { kind: Kind::Table(table), .. }) = controls.get(number) {
            let mut draft = self.draft.borrow_mut();
            let count = (table.cells)(&mut draft).len();
            let place = (table.place)(&mut draft);
            place.first = list::scroll(place.first, rows, table.rows, count);
            self.redraw();
        }
    }

    /// The size of a circle, from one to the next, and where the first one is.
    fn accent_places(&self, area: Rect) -> (i32, i32, i32) {
        let size = self.scale(24);
        (size, size + self.scale(12), area.left + self.scale(5))
    }

    /// The circle of an accent.
    pub(super) fn accent_area(&self, area: Rect, number: i32) -> Rect {
        let (size, step, start) = self.accent_places(area);
        Rect::at(start + number * step, area.top + (area.height() - size) / 2, size, size)
    }

    /// The line around all circles, as far from them as from a button.
    pub(super) fn accents_line(&self, area: Rect) -> (Rect, i32) {
        let (size, step, start) = self.accent_places(area);
        let edge = self.scale(9);
        let line = Rect {
            left: start - edge,
            top: area.top + (area.height() - size) / 2 - edge,
            right: start + (accent::ALL.len() as i32 - 1) * step + size + edge,
            bottom: area.top + (area.height() + size) / 2 + edge,
        };
        (line, size / 2 + edge)
    }

    /// The space around the tabs, and how wide each is.
    fn tab_places(&self, area: Rect) -> (i32, i32) {
        let edge = self.scale(3);
        (edge, (area.width() - 2 * edge) / TABS.len() as i32)
    }

    pub(super) fn tab_area(&self, strip: Rect, tab: Mode) -> Rect {
        let (edge, width) = self.tab_places(strip);
        let number = TABS.iter().position(|(_, mode)| *mode == tab).unwrap_or_default() as i32;
        Rect::at(strip.left + edge + number * width, strip.top + edge, width, strip.height() - 2 * edge)
    }

    /// Shows a menu at a place in the window and waits for the user.
    fn menu(&self, choices: &[&str], chosen: usize, (x, y): (i32, i32)) -> Option<usize> {
        // Nobody answers a menu in a test, which picks what comes next.
        if cfg!(test) {
            return Some((chosen + 1) % choices.len());
        }

        let mut at = POINT { x, y };

        // SAFETY: the texts are copied, and the menu is destroyed after its
        // use.
        let picked = unsafe {
            let menu = CreatePopupMenu().ok()?;

            for (number, text) in choices.iter().enumerate() {
                let check = if number == chosen { MF_CHECKED } else { Default::default() };
                let _ = AppendMenuW(menu, MF_STRING | check, number + 1, &HSTRING::from(*text));
            }

            let _ = ClientToScreen(self.window, &mut at);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY;
            let picked = TrackPopupMenuEx(menu, flags.0, at.x, at.y, self.window, None).0;
            let _ = DestroyMenu(menu);
            picked
        };

        usize::try_from(picked).ok()?.checked_sub(1)
    }
}
