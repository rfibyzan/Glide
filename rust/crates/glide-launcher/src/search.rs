//! From the text in the search line to the rows of the list. Searching never
//! holds up the window: each search has a thread of its own and is called off
//! by the next key.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use glide_core::commands::{self, Command};
use glide_core::index::search::{self, SearchError};
use glide_core::priority::Priorities;
use glide_core::store::Store;
use glide_core::{browse, calculator, folders, intent, recent};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::launcher::{Launcher, WM_ANSWER};
use crate::rows::{self, Row};
use crate::{Source, dialog, explorer, log};

const MOST: usize = 100;

pub(crate) enum Answer {
    Rows { search: u64, rows: Vec<Row> },
    Scanned(Store),
}

/// Brings answers from other threads to the window's.
#[derive(Clone)]
struct Reply {
    channel: Sender<Answer>,
    /// The window's handle, as a number that may go to another thread.
    window: isize,
}

impl Reply {
    fn send(&self, answer: Answer) {
        if self.channel.send(answer).is_ok() {
            // SAFETY: the message carries nothing, and a window that is gone
            // makes the call fail.
            let _ =
                unsafe { PostMessageW(Some(HWND(self.window as *mut _)), WM_ANSWER, WPARAM(0), LPARAM(0)) };
        }
    }
}

/// What is searched, and the search that runs.
pub(crate) struct Searches {
    indexes: RefCell<Arc<[PathBuf]>>,
    /// Whether to look for index files the service writes later.
    awaits_index: bool,
    looked_at: Cell<Option<Instant>>,
    store: RefCell<Option<Arc<Store>>>,
    /// The folder being scanned, for the message on screen.
    scanned: Option<PathBuf>,

    answers: Receiver<Answer>,
    reply: Reply,
    /// The number of the last search; only its answer counts.
    current: Cell<u64>,
    cancel: RefCell<Option<Arc<AtomicBool>>>,
    pub(crate) is_running: Cell<bool>,
    /// Enter was pressed before the rows were there.
    pub(crate) open_when_done: Cell<bool>,
    last_key: Cell<Option<Instant>>,
    shares: Shares,
}

impl Searches {
    pub(crate) fn new(window: HWND, source: Source) -> Self {
        let (channel, answers) = mpsc::channel();
        let reply = Reply { channel, window: window.0 as isize };
        let (mut indexes, mut store, mut scanned) = (Vec::new(), None, None);
        let mut awaits_index = false;

        match source {
            Source::Indexes(files) => indexes = files,
            Source::Paths(paths) => store = Some(Arc::new(paths)),
            Source::Folder { root, most, is_chosen } => {
                awaits_index = !is_chosen;
                scanned = Some(root.clone());
                scan(root, most, reply.clone());
            }
        }

        Self {
            indexes: RefCell::new(indexes.into()),
            awaits_index,
            looked_at: Cell::new(None),
            store: RefCell::new(store),
            scanned,
            answers,
            reply,
            current: Cell::new(0),
            cancel: RefCell::default(),
            is_running: Cell::new(false),
            open_when_done: Cell::new(false),
            last_key: Cell::new(None),
            shares: Shares::default(),
        }
    }

    fn indexes(&self) -> Arc<[PathBuf]> {
        const LOOK_EVERY: Duration = Duration::from_secs(3);

        let is_due = self.looked_at.get().is_none_or(|last| last.elapsed() >= LOOK_EVERY);

        if self.awaits_index && is_due && self.indexes.borrow().is_empty() {
            self.looked_at.set(Some(Instant::now()));
            self.indexes.replace(folders::installed_indexes().into());
        }

        self.indexes.borrow().clone()
    }

    /// Whether there is anything to search yet.
    pub(crate) fn is_ready(&self) -> bool {
        self.store.borrow().is_some() || !self.indexes().is_empty()
    }

    /// What is on screen while there is nothing to search.
    pub(crate) fn progress(&self) -> String {
        self.scanned.as_ref().map_or("Indexing".to_owned(), |root| format!("Indexing {}", root.display()))
    }

    /// Calls off the search that runs. Its answer, should it still come, is for
    /// a number that no longer counts.
    pub(crate) fn stop(&self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }

