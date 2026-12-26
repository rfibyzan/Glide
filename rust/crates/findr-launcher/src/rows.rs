//! What the list shows, and in which order.

use std::path::Path;

use findr_core::commands::{self, Command};
use findr_core::intent::Intent;
use findr_core::scorer::SearchResult;
use findr_core::{drives, text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Found,
    /// A folder open in an Explorer window.
    Opened,
    Recent,
    Bookmark,
    /// `path` is the address to open.
    Web,
    /// `path` is the command's target.
    Command,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub(crate) kind: Kind,
    pub(crate) path: String,
    pub(crate) is_directory: bool,
    /// Shown instead of the file name.
    pub(crate) title: Option<String>,
    /// Offsets in the name, in UTF-16 units, of the letters to light up.
    pub(crate) positions: Vec<u32>,
}

impl From<SearchResult> for Row {
    fn from(found: SearchResult) -> Self {
        let SearchResult { path, is_directory, positions, .. } = found;
        Self { kind: Kind::Found, path, is_directory, title: None, positions }
    }
}

impl Row {
    fn plain(kind: Kind, path: &str, is_directory: bool) -> Self {
        Self { kind, path: path.to_owned(), is_directory, title: None, positions: Vec::new() }
    }

    fn titled(kind: Kind, path: &str, title: String) -> Self {
        Self { title: Some(title), ..Self::plain(kind, path, false) }
    }

    pub(crate) fn web(search: &Intent) -> Self {
        let name = search.filter_name.as_deref().unwrap_or_default();
        let url = search.web_url.as_deref().unwrap_or_default();
        Self::titled(Kind::Web, url, format!("Search {name} for “{}”", search.text))
    }

    /// Whether it stands for a file or folder.
    pub(crate) fn is_file(&self) -> bool {
        !matches!(self.kind, Kind::Web | Kind::Command)
    }

    /// Whether it is a folder. Asks the disk when the row does not know.
    pub(crate) fn is_folder(&self) -> bool {
        self.is_directory || Path::new(&self.path).is_dir()
    }

    /// The first line of the row.
    pub(crate) fn name(&self) -> &str {
        self.title.as_deref().unwrap_or_else(|| name_of(&self.path))
    }

    /// The second line, in the launcher.
    pub(crate) fn details(&self) -> String {
        let place = || folder_of(&self.path);

        match self.kind {
            Kind::Found => place().unwrap_or_default().to_owned(),
            Kind::Opened => format!("Open in Explorer  ·  {}", self.path),
            Kind::Recent => format!("Recent  ·  {}", place().unwrap_or(&self.path)),
            Kind::Bookmark => format!("Bookmark  ·  {}", place().unwrap_or(&self.path)),
            Kind::Web => self.path.clone(),
            Kind::Command => "Command".to_owned(),
        }
    }

    /// What a screen reader says of it. It never asks the disk.
    pub(crate) fn spoken(&self) -> String {
        let is_folder = self.is_file() && (self.is_directory || self.path.ends_with('\\'));
        // The address of a search says no more than its name.
        let details = if self.kind == Kind::Web { "Web".to_owned() } else { self.details() };
        let parts = [self.name(), if is_folder { "folder" } else { "" }, &details.replace("  ·  ", ", ")];
        parts.iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join(", ")
    }

    /// What stands to the right of the name, in a bar.
    pub(crate) fn place(&self) -> &str {
        match self.kind {
            Kind::Web => "Web",
            Kind::Command => "Command",
            _ => folder_of(self.path.trim_end_matches('\\')).unwrap_or_default(),
        }
    }
}

/// The name of a file or folder, or the whole path of a drive or share.
fn name_of(path: &str) -> &str {
    let trimmed = path.trim_end_matches('\\');

    match folder_of(trimmed) {
        Some(_) => text::name_of(trimmed),
        None => path,
    }
}

/// The folder a path is in; none for a drive or a share.
pub(crate) fn folder_of(path: &str) -> Option<&str> {
    let folder = Path::new(path).parent()?.to_str()?;

    // Left with a separator at its end, a folder is its own place.
    if path.ends_with(['\\', '/']) {
        return Some(path.trim_end_matches(['\\', '/']));
    }

    Some(if folder.starts_with(r"\\") { folder.trim_end_matches('\\') } else { folder })
}

/// The rows for files found by a plain query: commands come first, then
/// bookmarks, then the files.
pub(crate) fn with_extras(
    found: Vec<Row>,
    query: &str,
    commands: &[Command],
    bookmarks: &[String],
    limit: usize,
) -> Vec<Row> {
    let commands = commands::matching(query, commands).into_iter();
    let mut rows: Vec<Row> =
        commands.map(|command| Row::titled(Kind::Command, &command.target, command.title.clone())).collect();
    let commands = rows.len();

    rows.extend(
        bookmarks
            .iter()
            .filter(|path| is_named(path, query) && !holds(&found, path))
            .map(|path| Row::plain(Kind::Bookmark, path, drives::is_known_directory(path))),
    );
    rows.extend(found);
    rows.truncate(commands + limit);
    rows
}

/// Whether every word of the query is in the file name.
fn is_named(path: &str, query: &str) -> bool {
    let name = text::lower(text::name_of(path));
    query.split(' ').all(|word| name.contains(&text::lower(word)))
}

fn holds(rows: &[Row], path: &str) -> bool {
    rows.iter().any(|row| text::eq_ignore_case(&row.path, path))
}

