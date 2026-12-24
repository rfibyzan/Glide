//! What a screen reader finds in the search window and the bars, and what it
//! may do there.

use std::ops::Range;

use glide_core::access::{Id, Line, Part, Role, SayKind, Saying, State, Tree, WINDOW};
use glide_core::list;
use glide_core::placement::Rect;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;

use crate::access::{Access, Act, Described};
use crate::launcher::Launcher;
use crate::paint::{HINT, KEYS};
use crate::rows::Row;

const EDIT: Id = [1, 0, 0];
const FILTER: Id = [2, 0, 0];
const SETTINGS: Id = [3, 0, 0];
const NOTICE: Id = [4, 0, 0];
/// What stands in place of the results.
const MESSAGE: Id = [5, 0, 0];
const LIST: Id = [6, 0, 0];
const FOOTER: Id = [7, 0, 0];
/// Followed by the number of the list and that of the row in it.
const ROW: i32 = 8;
/// Only said: the first result, and what was copied.
const RESULTS: Id = [9, 0, 0];
const COPIED: Id = [10, 0, 0];

const NO_MATCHES: &str = "No matches";
const ENTER_TO_COPY: &str = "Enter to copy";

impl Launcher {
    /// The window as it is now, with or without the keyboard.
    fn tree(&self, has_keyboard: bool) -> Tree {
        let (width, height) = self.size();
        let (header, row_height) = (self.header_top(height), self.row_height());
        let is_resting = self.is_docked.get() && self.is_passive.get();
        let place = &self.place;
        let line = {
            let editor = self.editor.borrow();
            Line { text: editor.units().to_vec(), caret: editor.caret(), anchor: editor.anchor() }
        };
        let (typed, is_empty) = (String::from_utf16_lossy(&line.text), line.text.is_empty());

        let across = |left, right| Rect { left, top: header, right, bottom: header + self.header_height() };
        let whole = Part::new(WINDOW, WINDOW, Role::Window, "Glide", Rect::at(0, 0, width, height));
        let edit = across(place.text_left.get(), place.text_right.get().max(place.text_left.get()));
        let edit = Part {
            state: State::Value(typed),
            takes_focus: true,
            ..Part::new(EDIT, WINDOW, Role::Edit, HINT, edit)
        };
        let (mut parts, mut says) = (vec![whole, edit], Vec::new());
        let mut news = |id, text: Option<String>, kind| says.push(Saying { id, text, kind });

        if let Some(filter) = self.filter.borrow().as_ref().filter(|_| !is_empty) {
            let filter = format!("Filter: {filter}");
            let area = across(place.text_right.get(), width - self.side_padding());
            news(FILTER, Some(filter.clone()), SayKind::News);
            parts.push(Part::new(FILTER, WINDOW, Role::Text, filter, area));
        }

        if !self.is_compact() {
            let area = across(width - self.side_padding() - self.scale(30), width);
            let button = Part::new(SETTINGS, WINDOW, Role::Button, "Options", area);
            parts.push(Part { takes_press: true, ..button });
        }

        if is_resting {
            return Tree { parts, line: Some(line), ..Tree::default() };
        }

        let mut top = self.list_top();
        let mut row_area = || {
            let area = Rect::at(0, top, width, row_height);
            top += row_height;
            area
        };

        if let Some(notice) = self.notice() {
            news(NOTICE, Some(notice.to_string()), SayKind::News);
            parts.push(Part::new(NOTICE, WINDOW, Role::Text, &*notice, row_area()));
        }

        let (rows, sum) = (self.rows(), self.sum());
        let is_running = self.searches.is_running.get();
        let message = if !self.searches.is_ready() {
            Some(self.searches.progress())
        } else {
            let is_nothing = rows.is_empty() && sum.is_none() && !is_empty && !is_running;
            is_nothing.then(|| NO_MATCHES.to_owned())
        };
        let mut focus = EDIT;

        // What is said of the results waits for those of the text as it is.
        let results = if let Some(message) = message {
            parts.push(Part::new(MESSAGE, WINDOW, Role::Text, &*message, row_area()));
            Some(message)
        } else if sum.is_some() || !rows.is_empty() {
            let list = self.list_parts(&rows, sum.as_deref(), row_area());
            let first = &list[1].name;
            let first = if sum.is_some() { first.clone() } else { format!("{first}, 1 of {}", rows.len()) };

            if self.is_on_row.get() && sum.is_none() {
                focus = [ROW, self.list.get(), self.selected.get() as i32];
            }

            parts.extend(list);
            (!is_running).then_some(first)
        } else {
            (!is_running).then(String::new)
        };
        news(RESULTS, results, if focus == EDIT { SayKind::News } else { SayKind::Quiet });

        if let Some((copied, _)) = self.copied() {
            let name = sum.as_deref().or_else(|| rows.get(copied).map(|row| row.name()));
            news(COPIED, name.map(|name| format!("Copied {name}")), SayKind::Done);
        }

        let footer = self.footer_height();

        if footer > 0 {
            let keys: Vec<String> = KEYS.split("        ").map(|key| key.replace("  ", " ")).collect();
            let area = Rect::at(0, height - footer, width, footer);
            parts.push(Part::new(FOOTER, WINDOW, Role::Text, keys.join(", "), area));
        }

        Tree { parts, focus: has_keyboard.then_some(focus), line: Some(line), says }
    }

