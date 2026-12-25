//! Replays what `tests/Glide.Parity` recorded of the C# launcher's logic.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::AtomicBool;

use glide_core::editor::LineEditor;
use glide_core::motion::{self, Refusal, Swap, Tick};
use glide_core::palette::{Palette, Touch, mix};
use glide_core::path_list::PathList;
use glide_core::placement::{self, Rect};
use glide_core::priority::Priorities;
use glide_core::reading::{self, Unit};
use glide_core::settings::{FileSearch, Placement, Settings};
use glide_core::shortcut::Shortcut;
use glide_core::store::Store;
use glide_core::{browse, calculator, commands, list};
use serde::Deserialize;

#[derive(Deserialize)]
struct Cases {
    calculator: Vec<CalculatorCase>,
    commands: Vec<CommandCase>,
    shortcuts: Vec<ShortcutCase>,
    palettes: Vec<PaletteCase>,
    mixes: Vec<MixCase>,
    placements: Vec<PlacementCase>,
    editor: Vec<Vec<Edit>>,
    settings: Vec<SettingsCase>,
    lists: Vec<ListCase>,
    names: Vec<String>,
    folder: Vec<Listing>,
    lines: Vec<String>,
    slides: Vec<Slide>,
    covers: Vec<Cover>,
    flashes: Vec<Moment<Flash>>,
    refusals: Vec<Moment<(i32, i32, u32)>>,
    scrolls: Vec<Scroll>,
    scalings: Vec<Scaling>,
    readings: Vec<Reading>,
    follows: Vec<Slide>,
    checks: Vec<Check>,
    store: Vec<Found>,
}

/// Whether the new text is there, its shift and strength, how long that stays,
/// and from when it goes on when it is shown once more.
type Flash = (bool, i32, i32, u32, u32);

#[derive(Deserialize)]
struct CalculatorCase {
    query: String,
    answer: Option<String>,
}

#[derive(Deserialize)]
struct CommandCase {
    query: String,
    titles: Vec<String>,
}

#[derive(Deserialize)]
struct ShortcutCase {
    spec: String,
    modifiers: u32,
    key: u32,
    name: Option<String>,
}

#[derive(Deserialize)]
struct PaletteCase {
    dark: bool,
    colors: Vec<u32>,
    /// Each of them under the pointer and pressed.
    touched: Vec<[u32; 2]>,
}

#[derive(Deserialize)]
struct MixCase {
    over: u32,
    under: u32,
    amount: f64,
    mixed: u32,
}

type Sides = [i32; 4];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlacementCase {
    room: Sides,
    width: i32,
    height: i32,
    custom: bool,
    spot: [f64; 2],
    gap: i32,
    at: i32,
    launcher: Sides,
    inside: Sides,
    below: Sides,
    captured: [f64; 2],
    input_at_bottom: bool,
    rows: i32,
    clamped: [i32; 3],
}

/// Key, text, number, by word, extend; then whether it changed the text, the
/// text, caret, anchor and selected text.
type Edit = (String, String, i64, bool, bool, bool, String, usize, usize, String);

#[derive(Deserialize)]
struct SettingsCase {
    file: String,
    saved: Resaved,
}

#[derive(Deserialize)]
struct Resaved {
    broken: bool,
    file: String,
}

#[derive(Deserialize)]
struct ListCase {
    steps: Vec<String>,
    saved: Option<String>,
}

#[derive(Deserialize)]
struct Slide {
    elapsed: u32,
    right: i32,
    up: i32,
}

#[derive(Deserialize)]
struct Cover {
    marker: i32,
    place: i32,
    size: i32,
    share: i32,
}

/// How much of a box is filled, and of its mark drawn.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Check {
    elapsed: u32,
    on: (i32, i32),
    off: (i32, i32),
    on_again: (i32, i32),
    off_again: (i32, i32),
    times: (u32, u32),
}

/// What is on screen after a while, with movement and without.
#[derive(Deserialize)]
struct Moment<T> {
    elapsed: u32,
    moving: Option<T>,
    still: Option<T>,
}

#[derive(Deserialize)]
struct Scroll {
    visible: usize,
    count: usize,
    first: usize,
    at: usize,
    by: isize,
    track: i32,
    revealed: usize,
    scrolled: usize,
    thumb: Option<(i32, i32)>,
}