        self.current.set(self.current.get() + 1);
        self.is_running.set(false);
        self.open_when_done.set(false);
    }

    /// Searches once `pause` has passed without another key.
    fn start(
        &self,
        pause: Duration,
        search: impl FnOnce(&AtomicBool) -> Result<Vec<Row>, SearchError> + Send + 'static,
    ) {
        let number = self.current.get();
        let cancel = Arc::new(AtomicBool::new(false));
        let reply = self.reply.clone();
        self.cancel.replace(Some(cancel.clone()));
        self.is_running.set(true);

        let started = thread::Builder::new().name("Search".to_owned()).spawn(move || {
            thread::sleep(pause);

            if cancel.load(Ordering::Relaxed) {
                return;
            }

            // The window waits for an answer, so a failed search gives one too.
            let rows = match search(&cancel) {
                Ok(rows) => rows,
                Err(SearchError::Cancelled) => return,
                Err(SearchError::Io(error)) => {
                    log::write(format_args!("search failed: {error}"));
                    Vec::new()
                }
            };

            reply.send(Answer::Rows { search: number, rows });
        });

        if let Err(error) = started {
            log::write(format_args!("search could not be started: {error}"));
            self.reply.send(Answer::Rows { search: number, rows: Vec::new() });
        }
    }
}

fn scan(root: PathBuf, most: usize, reply: Reply) {
    let started = thread::Builder::new().name("Folder scan".to_owned()).spawn({
        let reply = reply.clone();
        move || {
            let store = Store::scan(&root, most).unwrap_or_else(|error| {
                log::write(format_args!("scan of {} failed: {error}", root.display()));
                Store::default()
            });
            reply.send(Answer::Scanned(store));
        }
    });

    if started.is_err() {
        reply.send(Answer::Scanned(Store::default()));
    }
}

/// Whether network folders exist, remembered for a moment: every key typed
/// asks about the same few, and each answer can take a while.
#[derive(Default)]
struct Shares(RefCell<HashMap<String, (Instant, bool)>>);

impl Shares {
    fn is_directory(&self, path: &str) -> bool {
        const KEEP: Duration = Duration::from_secs(15);
        const MOST: usize = 64;

        if !path.starts_with(r"\\") {
            return Path::new(path).is_dir();
        }

        let known = self.0.borrow().get(path).copied();

        if let Some((asked, exists)) = known
            && asked.elapsed() < KEEP
        {
            return exists;
        }

        let asked = Instant::now();
        let exists = Path::new(path).is_dir();
        let mut known = self.0.borrow_mut();

        if known.len() >= MOST {
            known.clear();
        }

        known.insert(path.to_owned(), (asked, exists));
        exists
    }
}

impl Launcher {
    /// Shows what fits the text in the search line, now or when a search has
    /// found it.
    pub(crate) fn refresh(&self) {
        // Keys closer together than this are one burst of typing, in which
        // every search would be called off by the next key.
        const BURST: Duration = Duration::from_millis(150);
        const PAUSE: Duration = Duration::from_millis(60);

        let query = self.editor.borrow().text();

        // Text in a resting bar means that the user types into it, however the
        // keys got here.
        if self.is_docked.get() && self.is_passive.get() && !query.is_empty() {
            self.is_passive.set(false);
            self.capture_owner();
        }

        self.searches.stop();
        self.is_on_row.set(false);
        self.filter.take();
        self.sum.replace(calculator::answer(&query).map(Rc::from));

        if query.is_empty() {
            self.set_rows(self.rows_at_rest());
            return;
        }

        if self.sum.borrow().is_some() {
            self.set_rows(Vec::new());
            return;
        }

        let settings = self.settings();
        let shares = &self.searches.shares;
        let is_directory = |path: &str| shares.is_directory(path);
        let intent = intent::parse(&query, &settings.search_filters, &settings.web_searches, &is_directory);

        if intent.kind != intent::Kind::Browse {
            self.filter.replace(intent.filter_name.as_deref().map(Rc::from));
        }

        if intent.kind == intent::Kind::Web {
            self.set_rows(vec![Row::web(&intent)]);
            return;
        }

        let last = self.searches.last_key.replace(Some(Instant::now()));
        let pause = if last.is_some_and(|last| last.elapsed() < BURST) { PAUSE } else { Duration::ZERO };

        if let Some(folder) = intent.folder.filter(|_| intent.kind == intent::Kind::Browse) {
            let show_hidden = !settings.file_search.hide_system_and_hidden;
            self.searches.start(pause, move |cancel| {
                let found = browse::list(&folder, &intent.text, MOST, show_hidden, cancel)?;
                Ok(found.into_iter().map(Row::from).collect())
            });
        } else {
            let mut commands = commands::built_in();
            commands.extend(settings.custom_commands.iter().map(|command| Command {
                title: command.title.clone(),
                target: command.target.clone(),
                keywords: &[],
                arguments: command.arguments.clone(),
            }));

            let search = Search {
                indexes: self.searches.indexes(),
                store: self.searches.store.borrow().clone(),
                priorities: self.priorities.borrow().clone(),
                recent: self.history.borrow().items().to_vec(),
                bookmarks: self.bookmarks.borrow().items().to_vec(),
                commands,
                // Offered when nothing else is found.
                web: settings
                    .web_searches
                    .first()
                    .map(|web| Row::web(&intent::on_the_web(web, query.trim()))),
                text: intent.text,
                constraints: intent.constraints,
            };
            self.searches.start(pause, move |cancel| search.run(cancel));
        }

        // The new text shows now; the rows follow.
        self.fit_window(false);
        self.redraw();
    }