    /// The list and all its rows, the first of which would be in this place
    /// when the list is at its start.
    fn list_parts(&self, rows: &[Row], sum: Option<&str>, first: Rect) -> Vec<Part> {
        let (number, selected, scroll) = (self.list.get(), self.selected.get(), self.scroll.get());
        let in_view = scroll..scroll + self.visible_rows();
        let names: Vec<String> = match sum {
            Some(sum) => vec![format!("{sum}, {ENTER_TO_COPY}")],
            None => rows.iter().map(Row::spoken).collect(),
        };
        let on_screen = names.len().min(self.visible_rows()) as i32;
        let area = Rect { bottom: first.top + on_screen * first.height(), ..first };
        let count = names.len() as i32;
        let items = names.into_iter().enumerate().map(|(at, name)| {
            let top = first.top + (at as i32 - scroll as i32) * first.height();
            let area = Rect::at(first.left, top, first.width(), first.height());
            Part {
                state: State::Chosen(at == selected),
                place: Some((at as i32 + 1, count)),
                is_in_view: in_view.contains(&at),
                takes_focus: sum.is_none(),
                takes_press: true,
                ..Part::new([ROW, number, at as i32], LIST, Role::ListItem, name, area)
            }
        });
        [Part::new(LIST, WINDOW, Role::List, "Results", area)].into_iter().chain(items).collect()
    }

    /// The place in the list of a row that is still there.
    fn row_of(&self, id: Id) -> Option<usize> {
        let count = if self.sum().is_some() { 1 } else { self.rows.borrow().len() };
        let row = usize::try_from(id[2]).ok()?;
        (id[..2] == [ROW, self.list.get()] && row < count).then_some(row)
    }
}

impl Described for Launcher {
    fn access(&self) -> &Access {
        &self.access
    }

    fn describe(&self) -> Tree {
        // SAFETY: it only returns a handle.
        self.tree(unsafe { GetFocus() } == self.window)
    }

    fn act(&self, id: Id, act: Act) -> bool {
        if !self.is_visible.get() {
            return false;
        }

        match (id, act) {
            (SETTINGS, Act::Press) if !self.is_compact() => self.show_settings(),
            (EDIT, Act::Focus) => {
                self.is_on_row.set(false);
                self.take_foreground();
            }
            (EDIT, Act::Write(text)) => {
                self.editor.borrow_mut().set(&text.encode_utf16().collect::<Vec<_>>());
                self.refresh();
            }
            (EDIT, Act::Mark(range)) => self.edit(|editor| {
                editor.move_to(range.start, false);
                editor.move_to(range.end, true);
            }),
            (_, act) => {
                let Some(row) = self.row_of(id) else {
                    return false;
                };

                match act {
                    // As with a click on it.
                    Act::Press => {
                        self.selected.set(row);
                        self.redraw();
                        self.open_selected();
                    }
                    Act::Choose | Act::Focus if self.sum().is_none() => {
                        self.select_by(row as isize - self.selected.get() as isize);

                        if act == Act::Focus {
                            self.take_foreground();
                        }
                    }
                    Act::Choose => {}
                    Act::Reveal => {
                        self.scroll.set(list::reveal(self.scroll.get(), row, self.visible_rows()));
                        self.redraw();
                    }
                    _ => return false,
                }
            }
        }

        true
    }

    fn span(&self, range: Range<usize>) -> Rect {
        let (widths, place) = (self.query_widths(), &self.place);
        let (left, right) = (place.text_left.get(), place.text_right.get());
        let at = |index: usize| {
            let width = widths.get(index).or(widths.last()).copied().unwrap_or_default();
            (left - place.text_scroll.get() + width).clamp(left, right.max(left))
        };
        let top = self.header_top(self.size().1);
        Rect { left: at(range.start), top, right: at(range.end), bottom: top + self.header_height() }
    }