/// A range in a text and a number of units; then what is around its start, a
/// step from there, and the range moved.
#[derive(Deserialize)]
struct Reading {
    text: String,
    start: usize,
    end: usize,
    unit: usize,
    count: i32,
    around: (usize, usize),
    step: (usize, i32),
    moved: (usize, usize, i32),
}

#[derive(Deserialize)]
struct Scaling {
    work: Sides,
    dpi: i32,
    fitted: i32,
}

#[derive(Deserialize)]
struct Found {
    query: String,
    limit: usize,
    rows: Vec<(String, i32, bool, Vec<u32>)>,
}

#[derive(Deserialize)]
struct Listing {
    filter: String,
    limit: usize,
    rows: Vec<(String, i32, bool, Vec<u32>)>,
}

static CASES: LazyLock<Cases> = LazyLock::new(|| {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../parity/launcher.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
});

/// An empty folder that goes away with the test.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_calculator_gives_the_same_answers() {
    for case in &CASES.calculator {
        assert_eq!(calculator::answer(&case.query), case.answer, "{:?}", case.query);
    }
}

#[test]
fn a_query_finds_the_same_commands() {
    let mut all = commands::built_in();
    all.push(commands::Command {
        title: "Área Notes".to_owned(),
        target: r"C:\Notes".to_owned(),
        ..Default::default()
    });

    for case in &CASES.commands {
        let titles: Vec<_> = commands::matching(&case.query, &all).into_iter().map(|c| &c.title).collect();
        assert_eq!(titles, case.titles.iter().collect::<Vec<_>>(), "{:?}", case.query);
    }
}

#[test]
fn shortcuts_are_read_and_named_the_same() {
    for case in &CASES.shortcuts {
        let shortcut = Shortcut::from_spec(&case.spec);
        let expected = case.name.is_some().then_some(Shortcut { modifiers: case.modifiers, key: case.key });

        assert_eq!(shortcut, expected, "{}", case.spec);
        assert_eq!(shortcut.map(|shortcut| shortcut.to_string()), case.name);
    }
}

#[test]
fn the_colors_are_the_same() {
    assert_eq!(CASES.palettes.len(), 2);

    for case in &CASES.palettes {
        let colors = Palette::new(case.dark);
        let Palette { background, foot, page, side, card, card_line, button, field, key, tab, track, .. } =
            colors;
        let Palette {
            line, selection, side_selection, lit, border, edge, ink, on_ink, dim, placeholder, ..
        } = colors;
        let first = [background, foot, page, side, card, card_line, button, field, key, tab, track];
        let last = [line, selection, side_selection, lit, border, edge, ink, on_ink, dim, placeholder];
        assert_eq!([&first[..], &last[..]].concat(), case.colors);

        for (&color, &[hovered, pressed]) in case.colors.iter().zip(&case.touched) {
            assert_eq!(color, color % 0x100 * 0x010101);
            assert_eq!(colors.shaded(color, Touch::None), color);
            assert_eq!(colors.shaded(color, Touch::Hovered), hovered);
            assert_eq!(colors.shaded(color, Touch::Pressed), pressed);
        }
    }

    for case in &CASES.mixes {
        assert_eq!(mix(case.over, case.under, case.amount), case.mixed);
    }
}

fn rect([left, top, right, bottom]: Sides) -> Rect {
    Rect { left, top, right, bottom }
}

#[test]
fn windows_go_to_the_same_place() {
    for case in &CASES.placements {
        let room = rect(case.room);
        let (width, height) = (case.width, case.height);
        let spot = Placement { custom: case.custom, x: case.spot[0], y: case.spot[1], ..Default::default() };
        let launcher = placement::launcher(room, &spot, width, height);

        assert_eq!(launcher, rect(case.launcher));
        assert_eq!(placement::inside(room, &spot, width, height), rect(case.inside));
        assert_eq!(placement::below(room, &spot, width, height, case.gap), rect(case.below));
        assert_eq!(placement::capture(room, launcher), (case.captured[0], case.captured[1]));
        assert_eq!(placement::input_at_bottom(&spot), case.input_at_bottom);
        assert_eq!(placement::fit_rows(room.height(), height, case.gap, 3, 9), case.rows);
        assert_eq!(placement::clamp_x(room, case.at, width), case.clamped[0]);
        assert_eq!(placement::clamp_top(room, case.at, height), case.clamped[1]);
        assert_eq!(placement::clamp_bottom(room, case.at, height), case.clamped[2]);
    }
}

