//! Places the controls of a page, from top to bottom.

use glide_core::placement::Rect;
use glide_core::settings::Theme;
use glide_core::shortcut::Shortcut;
use windows::Win32::Foundation::HWND;

use super::Options;
use super::controls::{Click, Control, Kind, LABEL_WIDTH, Style, Table};
use super::pages::{Draft, Slot};

pub(super) struct Form<'a> {
    pub(super) it: &'a Options,
    left: i32,
    right: i32,
    /// Where the next control goes.
    top: i32,
    /// The panel that rows go into now, among the controls.
    panel: Option<usize>,
    controls: Vec<Control>,
    boxes: Vec<(HWND, Slot)>,
}

impl<'a> Form<'a> {
    pub(super) fn new(it: &'a Options, left: i32, top: i32, right: i32) -> Self {
        Self { it, left, right, top, panel: None, controls: Vec::new(), boxes: Vec::new() }
    }

    pub(super) fn finish(mut self) -> (Vec<Control>, Vec<(HWND, Slot)>) {
        self.end_panel();
        (self.controls, self.boxes)
    }

    fn scale(&self, pixels: i32) -> i32 {
        self.it.scale(pixels)
    }

    /// Puts a control anywhere.
    pub(super) fn put(&mut self, area: Rect, kind: Kind) {
        self.controls.push(Control { area, kind });
    }

    /// Takes a strip across the page.
    pub(super) fn strip(&mut self, height: i32) -> Rect {
        self.end_panel();
        let area = Rect::at(self.left, self.top, self.right - self.left, height);
        self.top = area.bottom + self.scale(6);
        area
    }

    fn add(&mut self, height: i32, kind: Kind) {
        let area = self.strip(height);
        self.put(area, kind);
    }

    pub(super) fn title(&mut self, text: &str) {
        self.add(self.scale(34), Kind::Label(Style::Title, text.to_owned()));
        self.top += self.scale(4);
    }

    pub(super) fn section(&mut self, text: &str) {
        self.end_panel();
        self.top += self.scale(10);
        self.add(self.scale(24), Kind::Label(Style::Section, text.to_owned()));
    }

    pub(super) fn note(&mut self, text: impl Into<String>) {
        let text = text.into();
        let height = self.it.note_height(&text, self.right - self.left) + self.scale(2);
        self.add(height, Kind::Label(Style::Note, text));
    }

    /// A row of the panel, which begins with its first row. Rows after one
    /// another share a panel, so that what belongs together looks it.
    fn row(&mut self) -> Rect {
        let edge = self.scale(16);
        let area = Rect::at(self.left, self.top, self.right - self.left, self.scale(38));

        if let Some(Kind::Panel(lines)) =
            self.panel.and_then(|panel| self.controls.get_mut(panel)).map(|panel| &mut panel.kind)
        {
            lines.push(area.top);
        } else {
            self.panel = Some(self.controls.len());
            self.put(area, Kind::Panel(Vec::new()));
        }

        self.top = area.bottom;
        Rect { left: area.left + edge, right: area.right - edge, ..area }
    }

    /// A row for a label and a field, which leave a little space around them.
    fn field_row(&mut self) -> Rect {
        let row = self.row();
        let height = self.scale(34);
        Rect::at(row.left, row.top + (row.height() - height) / 2, row.width(), height)
    }

    fn end_panel(&mut self) {
        if let Some(panel) = self.panel.take() {
            self.controls[panel].area.bottom = self.top;
            self.top += self.scale(6);
        }
    }

    pub(super) fn check(&mut self, text: &'static str, switch: fn(&mut Draft) -> &mut bool) {
        let area = self.row();
        self.put(area, Kind::Check(text, switch));
    }

    pub(super) fn theme(&mut self, text: &'static str, theme: Theme) {
        let area = self.row();
        self.put(area, Kind::Theme(text, theme));
    }

    pub(super) fn accents(&mut self) {
        self.add(self.scale(44), Kind::Accents);
    }