/// The rows for an empty query: the folders open in Explorer, when there is a
/// dialog that can go to them, then what was opened lately. Files that are
/// gone are returned as well, to be forgotten.
pub(crate) fn at_rest(opened: &[String], recent: &[String], limit: usize) -> (Vec<Row>, Vec<String>) {
    let mut rows: Vec<Row> = opened.iter().map(|path| Row::plain(Kind::Opened, path, true)).collect();
    let mut gone = Vec::new();

    for path in recent {
        if rows.len() >= limit {
            break;
        }

        if holds(&rows, path) {
            continue;
        }

        if drives::is_known_missing(path) {
            gone.push(path.clone());
        } else {
            rows.push(Row::plain(Kind::Recent, path, drives::is_known_directory(path)));
        }
    }

    (rows, gone)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(path: &str) -> Row {
        Row::plain(Kind::Found, path, false)
    }

    fn shown(rows: &[Row]) -> Vec<(Kind, &str)> {
        rows.iter().map(|row| (row.kind, row.name())).collect()
    }

    #[test]
    fn names_and_folders_are_split_as_dotnet_does() {
        let split = |path: &'static str| (name_of(path), folder_of(path));

        assert_eq!(split(r"C:\a\b.txt"), ("b.txt", Some(r"C:\a")));
        assert_eq!(split(r"C:\b.txt"), ("b.txt", Some(r"C:\")));
        assert_eq!(split(r"C:\"), (r"C:\", None));
        assert_eq!(split(r"C:\a\"), ("a", Some(r"C:\a")));
        assert_eq!(split(r"\\nas\share\b"), ("b", Some(r"\\nas\share")));
        assert_eq!(split(r"\\nas\share"), (r"\\nas\share", None));
    }

    #[test]
    fn rows_say_where_things_are() {
        let details = |kind, path| Row::plain(kind, path, false).details();

        assert_eq!(details(Kind::Found, r"C:\a\b"), r"C:\a");
        assert_eq!(details(Kind::Found, r"C:\"), "");
        assert_eq!(details(Kind::Recent, r"C:\a\b"), r"Recent  ·  C:\a");
        assert_eq!(details(Kind::Recent, r"C:\"), r"Recent  ·  C:\");
        assert_eq!(details(Kind::Bookmark, r"C:\a\b"), r"Bookmark  ·  C:\a");
        assert_eq!(details(Kind::Opened, r"C:\a"), r"Open in Explorer  ·  C:\a");
        assert_eq!(Row::plain(Kind::Opened, r"C:\a\", true).place(), r"C:\");
        assert_eq!(Row::plain(Kind::Opened, r"C:\", true).place(), "");
    }

    #[test]
    fn rows_are_told_with_what_their_icon_shows() {
        let told = |kind, path, is_directory| Row::plain(kind, path, is_directory).spoken();

        assert_eq!(told(Kind::Found, r"C:\a\b.txt", false), r"b.txt, C:\a");
        assert_eq!(told(Kind::Recent, r"C:\a\b", true), r"b, folder, Recent, C:\a");
        assert_eq!(told(Kind::Found, r"C:\", false), r"C:\, folder");
        assert_eq!(Row::titled(Kind::Command, "lock", "Lock".into()).spoken(), "Lock, Command");
        let web = Row::titled(Kind::Web, "https://a.b/?q=x", "Search A for “x”".into());
        assert_eq!(web.spoken(), "Search A for “x”, Web");
    }

    #[test]
    fn commands_and_bookmarks_come_before_files() {
        let commands = commands::built_in();
        let bookmarks =
            [r"X:\Downloads old", r"X:\old\downloads.TXT", r"X:\downloads\other"].map(str::to_owned);
        let files = vec![found(r"x:\OLD\Downloads.txt"), found(r"C:\downloads.log")];

        let rows = with_extras(files.clone(), "Downloads", &commands, &bookmarks, 10);
        let expected = [
            (Kind::Command, "Downloads"),
            (Kind::Bookmark, "Downloads old"),
            (Kind::Found, "Downloads.txt"),
            (Kind::Found, "downloads.log"),
        ];
        assert_eq!(shown(&rows), expected);
        assert_eq!(shown(&with_extras(files.clone(), "Downloads", &commands, &bookmarks, 2)), expected[..3]);
        assert_eq!(with_extras(files.clone(), "zzz", &commands, &bookmarks, 10), files);
        assert_eq!(shown(&with_extras(vec![], "old down", &[], &bookmarks, 10)), expected[1..2]);
    }

    #[test]
    fn at_rest_opened_folders_come_before_recent_files() {
        let here = env!("CARGO_MANIFEST_DIR").to_owned();
        let file = format!(r"{here}\Cargo.toml");
        let gone = format!(r"{here}\gone.txt");
        let share = r"\\nas\share\unknown".to_owned();
        let recent = [gone.clone(), file, here.to_uppercase(), share];

        let (rows, missing) = at_rest(std::slice::from_ref(&here), &recent, 10);
        let expected =
            [(Kind::Opened, "findr-launcher"), (Kind::Recent, "Cargo.toml"), (Kind::Recent, "unknown")];
        assert_eq!(shown(&rows), expected);
        assert_eq!(missing, [gone]);
        assert_eq!(shown(&at_rest(&[here], &recent, 2).0), expected[..2]);

        let (rows, _) = at_rest(&[], &recent, 10);
        assert!(!rows[0].is_directory && rows[1].is_directory && !rows[2].is_directory);
    }
}
