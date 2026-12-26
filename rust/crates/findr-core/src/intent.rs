//! What a typed query asks for: a search, a folder to browse, or a web search.

use crate::constraints::Constraints;
use crate::settings::{SearchFilter, WebSearch};
use crate::text;

/// How many folder names inside one query are looked up on disk.
const MAX_SCOPE_PROBES: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Search the index, possibly with constraints.
    Search,
    /// List a folder typed as a path, filtered by the rest.
    Browse,
    /// Open a web search with the rest.
    Web,
}

#[derive(Debug)]
pub struct Intent {
    pub kind: Kind,
    pub text: String,
    pub constraints: Option<Constraints>,
    pub filter_name: Option<String>,
    pub web_url: Option<String>,
    pub folder: Option<String>,
}

/// Reads a query, in this order: a web keyword followed by terms; a folder
/// path, where `D:\Projects\gl` browses it and `D:\Projects\ report` searches
/// below it; filter tokens such as `doc:` and `ext:pdf,docx` anywhere.
pub fn parse(
    query: &str,
    filters: &[SearchFilter],
    web_searches: &[WebSearch],
    directory_exists: &dyn Fn(&str) -> bool,
) -> Intent {
    if let Some(web) = web(query, web_searches) {
        return web;
    }

    let mut scope = None;
    let mut rest = query;

    if let Some((folder, remainder)) = leading_folder(query, directory_exists) {
        rest = remainder.trim();

        // A path followed directly by a word is navigation, the way Explorer's
        // address bar completes. A space after the path means a search below it.
        if !remainder.contains([' ', ':']) {
            return Intent {
                kind: Kind::Browse,
                text: rest.to_owned(),
                constraints: None,
                filter_name: None,
                web_url: None,
                folder: Some(folder),
            };
        }

        scope = Some(folder);
    }

    let mut folders_only = false;
    let mut files_only = false;
    let mut extensions: Vec<&str> = Vec::new();
    let mut filter_name: Option<String> = None;
    let mut terms: Vec<&str> = Vec::new();

    for token in rest.split(' ').filter(|token| !token.is_empty()) {
        let Some((keyword, value)) = token.split_once(':').filter(|(keyword, _)| !keyword.is_empty()) else {
            terms.push(token);
            continue;
        };

        if keyword.eq_ignore_ascii_case("ext") && !value.is_empty() {
            extensions.extend(value.split([',', ';', '|']).filter(|e| !e.is_empty()));
            filter_name.get_or_insert_with(|| {
                let names: Vec<_> = extensions.iter().map(|e| e.trim_start_matches('.')).collect();
                format!("*.{}", names.join(", *."))
            });
            continue;
        }

        let Some(filter) = filters.iter().find(|f| text::eq_ignore_case(&f.keyword, keyword)) else {
            terms.push(token);
            continue;
        };

        folders_only |= filter.folders_only;
        files_only |= filter.files_only;
        extensions.extend(filter.extensions.iter().map(String::as_str));
        filter_name = Some(match filter_name {
            Some(name) => format!("{name} + {}", filter.name),
            None => filter.name.clone(),
        });

        if !value.is_empty() {
            terms.push(value);
        }
    }

    Intent {
        kind: Kind::Search,
        text: terms.join(" "),
        constraints: Constraints::new(folders_only, files_only, &extensions, scope.as_deref()),
        filter_name,
        web_url: None,
        folder: scope,
    }
}

fn web(query: &str, web_searches: &[WebSearch]) -> Option<Intent> {
    let (keyword, terms) = query.split_once(' ')?;
    let terms = terms.trim();

    if keyword.is_empty() || terms.is_empty() {
        return None;
    }

    let search = web_searches.iter().find(|search| text::eq_ignore_case(&search.keyword, keyword))?;
    Some(on_the_web(search, terms))
}

/// A search for `terms` with the given web search.
pub fn on_the_web(search: &WebSearch, terms: &str) -> Intent {
    Intent {
        kind: Kind::Web,
        text: terms.to_owned(),
        constraints: None,
        filter_name: Some(search.name.clone()),
        web_url: Some(search.url.replace("{query}", &escape(terms))),
        folder: None,
    }
}

/// Percent-encodes everything but letters, digits and `-._~`.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());

    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            escaped.push(byte as char);
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }

    escaped
}

/// Splits off the longest start of the query that names an existing folder.
/// Folder names can hold spaces, so the split is at a backslash and each
/// candidate is looked up.
fn leading_folder<'a>(query: &'a str, directory_exists: &dyn Fn(&str) -> bool) -> Option<(String, &'a str)> {
    let is_drive = matches!(query.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic());
    let is_share = query.starts_with(r"\\") && query.len() > 2;

    if !is_drive && !is_share {
        return None;
    }

    // The whole query is a folder without its last backslash. Not for a share:
    // there every keystroke would ask the network about a new name.
    let trimmed = query.trim_end();
    if !is_share && !trimmed.ends_with('\\') && directory_exists(trimmed) {
        return Some((format!("{trimmed}\\"), ""));
    }

    query
        .rmatch_indices('\\')
        .map(|(at, _)| at)
        .take_while(|&at| at >= 2)
        // \\host\ alone is not a folder, and asking about it waits for name
        // resolution; a share starts at \\host\share\.
        .filter(|&at| !is_share || query[..=at].matches('\\').count() >= 4)
        .take(MAX_SCOPE_PROBES)
        .find(|&at| directory_exists(&query[..=at]))
        .map(|at| (query[..=at].to_owned(), &query[at + 1..]))
}