    /// The rows for an empty search line. They need no search, and the folders
    /// open in Explorer can only be asked for on this thread.
    fn rows_at_rest(&self) -> Vec<Row> {
        let has_dialog = self.dialog.get().is_some_and(|dialog| dialog::is_window(dialog.window));
        let opened = if has_dialog { explorer::open_folders() } else { Vec::new() };
        let recent = self.history.borrow().items().to_vec();
        let (rows, gone) = rows::at_rest(&opened, &recent, MOST);

        for path in gone {
            if let Err(error) = self.history.borrow_mut().remove(&path) {
                log::write(format_args!("history could not be saved: {error}"));
            }
        }

        if !rows.is_empty() {
            return rows;
        }

        let priorities = self.priorities.borrow().clone();
        let indexes = self.searches.indexes();
        let found = if !indexes.is_empty() {
            search::search(&indexes, "", MOST, None, &priorities, &AtomicBool::new(false)).unwrap_or_default()
        } else {
            let store = self.searches.store.borrow().clone();
            store.map(|store| store.search("", MOST, &priorities)).unwrap_or_default()
        };
        found.into_iter().map(Row::from).collect()
    }

    /// Something came through the channel.
    pub(crate) fn on_answer(&self) {
        while let Ok(answer) = self.searches.answers.try_recv() {
            match answer {
                Answer::Scanned(store) => {
                    log::write(format_args!("{} paths found without an index", store.len()));
                    self.searches.store.replace(Some(Arc::new(store)));
                    self.refresh();
                }
                Answer::Rows { search, rows } if search == self.searches.current.get() => {
                    self.searches.cancel.take();
                    self.searches.is_running.set(false);
                    self.set_rows(rows);

                    // Enter opens the first row for the text it was pressed
                    // on, not for what was on screen then.
                    if self.searches.open_when_done.take() {
                        self.open_selected();
                    }
                }
                Answer::Rows { .. } => {}
            }
        }
    }

    pub(crate) fn set_rows(&self, rows: Vec<Row>) {
        self.rows.replace(rows.into());
        self.list.set(self.list.get() + 1);
        self.selected.set(0);
        self.scroll.set(0);
        self.copied.set(None);
        self.fit_window(false);
        self.redraw();
    }

    /// An empty search line and no rows.
    pub(crate) fn clear(&self) {
        self.searches.stop();
        self.editor.borrow_mut().set(&[]);
        self.rows.replace(Rc::default());
        self.list.set(self.list.get() + 1);
        self.is_on_row.set(false);
        self.selected.set(0);
        self.scroll.set(0);
        self.copied.set(None);
        self.sum.take();
        self.filter.take();
    }
}

/// All that a search for files needs, to be taken to its thread.
struct Search {
    indexes: Arc<[PathBuf]>,
    store: Option<Arc<Store>>,
    priorities: Arc<Priorities>,
    recent: Vec<String>,
    bookmarks: Vec<String>,
    commands: Vec<Command>,
    web: Option<Row>,
    text: String,
    constraints: Option<glide_core::constraints::Constraints>,
}