#[test]
fn the_text_box_edits_the_same() {
    for steps in &CASES.editor {
        let mut editor = LineEditor::new(24);

        for (key, piece, number, by_word, extend, changed, text, caret, anchor, selected) in steps {
            let units: Vec<u16> = piece.encode_utf16().collect();
            let position = usize::try_from(*number).unwrap_or(0);

            let did = match &**key {
                "insert" => editor.insert(&units),
                "back" => editor.delete_backward(*by_word),
                "delete" => editor.delete_forward(*by_word),
                other => {
                    match other {
                        "move" if *number < 0 => editor.move_left(*by_word, *extend),
                        "move" => editor.move_right(*by_word, *extend),
                        "to" => editor.move_to(position, *extend),
                        "home" => editor.move_to(0, *extend),
                        "end" => editor.move_to(usize::MAX, *extend),
                        "word" => editor.select_word_at(position),
                        "set" => editor.set(&units),
                        _ => editor.select_all(),
                    }
                    false
                }
            };

            assert_eq!(did, *changed, "{key} {piece:?} {number}");
            assert_eq!(editor.text(), *text, "{key} {piece:?} {number}");
            assert_eq!((editor.caret(), editor.anchor()), (*caret, *anchor), "{key} {number} in {text:?}");
            assert_eq!(editor.selected(), *selected);
        }
    }
}

#[test]
fn settings_are_read_and_saved_the_same() {
    let scratch = Scratch::new("settings");
    let file = scratch.0.join("settings.json");
    let kept = scratch.0.join("settings.json.bad");

    for case in &CASES.settings {
        std::fs::write(&file, &case.file).unwrap();
        let settings = Settings::load(&file);
        assert_eq!(std::fs::read_to_string(&kept).ok(), case.saved.broken.then(|| case.file.clone()));

        settings.save(&file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), case.saved.file, "{}", case.file);
        assert_eq!(Settings::load(&file), settings);
        let _ = std::fs::remove_file(&kept);
    }
}

#[test]
fn history_and_bookmarks_are_kept_the_same() {
    let scratch = Scratch::new("lists");
    let file = scratch.0.join("new folder").join("history.json");

    for case in &CASES.lists {
        let mut list = PathList::load(&file);
        assert!(list.items().is_empty());

        for step in &case.steps {
            let path = &step[1..];
            if step.starts_with('+') {
                list.add(path).unwrap()
            } else {
                list.remove(path).unwrap()
            }
            assert_eq!(list.contains(&path.to_uppercase()), step.starts_with('+'));
        }

        assert_eq!(std::fs::read_to_string(&file).ok(), case.saved);
        assert_eq!(PathList::load(&file).items(), list.items());
        let _ = std::fs::remove_file(&file);
    }
}

