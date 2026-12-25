//! The ten pages, and the settings while they are being edited.

use glide_core::list;
use glide_core::placement::Rect;
use glide_core::settings::{CustomCommand, Hotkey, SearchFilter, Settings, Theme, WebSearch};
use glide_core::{commands, folders, text};

use super::controls::{Click, Kind, Style, Table};
use super::form::Form;
use super::preview::{self, Preview, Side};
use super::{Options, auto_start};
use crate::layout::{Mode, work_area};
use crate::{gdi, glass, launcher, shell};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Page {
    General,
    Appearance,
    Window,
    Hotkey,
    FileSearch,
    Priorities,
    WebSearch,
    Commands,
    Integration,
    About,
}

/// The pages in their order, with a sign of the icon font each.
pub(super) const PAGES: [(Page, &str, &str); 10] = [
    (Page::General, "\u{E713}", "General"),
    (Page::Appearance, "\u{E790}", "Appearance"),
    (Page::Window, "\u{E7F4}", "Window"),
    (Page::Hotkey, "\u{E765}", "Hotkey"),
    (Page::FileSearch, "\u{E721}", "File Search"),
    (Page::Priorities, "\u{E8CB}", "Priorities"),
    (Page::WebSearch, "\u{E774}", "Web Search"),
    (Page::Commands, "\u{E756}", "Commands"),
    (Page::Integration, "\u{E71B}", "Integration"),
    (Page::About, "\u{E946}", "About"),
];

/// What the pages edit: a copy of the settings, and which part of it is on
/// screen.
pub(super) struct Draft {
    pub(super) settings: Settings,
    pub(super) auto_start: bool,
    /// The window the Window page is about.
    pub(super) tab: Mode,
    pub(super) filter: Place,
    pub(super) site: Place,
    pub(super) command: Place,
}

/// Where a list is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Place {
    pub(super) chosen: usize,
    /// The first row in view.
    pub(super) first: usize,
}

impl Place {
    /// Brings the chosen row into view, with no empty rows below the last one.
    pub(super) fn reveal(&mut self, visible: usize, count: usize) {
        self.chosen = self.chosen.min(count.saturating_sub(1));
        let first = list::reveal(self.first, self.chosen, visible);
        self.first = list::scroll(first, 0, visible, count);
    }
}

impl Draft {
    pub(super) fn new(settings: Settings) -> Self {
        let auto_start = auto_start::is_on();
        let place = Place::default();
        Self { settings, auto_start, tab: Mode::Launcher, filter: place, site: place, command: place }
    }

    fn chosen<T: Listed>(&mut self) -> Option<&mut T> {
        let (items, place) = T::list(self);
        items.get_mut(place.chosen)
    }
}

/// What a text box edits, and how what is typed there is kept.
#[derive(Clone, Copy)]
pub(super) enum Slot {
    AsTyped(fn(&mut Draft) -> Option<&mut String>),
    /// Without the spaces around it.
    Trimmed(fn(&mut Draft) -> Option<&mut String>),
    /// Trimmed, and without the colon it is typed with in a search.
    Keyword(fn(&mut Draft) -> Option<&mut String>),
    /// File extensions with commas between them.
    Extensions(fn(&mut Draft) -> Option<&mut Vec<String>>),
    /// Folders, one per line.
    Lines(fn(&mut Draft) -> &mut Vec<String>),
}

impl Slot {
    pub(super) fn read(self, draft: &mut Draft) -> String {
        match self {
            Self::AsTyped(text) | Self::Trimmed(text) | Self::Keyword(text) => {
                text(draft).cloned().unwrap_or_default()
            }
            Self::Extensions(items) => items(draft).map(|items| items.join(", ")).unwrap_or_default(),
            Self::Lines(items) => items(draft).join("\r\n"),
        }
    }

    pub(super) fn write(self, draft: &mut Draft, typed: &str) {
        let store = |text: Option<&mut String>, typed: &str| {
            if let Some(text) = text {
                *text = typed.to_owned();
            }
        };

        match self {
            Self::AsTyped(text) => store(text(draft), typed),
            Self::Trimmed(text) => store(text(draft), typed.trim()),
            Self::Keyword(text) => store(text(draft), typed.trim().trim_end_matches(':')),
            Self::Extensions(items) => {
                if let Some(items) = items(draft) {
                    let names = typed.split([',', ';', ' ']).filter(|name| !name.is_empty());
                    *items = names.map(|name| text::lower(name.trim_start_matches('.'))).collect();
                }
            }
            Self::Lines(items) => {
                let lines = typed.split(['\r', '\n']).map(str::trim).filter(|line| !line.is_empty());
                *items(draft) = lines.map(str::to_owned).collect();
            }
        }
    }