impl Search {
    fn run(self, cancel: &AtomicBool) -> Result<Vec<Row>, SearchError> {
        let (text, constraints, priorities) = (&*self.text, self.constraints.as_ref(), &*self.priorities);

        let found = match (&self.store, constraints) {
            _ if !self.indexes.is_empty() => {
                search::search(&self.indexes, text, MOST, constraints, priorities, cancel)?
            }
            (Some(store), None) => store.search(text, MOST, priorities),
            (Some(store), Some(rules)) => {
                let mut found = store.search(text, MOST * 4, priorities);
                found.retain(|row| rules.accepts(&row.path, row.is_directory));
                found.truncate(MOST);
                found
            }
            (None, _) => Vec::new(),
        };

        let found = recent::apply(found, &self.recent, text, MOST, constraints, priorities);
        let mut rows: Vec<Row> = found.into_iter().map(Row::from).collect();

        // Whoever filters wants files and nothing else.
        if constraints.is_none() {
            rows = rows::with_extras(rows, text, &self.commands, &self.bookmarks, MOST);

            if rows.is_empty() {
                rows.extend(self.web);
            }
        }

        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glide_core::constraints::Constraints;
    use glide_core::settings::{FileSearch, WebSearch};

    use crate::rows::Kind;

    fn search(text: &str, constraints: Option<Constraints>) -> Search {
        let store = Store::parse("C:\\work\\report.txt\nC:\\work\\report.pdf\nC:\\work\\reports\\\n");
        let web = WebSearch { name: "G".into(), url: "https://g/?q={query}".into(), ..Default::default() };

        Search {
            indexes: Arc::default(),
            store: Some(Arc::new(store)),
            priorities: Arc::new(Priorities::new(&FileSearch::default())),
            recent: vec![r"C:\work\report.pdf".to_owned()],
            bookmarks: vec![r"X:\report card".to_owned()],
            commands: commands::built_in(),
            web: Some(Row::web(&intent::on_the_web(&web, text))),
            text: text.to_owned(),
            constraints,
        }
    }

    fn names(search: Search) -> Vec<(Kind, String)> {
        let rows = search.run(&AtomicBool::new(false)).unwrap();
        rows.iter().map(|row| (row.kind, row.name().to_owned())).collect()
    }

    #[test]
    fn a_plain_search_adds_bookmarks_and_puts_opened_files_first() {
        let expected = [
            (Kind::Bookmark, "report card"),
            (Kind::Found, "report.pdf"),
            (Kind::Found, "reports"),
            (Kind::Found, "report.txt"),
        ];
        assert_eq!(names(search("report", None)), expected.map(|(kind, name)| (kind, name.to_owned())));
        assert_eq!(names(search("recycle", None)), [(Kind::Command, "Recycle Bin".to_owned())]);
    }

    #[test]
    fn a_filter_leaves_only_files_and_nothing_found_offers_the_web() {
        let folders = Constraints::new(true, false, &[] as &[&str], None);
        assert_eq!(names(search("report", folders)), [(Kind::Found, "reports".to_owned())]);
        assert_eq!(names(search("zzz", None)), [(Kind::Web, "Search G for “zzz”".to_owned())]);

        let none = Constraints::new(false, true, &["exe"], None);
        assert!(names(search("report", none)).is_empty());
    }

    #[test]
    fn a_search_waits_for_its_turn_and_a_stopped_one_does_not_count() {
        let searches = Searches::new(HWND::default(), Source::Paths(Store::default()));
        let answer = || searches.answers.recv_timeout(Duration::from_secs(5));

        searches.start(Duration::from_millis(50), |_| Ok(vec![]));
        searches.stop();
        searches.start(Duration::ZERO, |_| Err(SearchError::Io(std::io::Error::other("broken"))));

        assert!(searches.is_running.get());
        let Ok(Answer::Rows { search, rows }) = answer() else { panic!("no answer") };
        assert_eq!((search, rows.len()), (searches.current.get(), 0));
        assert!(searches.answers.recv_timeout(Duration::from_millis(100)).is_err());
    }
}