    fn index_at(&self, x: i32) -> usize {
        self.text_index_at(x)
    }
}

#[cfg(test)]
mod tests {
    use glide_core::settings::Settings;

    use super::*;
    use crate::Source;
    use crate::launcher::tests::{launcher, window};
    use crate::layout::Mode;

    const SCREEN: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };

    /// A launcher in its place, open, with twenty folders to choose from.
    fn opened() -> Launcher {
        let it = launcher(Settings::default());
        it.is_visible.set(true);
        it.place_on(SCREEN, 96);
        it
    }

    fn names(tree: &Tree) -> Vec<(Role, &str)> {
        tree.parts.iter().map(|part| (part.role, &*part.name)).collect()
    }

    fn row(tree: &Tree, at: usize) -> &Part {
        tree.parts.iter().filter(|part| part.role == Role::ListItem).nth(at).unwrap()
    }

    /// What is told of the results.
    fn told(it: &Launcher, id: Id) -> Option<(Option<String>, SayKind)> {
        let tree = it.tree(true);
        let saying = tree.says.into_iter().find(|saying| saying.id == id)?;
        Some((saying.text, saying.kind))
    }

    fn news(text: &str) -> Option<(Option<String>, SayKind)> {
        Some((Some(text.to_owned()), SayKind::News))
    }

    #[test]
    fn every_result_is_there_also_those_out_of_view() {
        let it = opened();
        let tree = it.tree(true);
        let mut expected = vec![
            (Role::Window, "Glide"),
            (Role::Edit, "Search files and apps"),
            (Role::Button, "Options"),
            (Role::List, "Results"),
        ];
        assert_eq!(names(&tree)[..4], expected);
        expected = vec![(Role::Text, "Enter Open, Ctrl+Enter Open folder, Tab Browse, F2 Actions")];
        assert_eq!(names(&tree)[24..], expected);

        let first = row(&tree, 0);
        assert_eq!(first.name, r"0, folder, Open in Explorer, C:\work\0");
        assert_eq!((first.place, &first.state), (Some((1, 20)), &State::Chosen(true)));
        assert_eq!((first.parent, first.area), (LIST, Rect::at(0, 60, it.size().0, 50)));
        assert_eq!(row(&tree, 1).state, State::Chosen(false));
        assert_eq!([8, 9].map(|at| row(&tree, at).is_in_view), [true, false]);

        it.scroll_by(3);
        let tree = it.tree(true);
        assert_eq!([2, 3, 11, 12].map(|at| row(&tree, at).is_in_view), [false, true, true, false]);
        assert_eq!(row(&tree, 3).area.top, 60);

        let mut ids: Vec<Id> = tree.parts.iter().map(|part| part.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), tree.parts.len());
    }

    #[test]
    fn the_first_result_is_told_with_their_number() {
        let it = opened();
        assert_eq!(told(&it, RESULTS), news(r"0, folder, Open in Explorer, C:\work\0, 1 of 20"));

        // The rows on screen are those of the text before.
        it.searches.is_running.set(true);
        assert_eq!(told(&it, RESULTS), Some((None, SayKind::News)));
        it.searches.is_running.set(false);

        it.set_rows(Vec::new());
        assert_eq!(told(&it, RESULTS), news(""));
        it.editor.borrow_mut().set(&[0x7A]);
        assert_eq!(told(&it, RESULTS), news("No matches"));
        assert_eq!(names(&it.tree(true))[3..], [(Role::Text, "No matches")]);
    }

    #[test]
    fn a_sum_is_a_list_of_one() {
        let it = opened();
        it.editor.borrow_mut().set(&"1+2".encode_utf16().collect::<Vec<_>>());
        it.refresh();
        let tree = it.tree(true);
        assert_eq!(names(&tree)[3..], [(Role::List, "Results"), (Role::ListItem, "3, Enter to copy")]);
        assert_eq!((row(&tree, 0).place, &row(&tree, 0).state), (Some((1, 1)), &State::Chosen(true)));
        assert_eq!(told(&it, RESULTS), news("3, Enter to copy"));
    }

    #[test]
    fn messages_are_there_and_told() {
        let it = opened();
        it.notice.replace(Some("Alt+Space is taken. Choose another.".into()));
        it.filter.replace(Some("Documents".into()));
        let tree = it.tree(true);
        // Without a text there is no filter on screen.
        assert_eq!(names(&tree)[3], (Role::Text, "Alt+Space is taken. Choose another."));
        assert_eq!(tree.find(NOTICE).unwrap().area.top, 60);
        assert_eq!(row(&tree, 0).area.top, 110);
        assert_eq!(told(&it, NOTICE), news("Alt+Space is taken. Choose another."));
        assert_eq!(told(&it, FILTER), None);

        it.editor.borrow_mut().set(&[0x7A]);
        assert_eq!(names(&it.tree(true))[2], (Role::Text, "Filter: Documents"));
        assert_eq!(told(&it, FILTER), news("Filter: Documents"));
    }

    #[test]
    fn a_scan_says_what_it_goes_through() {
        let source = Source::Folder { root: r"C:\none".into(), most: 1, is_chosen: true };
        let it = Launcher::new(window(Rect::at(0, 0, 100, 100)), Settings::default(), source).unwrap();
        assert_eq!(names(&it.tree(true))[3..], [(Role::Text, r"Indexing C:\none")]);
        assert_eq!(told(&it, RESULTS), news(r"Indexing C:\none"));
    }

    #[test]
    fn a_bar_has_neither_button_nor_keys_and_says_nothing_at_rest() {
        let it = opened();
        it.place.mode.set(Mode::Explorer);
        let roles: Vec<Role> = it.tree(true).parts.iter().map(|part| part.role).collect();
        assert_eq!(roles[..4], [Role::Window, Role::Edit, Role::List, Role::ListItem]);
        assert_eq!(roles.last(), Some(&Role::ListItem));

        it.is_docked.set(true);
        it.rest();
        let tree = it.tree(true);
        assert_eq!(names(&tree)[1..], [(Role::Edit, "Search files and apps")]);
        assert_eq!(tree.focus, None);
    }

    #[test]
    fn the_keys_go_to_a_row_and_back_to_the_text() {
        let it = opened();
        let focus = || it.tree(true).focus.unwrap();
        assert_eq!((focus(), it.tree(false).focus), (EDIT, None));

        it.select_by(2);
        assert_eq!(focus(), row(&it.tree(true), 2).id);
        // The focus says it.
        assert_eq!(told(&it, RESULTS).unwrap().1, SayKind::Quiet);

        it.on_char(b'1'.into());
        assert_eq!((focus(), told(&it, RESULTS).unwrap().1), (EDIT, SayKind::News));
        it.select_by(1);
        it.clear();
        assert_eq!(focus(), EDIT);
    }

    #[test]
    fn a_new_list_has_other_rows() {
        let it = opened();
        let before = row(&it.tree(true), 0).id;
        it.set_rows(it.rows().to_vec());
        assert_ne!(row(&it.tree(true), 0).id, before);
        assert!(!it.act(before, Act::Choose));
        assert!(!it.act(before, Act::Press));
    }

    #[test]
    fn the_text_has_its_caret_and_can_be_written() {
        let it = opened();
        assert!(it.act(EDIT, Act::Write("a b".into())));
        let tree = it.tree(true);
        assert_eq!(tree.find(EDIT).unwrap().state, State::Value("a b".into()));
        let line = Line { text: "a b".encode_utf16().collect(), caret: 3, anchor: 3 };
        assert_eq!(tree.line, Some(line.clone()));

        assert!(it.act(EDIT, Act::Mark(0..2)));
        assert_eq!(it.tree(true).line, Some(Line { caret: 2, anchor: 0, ..line }));

        // As painted.
        it.place.text_left.set(50);
        it.place.text_right.set(500);
        let all = it.span(0..3);
        assert!(it.span(0..1).width() < all.width() && all.height() > 0);
        assert_eq!([all.left, all.right].map(|x| it.index_at(x)), [0, 3]);
    }

    #[test]
    fn a_row_can_be_chosen_and_brought_into_view() {
        let it = opened();
        let id = |at| row(&it.tree(true), at).id;
        assert!(it.act(id(15), Act::Reveal));
        assert_eq!((it.selected.get(), it.scroll.get()), (0, 7));
        assert!(it.act(id(12), Act::Choose));
        assert_eq!((it.selected.get(), it.scroll.get(), it.tree(true).focus), (12, 7, Some(id(12))));
        assert!(!it.act(id(12), Act::Switch) && !it.act(FOOTER, Act::Focus));

        // Nothing is done in a window that is not there.
        it.is_visible.set(false);
        assert!(!it.act(id(3), Act::Choose) && !it.act(EDIT, Act::Write("x".into())));
    }

    #[test]
    fn a_copied_row_is_told_by_name() {
        let it = opened();
        assert_eq!(told(&it, COPIED), None);
        it.select_by(4);
        it.say_copied();
        assert_eq!(told(&it, COPIED), Some((Some("Copied 4".into()), SayKind::Done)));
    }
}