    pub(super) fn has_lines(self) -> bool {
        matches!(self, Self::Lines(_))
    }
}

/// An entry of a list that the user can add to.
trait Listed: Sized + 'static {
    const COLUMNS: [(&'static str, f64); 3];
    /// How many rows are in view.
    const ROWS: usize;
    /// Whether the order means something.
    const HAS_ORDER: bool;

    /// The entries, and which of them are chosen and in view.
    fn list(draft: &mut Draft) -> (&mut Vec<Self>, &mut Place);
    fn cells(&self) -> [String; 3];
    /// What Add adds.
    fn sample() -> Self;
}

impl Listed for SearchFilter {
    const COLUMNS: [(&'static str, f64); 3] = [("Keyword", 0.18), ("Name", 0.27), ("Finds", 0.55)];
    const ROWS: usize = 4;
    const HAS_ORDER: bool = true;

    fn list(draft: &mut Draft) -> (&mut Vec<Self>, &mut Place) {
        (&mut draft.settings.search_filters, &mut draft.filter)
    }

    fn cells(&self) -> [String; 3] {
        let finds = match self {
            _ if self.folders_only => "folders".to_owned(),
            _ if self.extensions.is_empty() => "files".to_owned(),
            _ => self.extensions.join(", "),
        };
        [format!("{}:", self.keyword), self.name.clone(), finds]
    }

    fn sample() -> Self {
        Self {
            keyword: "new".to_owned(),
            name: "New filter".to_owned(),
            extensions: vec!["txt".to_owned()],
            ..Self::default()
        }
    }
}

impl Listed for WebSearch {
    const COLUMNS: [(&'static str, f64); 3] = [("Keyword", 0.16), ("Name", 0.24), ("URL", 0.60)];
    const ROWS: usize = 6;
    const HAS_ORDER: bool = true;

    fn list(draft: &mut Draft) -> (&mut Vec<Self>, &mut Place) {
        (&mut draft.settings.web_searches, &mut draft.site)
    }

    fn cells(&self) -> [String; 3] {
        [self.keyword.clone(), self.name.clone(), self.url.clone()]
    }

    fn sample() -> Self {
        Self {
            keyword: "new".to_owned(),
            name: "New site".to_owned(),
            url: "https://example.com/search?q={query}".to_owned(),
        }
    }
}

impl Listed for CustomCommand {
    const COLUMNS: [(&'static str, f64); 3] =
        [("Name", 0.28), ("Program, file or URL", 0.47), ("Arguments", 0.25)];
    const ROWS: usize = 5;
    const HAS_ORDER: bool = false;

    fn list(draft: &mut Draft) -> (&mut Vec<Self>, &mut Place) {
        (&mut draft.settings.custom_commands, &mut draft.command)
    }

    fn cells(&self) -> [String; 3] {
        [self.title.clone(), self.target.clone(), self.arguments.clone()]
    }

    fn sample() -> Self {
        Self { title: "Notepad".to_owned(), target: "notepad.exe".to_owned(), ..Self::default() }
    }
}

/// Changes a list and shows the page again, with the fields of the entry that
/// is chosen now.
fn change<T: Listed>(it: &Options, change: impl FnOnce(&mut Vec<T>, &mut usize)) {
    let mut draft = it.draft.borrow_mut();
    let (items, place) = T::list(&mut draft);
    change(items, &mut place.chosen);
    place.reveal(T::ROWS, items.len());
    drop(draft);
    it.build();
}

impl Form<'_> {
    /// A list with its buttons. Returns whether an entry is chosen, whose
    /// fields then go below.
    fn list<T: Listed>(&mut self) -> bool {
        self.table(Table {
            columns: T::COLUMNS,
            rows: T::ROWS,
            cells: |draft| T::list(draft).0.iter().map(T::cells).collect(),
            place: |draft| T::list(draft).1,
        });

        let (count, at) = {
            let mut draft = self.it.draft.borrow_mut();
            let (items, place) = T::list(&mut draft);
            (items.len(), place.chosen)
        };
        let when = |is_possible: bool, act: Click| is_possible.then_some(act);
        let mut buttons = vec![
            (
                "Add",
                when(true, |it| {
                    change::<T>(it, |items, at| {
                        items.push(T::sample());
                        *at = items.len() - 1;
                    });
                }),
            ),
            (
                "Remove",
                when(count > 0, |it| {
                    change::<T>(it, |items, at| {
                        if *at < items.len() {
                            items.remove(*at);
                        }
                    });
                }),
            ),
        ];

        // Without an entry to move, there are no buttons for it.
        if T::HAS_ORDER && count > 1 {
            buttons.push((
                "Move up",
                when(at > 0, |it| {
                    change::<T>(it, |items, at| {
                        items.swap(*at, *at - 1);
                        *at -= 1;
                    });
                }),
            ));
            buttons.push((
                "Move down",
                when(at + 1 < count, |it| {
                    change::<T>(it, |items, at| {
                        items.swap(*at, *at + 1);
                        *at += 1;
                    });
                }),
            ));
        }

        self.buttons(&buttons);
        count > 0
    }
}

pub(super) fn fill(page: Page, form: &mut Form) {
    match page {
        Page::General => general(form),
        Page::Appearance => appearance(form),
        Page::Window => window(form),
        Page::Hotkey => hotkey(form),
        Page::FileSearch => file_search(form),
        Page::Priorities => priorities(form),
        Page::WebSearch => web_search(form),
        Page::Commands => own_commands(form),
        Page::Integration => integration(form),
        Page::About => about(form),
    }
}

fn general(form: &mut Form) {
    form.title("General");
    form.check("Start Glide when Windows starts", |draft| &mut draft.auto_start);
    form.check("Show Glide in the notification area", |draft| &mut draft.settings.show_tray_icon);
    form.check("Hide the search window when it loses focus", |draft| {
        &mut draft.settings.hide_when_losing_focus
    });

    form.section("Open folder with");
    form.note("Leave the program empty to open folders in File Explorer. %1 stands for the folder.");
    form.text("Program", Slot::AsTyped(|draft| Some(&mut draft.settings.open_folder_with.path)));
    form.text("Arguments", Slot::AsTyped(|draft| Some(&mut draft.settings.open_folder_with.arguments)));
}

/// The switch for what Windows calls transparency.
pub(super) const GLASS: &str = "Show a blur of what is behind the search window and the bars";

fn appearance(form: &mut Form) {
    form.title("Appearance");
    form.section("Theme");
    form.theme("Use the Windows setting", Theme::System);
    form.theme("Light", Theme::Light);
    form.theme("Dark", Theme::Dark);
    form.section("Glass");
    form.check(GLASS, |draft| &mut draft.settings.glass);

    if !glass::is_possible() {
        form.note(
            "Windows shows no glass now, so they stay solid. It takes Windows 11 22H2 or later, with \
             Transparency effects on and no contrast theme.",
        );
    }

    form.note("The size and place of the search window and the bars are on the Window page.");
}

fn window(form: &mut Form) {
    const SIDES: [[Side; 3]; 2] =
        [[Side::Left, Side::Center, Side::Right], [Side::Top, Side::Middle, Side::Bottom]];

    let it = form.it;
    let mode = it.draft.borrow().tab;
    let scale = |pixels| it.scale(pixels);

    form.title("Window");
    let tabs = form.strip(scale(34));
    form.put(tabs, Kind::Tabs);

    // The picture is of the screen this window is on, at 100% scaling.
    let (screen, dpi) = (work_area(Some(it.window)), it.screen_dpi.get());
    let work = Rect::at(0, 0, (screen.width() * 96 / dpi).max(800), (screen.height() * 96 / dpi).max(500));
    let frame = form.strip(scale(250));
    let preview = Preview { mode, frame, dpi: it.dpi.get(), work };
    form.put(frame, Kind::Preview(preview));

    let strip = form.strip(scale(32));
    let mut left = strip.left;

    for sides in SIDES {
        for side in sides {
            let size = scale(30);
            form.put(Rect::at(left, strip.top + scale(1), size, size), Kind::Align(side, preview));
            left += size + scale(2);
        }

        left += scale(8);
    }

    let reset = Kind::Button {
        text: "Reset",
        click: |it| {
            let mut draft = it.draft.borrow_mut();
            let mode = draft.tab;
            preview::reset(&mut draft.settings, mode);
        },
        is_primary: false,
        is_enabled: true,
    };
    form.put(Rect { left, right: left + scale(52), ..strip }, reset);
    left += scale(60);

    if mode == Mode::Dialog {
        form.put(Rect { left, right: left + scale(116), ..strip }, Kind::UnderDialog);
        left += scale(124);
    }

    form.put(Rect { left, ..strip }, Kind::Size);
    form.note(match mode {
        Mode::Launcher => {
            "Drag the window to place it and its edges to size it, or use the arrow keys, with Shift for \
             the size. Its place is a share of the screen, so it still fits at another resolution."
        }
        Mode::Explorer => {
            "The bar sits inside the Explorer window and follows it. Drag it to place it and its edges to \
             size it, or use the arrow keys, with Shift for the size."
        }
        Mode::Dialog => {
            "The bar attaches under the Open/Save dialog, or inside it over the file list, and follows it. \
             Drag it to place it and its edges to size it, or use the arrow keys, with Shift for the size."
        }
    });

    let strip = form.strip(scale(28));
    let last_move = Kind::Button {
        text: "Use where it was last moved",
        click: |it| {
            let mut draft = it.draft.borrow_mut();
            let mode = draft.tab;

            if let Some(to) = last_move(mode) {
                preview::use_move(&mut draft.settings, mode, &to);
            }
        },
        is_primary: false,
        is_enabled: last_move(mode).is_some(),
    };
    form.put(Rect { right: strip.left + scale(210), ..strip }, last_move);
    form.put(
        Rect { left: strip.left + scale(222), ..strip },
        Kind::Label(Style::SmallLine, "Drag or Alt+arrows: moved until Glide closes.".to_owned()),
    );
}

fn last_move(mode: Mode) -> Option<glide_core::settings::Placement> {
    let mut last = None;
    launcher::with(|launcher| last = launcher.last_move(mode));
    last
}

fn hotkey(form: &mut Form) {
    form.title("Hotkey");
    form.shortcut(
        "Show Glide",
        |draft| draft.settings.hotkey.name(),
        |draft, shortcut| draft.settings.hotkey.set(shortcut),
    );
    form.button("Reset to default", |it| {
        let hotkey = &mut it.draft.borrow_mut().settings.hotkey;
        let Hotkey { modifiers, key, .. } = Hotkey::default();
        (hotkey.modifiers, hotkey.key) = (modifiers, key);
    });
    form.choice(
        "Pressing it while Glide is open",
        &["Hides Glide", "Keeps Glide open"],
        |draft| usize::from(!draft.settings.hotkey.press_again_hides),
        |draft, choice| draft.settings.hotkey.press_again_hides = choice == 0,
    );
    form.check("Ignore the hotkey while a full-screen app is in front", |draft| {
        &mut draft.settings.hotkey.disable_in_full_screen
    });

    form.section("Quick Switch");
    form.shortcut(
        "Jump a dialog to the Explorer folder",
        |draft| draft.settings.integration.quick_switch_hotkey.clone(),
        |draft, shortcut| draft.settings.integration.quick_switch_hotkey = shortcut.to_string(),
    );
    form.note(
        "Registered only while an Open or Save dialog is in front, so the keys keep their meaning everywhere \
         else.",
    );

    form.section("In the search window");
    form.note(
        "Enter open  ·  Ctrl+Enter open folder  ·  Shift+Enter copy path  ·  Ctrl+1…9 open a top result  ·  \
         Tab browse into a folder  ·  F2 actions  ·  Alt+arrows move the window  ·  Esc hide",
    );
}

fn file_search(form: &mut Form) {
    form.title("File Search");
    form.section("Search filters");
    form.note("Type a keyword with a colon, such as doc: report, to search one kind of file.");

    if form.list::<SearchFilter>() {
        form.text_pair(
            ("Keyword", Slot::Keyword(|draft| Some(&mut draft.chosen::<SearchFilter>()?.keyword))),
            ("Name", Slot::AsTyped(|draft| Some(&mut draft.chosen::<SearchFilter>()?.name))),
        );
        form.text(
            "Extensions",
            Slot::Extensions(|draft| Some(&mut draft.chosen::<SearchFilter>()?.extensions)),
        );
        form.choice(
            "Finds",
            &["Files and folders", "Files only", "Folders only"],
            |draft| match draft.chosen::<SearchFilter>() {
                Some(filter) if filter.folders_only => 2,
                Some(filter) if filter.files_only => 1,
                _ => 0,
            },
            |draft, choice| {
                if let Some(filter) = draft.chosen::<SearchFilter>() {
                    (filter.files_only, filter.folders_only) = (choice == 1, choice == 2);
                }
            },
        );
    }

    form.check("Hide system and hidden files when browsing a folder", |draft| {
        &mut draft.settings.file_search.hide_system_and_hidden
    });
}

fn priorities(form: &mut Form) {
    form.title("Priorities");
    form.note("One folder per line. Environment variables such as %USERPROFILE% work.");
    form.lines(
        "High priority: listed first",
        3,
        Slot::Lines(|draft| &mut draft.settings.file_search.high_priority_paths),
    );
    form.lines(
        "Low priority: listed last",
        4,
        Slot::Lines(|draft| &mut draft.settings.file_search.rarely_used_paths),
    );
    form.lines("Never shown", 3, Slot::Lines(|draft| &mut draft.settings.file_search.do_not_index_paths));
}

fn web_search(form: &mut Form) {
    form.title("Web Search");
    form.note(
        "Type the keyword, a space and your search: gg weather. {query} in the URL is replaced by your \
         search. The first site is also offered when nothing on disk matches.",
    );

    if form.list::<WebSearch>() {
        form.text_pair(
            ("Keyword", Slot::Trimmed(|draft| Some(&mut draft.chosen::<WebSearch>()?.keyword))),
            ("Name", Slot::AsTyped(|draft| Some(&mut draft.chosen::<WebSearch>()?.name))),
        );
        form.text("URL", Slot::Trimmed(|draft| Some(&mut draft.chosen::<WebSearch>()?.url)));
    }
}

fn own_commands(form: &mut Form) {
    let built_in: Vec<String> = commands::built_in().into_iter().map(|command| command.title).collect();
    form.title("Commands");
    form.note(format!("Built in: {}. Type a few letters of a name to run it.", built_in.join(", ")));
    form.section("Your commands");

    if form.list::<CustomCommand>() {
        form.text("Name", Slot::AsTyped(|draft| Some(&mut draft.chosen::<CustomCommand>()?.title)));
        form.text(
            "Program, file or URL",
            Slot::Trimmed(|draft| Some(&mut draft.chosen::<CustomCommand>()?.target)),
        );
        form.text("Arguments", Slot::AsTyped(|draft| Some(&mut draft.chosen::<CustomCommand>()?.arguments)));
    }
}

fn integration(form: &mut Form) {
    form.title("Integration");

    form.section("File Explorer");
    form.check("Type in a folder to search", |draft| &mut draft.settings.integration.explorer_type_to_search);
    form.note("A search bar opens inside the window; a folder you pick opens in that same window.");

    form.section("Open and Save dialogs");
    form.check("Keep a search bar under the dialog while it is open", |draft| {
        &mut draft.settings.integration.dialog_search_bar
    });
    form.check("Type in the file list to search", |draft| {
        &mut draft.settings.integration.dialog_type_to_search
    });
    form.check("Send the chosen file or folder to the dialog", |draft| {
        &mut draft.settings.integration.enable_file_dialog_integration
    });
    form.check("Quick Switch to the folder open in Explorer (shortcut on the Hotkey page)", |draft| {
        &mut draft.settings.integration.enable_quick_switch
    });
    form.note("Glide drives Explorer and dialogs from outside; nothing is loaded into other programs.");
}

fn about(form: &mut Form) {
    let (used, private) = shell::memory_in_use();
    form.title("Glide");
    form.note(format!(
        "Version {}. A file search launcher in one small native process.",
        env!("CARGO_PKG_VERSION")
    ));
    form.note(format!("Using {used:.1} MB of memory right now ({private:.1} MB private)."));

    form.section("Files");
    form.button("Open settings folder", |_| {
        launcher::with(|launcher| {
            shell::open(&launcher.settings_folder().to_string_lossy(), "", None);
        });
    });
    form.button("Open index folder", |_| {
        if let Some(folder) = folders::index_folder() {
            shell::open(&folder.to_string_lossy(), "", None);
        }
    });
}

impl Options {
    /// How tall a note is when it is this wide.
    pub(super) fn note_height(&self, text: &str, width: i32) -> i32 {
        gdi::measure(self.window, |canvas| canvas.wrapped_height(&self.fonts().small, text, width))
    }
}