    pub(super) fn choice(
        &mut self,
        label: &'static str,
        choices: &'static [&'static str],
        chosen: fn(&mut Draft) -> usize,
        choose: fn(&mut Draft, usize),
    ) {
        let area = self.field_row();
        self.put(area, Kind::Choice { label, choices, chosen, choose });
    }

    pub(super) fn shortcut(
        &mut self,
        label: &'static str,
        name: fn(&Draft) -> String,
        set: fn(&mut Draft, Shortcut),
    ) {
        let area = self.field_row();
        self.put(area, Kind::Shortcut { label, name, set });
    }

    pub(super) fn button(&mut self, text: &'static str, click: Click) {
        let width = self.scale((text.len() as i32 * 8 + 32).max(120));
        let strip = self.strip(self.scale(30));
        self.top += self.scale(2);
        self.put(
            Rect { right: strip.left + width, ..strip },
            Kind::Button { text, click, is_primary: false, is_enabled: true },
        );
    }

    /// Buttons next to each other; one without an action is gray.
    pub(super) fn buttons(&mut self, buttons: &[(&'static str, Option<Click>)]) {
        let strip = self.strip(self.scale(28));
        let width = self.scale(92);
        let mut left = strip.left;
        self.top += self.scale(4);

        for &(text, click) in buttons {
            let kind = Kind::Button {
                text,
                click: click.unwrap_or(|_| {}),
                is_primary: false,
                is_enabled: click.is_some(),
            };
            self.put(Rect { left, right: left + width, ..strip }, kind);
            left += width + self.scale(6);
        }
    }

    pub(super) fn table(&mut self, table: Table) {
        let height = self.scale(28) * (table.rows as i32 + 1) + self.scale(8);
        self.add(height, Kind::Table(table));
    }

    pub(super) fn text(&mut self, label: &'static str, slot: Slot) {
        let row = self.field_row();
        self.line_box(label, row, self.scale(LABEL_WIDTH), self.scale(12), slot);
    }

    /// Two short text boxes in one row.
    pub(super) fn text_pair(&mut self, first: (&'static str, Slot), second: (&'static str, Slot)) {
        let row = self.field_row();
        let middle = (row.left + row.right) / 2;
        let (gap, label_width) = (self.scale(10), self.scale(76));
        let left = Rect { right: middle - gap, ..row };
        let right = Rect { left: middle + gap, ..row };
        self.line_box(first.0, left, label_width, self.scale(12), first.1);
        self.line_box(second.0, right, label_width, self.scale(12), second.1);
    }

    fn line_box(&mut self, label: &'static str, row: Rect, label_width: i32, gap: i32, slot: Slot) {
        let (edge, pad, height) = (self.scale(2), self.scale(10), self.scale(20));
        let left = row.left + label_width;
        let frame = Rect { left, top: row.top + edge, right: row.right, bottom: row.bottom - edge };
        let text =
            Rect::at(left + pad, row.top + (row.height() - height) / 2, row.right - left - 2 * pad, height);
        self.text_box(label, Rect { right: left - gap, ..row }, frame, text, slot);
    }

    /// A text box of several lines, under its label.
    pub(super) fn lines(&mut self, label: &'static str, lines: i32, slot: Slot) {
        let (label_height, edge, pad) = (self.scale(26), self.scale(2), self.scale(8));
        let area = self.strip(label_height + lines * self.scale(18) + self.scale(16));
        let top = area.top + label_height;
        let frame = Rect { top: top + edge, bottom: area.bottom - edge, ..area };
        let text = Rect {
            left: area.left + self.scale(10),
            top: top + pad,
            right: area.right - self.scale(4),
            bottom: area.bottom - pad,
        };
        self.text_box(label, Rect { bottom: top, ..area }, frame, text, slot);
    }

    fn text_box(&mut self, label: &'static str, label_area: Rect, frame: Rect, text: Rect, slot: Slot) {
        let window = self.it.create_box(text, slot);
        self.put(frame, Kind::TextBox { label, label_area, window });
        self.boxes.push((window, slot));
    }
}