#[test]
fn a_folder_is_listed_the_same() {
    let scratch = Scratch::new("folder");

    for name in &CASES.names {
        match name.strip_suffix('\\') {
            Some(folder) => std::fs::create_dir(scratch.0.join(folder)).unwrap(),
            None => std::fs::write(scratch.0.join(name), "").unwrap(),
        }
    }

    let folder = format!(r"{}\", scratch.0.canonicalize().unwrap().display()).replace(r"\\?\", "");

    for case in &CASES.folder {
        let rows = browse::list(&folder, &case.filter, case.limit, false, &AtomicBool::new(false)).unwrap();
        let rows: Vec<_> = rows
            .into_iter()
            .map(|row| {
                let name = row.path.strip_prefix(&folder).unwrap().to_owned();
                (name, row.score, row.is_directory, row.positions)
            })
            .collect();
        assert_eq!(rows, case.rows, "{:?}, {}", case.filter, case.limit);
    }
}

#[test]
fn paths_in_memory_are_found_the_same() {
    let store = Store::parse(&CASES.lines.join("\r\n"));
    let priorities = Priorities::new(&FileSearch::default());

    for case in &CASES.store {
        let rows = store.search(&case.query, case.limit, &priorities);
        let rows: Vec<_> =
            rows.into_iter().map(|row| (row.path, row.score, row.is_directory, row.positions)).collect();
        assert_eq!(rows, case.rows, "{:?}, {}", case.query, case.limit);
    }
}

#[test]
fn movements_look_the_same() {
    let thousandths = |value: f64| (value * 1000.0).round_ties_even() as i32;

    for case in &CASES.slides {
        assert_eq!(motion::slide(-20, 1980, case.elapsed), case.right, "{} ms", case.elapsed);
        assert_eq!(motion::slide(342, 38, case.elapsed), case.up, "{} ms", case.elapsed);
    }

    for case in &CASES.follows {
        assert_eq!(motion::follow(-20, 1980, case.elapsed), case.right, "{} ms", case.elapsed);
        assert_eq!(motion::follow(342, 38, case.elapsed), case.up, "{} ms", case.elapsed);
    }

    for case in &CASES.checks {
        let show = |from, is_on| {
            let Tick { fill, mark } = motion::check(from, is_on, case.elapsed);
            (thousandths(fill), thousandths(mark))
        };
        let between = Tick { fill: 0.7, mark: 0.3 };
        assert_eq!(show(Tick::at_rest(false), true), case.on, "{} ms", case.elapsed);
        assert_eq!(show(Tick::at_rest(true), false), case.off, "{} ms", case.elapsed);
        assert_eq!(show(between, true), case.on_again, "{} ms", case.elapsed);
        assert_eq!(show(between, false), case.off_again, "{} ms", case.elapsed);
        assert_eq!((motion::check_ms(true), motion::check_ms(false)), case.times);
    }

    for &Cover { marker, place, size, share } in &CASES.covers {
        assert_eq!(thousandths(motion::cover(marker, place, size)), share, "{marker} over {place}, {size}");
    }

    for case in &CASES.flashes {
        let show = |is_moving| {
            let Swap { is_new, shift, strength } = motion::flash(case.elapsed, is_moving)?;
            let wait = motion::flash_wait(case.elapsed, is_moving);
            let again = motion::flash_again(case.elapsed, is_moving);
            Some((is_new, thousandths(shift), thousandths(strength), wait, again))
        };
        assert_eq!((show(true), show(false)), (case.moving, case.still), "{} ms", case.elapsed);
    }

    for case in &CASES.refusals {
        let show = |is_moving| {
            let Refusal { shift, color } = motion::refusal(case.elapsed, is_moving)?;
            Some((thousandths(shift), thousandths(color), motion::refusal_wait(case.elapsed, is_moving)))
        };
        assert_eq!((show(true), show(false)), (case.moving, case.still), "{} ms", case.elapsed);
    }
}

#[test]
fn lists_scroll_the_same() {
    for case in &CASES.scrolls {
        let &Scroll { visible, count, first, at, by, track, .. } = case;
        assert_eq!(list::reveal(first, at, visible), case.revealed);
        assert_eq!(list::scroll(first, by, visible, count), case.scrolled);
        assert_eq!(list::thumb(track, 24, first, visible, count), case.thumb);
    }
}

#[test]
fn a_text_is_read_in_the_same_steps() {
    for case in &CASES.readings {
        let &Reading { start, end, count, .. } = case;
        let text: Vec<u16> = case.text.encode_utf16().collect();
        let unit = [Unit::Character, Unit::Word, Unit::All][case.unit];
        let around = reading::around(&text, start, unit);
        assert_eq!((around.start, around.end), case.around, "{:?} at {start} by {unit:?}", case.text);
        assert_eq!(reading::step(&text, start, unit, count), case.step);
        let (range, made) = reading::moved(&text, start..end, unit, count);
        assert_eq!((range.start, range.end, made), case.moved);
    }
}

#[test]
fn a_window_that_must_be_seen_whole_gets_the_same_scaling() {
    for case in &CASES.scalings {
        assert_eq!(placement::fit_dpi(rect(case.work), (800, 580), case.dpi), case.fitted);
    }
}
