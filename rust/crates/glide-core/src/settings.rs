//! The parts of `settings.json` a search needs. Reading only: the launcher
//! still writes the file.

use std::io;
use std::path::Path;

use serde::Deserialize;

use crate::text;

pub struct Settings {
    pub file_search: FileSearch,
    pub search_filters: Vec<SearchFilter>,
    pub web_searches: Vec<WebSearch>,
}

pub struct FileSearch {
    pub high_priority_paths: Vec<String>,
    pub normal_priority_paths: Vec<String>,
    pub rarely_used_paths: Vec<String>,
    pub do_not_index_paths: Vec<String>,
}

/// A filter typed as `keyword:`, for example `doc: budget`.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchFilter {
    pub keyword: String,
    pub name: String,
    pub extensions: Vec<String>,
    pub folders_only: bool,
    pub files_only: bool,
}

/// A web search typed as `keyword terms`; `{query}` in the URL marks where the
/// terms go.
#[derive(Clone, Debug, PartialEq)]
pub struct WebSearch {
    pub keyword: String,
    pub name: String,
    pub url: String,
}

impl Settings {
    /// Reads the file. One that is missing or broken means the defaults, and is
    /// left as it is.
    pub fn load(path: &Path) -> Self {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    eprintln!("Glide: error loading settings, using defaults: {error}");
                }

                return Self::default();
            }
        };

        Self::parse(&String::from_utf8_lossy(&bytes)).unwrap_or_else(|error| {
            eprintln!("Glide: settings are not valid JSON, using defaults: {error}");
            Self::default()
        })
    }

    pub fn parse(json: &str) -> serde_json::Result<Self> {
        let stored: Option<Stored> = serde_json::from_str(json.trim_start_matches('\u{feff}'))?;
        Ok(stored.unwrap_or_default().into())
    }
}

impl Default for Settings {
    fn default() -> Self {
        Stored::default().into()
    }
}

impl Default for FileSearch {
    fn default() -> Self {
        StoredFileSearch::default().into()
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Stored {
    file_search: Option<StoredFileSearch>,
    search_filters: Option<Vec<Option<StoredFilter>>>,
    web_searches: Option<Vec<Option<StoredWebSearch>>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StoredFileSearch {
    high_priority_paths: Option<Vec<Option<String>>>,
    normal_priority_paths: Option<Vec<Option<String>>>,
    rarely_used_paths: Option<Vec<Option<String>>>,
    do_not_index_paths: Option<Vec<Option<String>>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StoredFilter {
    keyword: Option<String>,
    name: Option<String>,
    extensions: Option<Vec<Option<String>>>,
    folders_only: bool,
    files_only: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StoredWebSearch {
    keyword: Option<String>,
    name: Option<String>,
    url: Option<String>,
}

// A list the file does not have gets the defaults; an empty list is the user
// turning the feature off and stays empty.
impl From<Stored> for Settings {
    fn from(stored: Stored) -> Self {
        Self {
            file_search: stored.file_search.unwrap_or_default().into(),
            search_filters: stored.search_filters.map_or_else(default_filters, |filters| {
                filters.into_iter().flatten().filter_map(filter).collect()
            }),
            web_searches: stored.web_searches.map_or_else(default_web_searches, |searches| {
                searches.into_iter().flatten().filter_map(web_search).collect()
            }),
        }
    }
}

impl From<StoredFileSearch> for FileSearch {
    fn from(stored: StoredFileSearch) -> Self {
        // Before v0.6.1 the default listed all of Microsoft\Windows, which
        // includes Recent and lifted every shortcut there. Only the Start Menu
        // was meant.
        const OLD_START_MENU: &str = r"%USERPROFILE%\AppData\Roaming\Microsoft\Windows";
        const START_MENU: &str = r"%APPDATA%\Microsoft\Windows\Start Menu";

        let mut normal = paths(
            stored.normal_priority_paths,
            &[
                r"%USERPROFILE%\AppData\Roaming\Microsoft\Internet Explorer",
                START_MENU,
                r"%ProgramData%\Microsoft\Windows\Start Menu",
            ],
        );

        for path in &mut normal {
            if text::eq_ignore_case(path, OLD_START_MENU) {
                *path = START_MENU.to_owned();
            }
        }

        Self {
            high_priority_paths: paths(stored.high_priority_paths, &[]),
            normal_priority_paths: normal,
            rarely_used_paths: paths(
                stored.rarely_used_paths,
                &[
                    r"%SystemDrive%\Windows.old",
                    r"%SystemDrive%\$WINDOWS.~BT",
                    r"%SystemDrive%\$Windows.~WS",
                    r"%ProgramData%",
                    r"%SystemRoot%",
                    r"%USERPROFILE%\AppData",
                    r"%ProgramW6432%",
                    r"%ProgramFiles(x86)%",
                ],
            ),
            do_not_index_paths: paths(
                stored.do_not_index_paths,
                &[r"\$Recycle.Bin", r"\System Volume Information"],
            ),
        }
    }
}

fn paths(stored: Option<Vec<Option<String>>>, defaults: &[&str]) -> Vec<String> {
    stored.map_or_else(|| owned(defaults), |paths| paths.into_iter().flatten().collect())
}

fn owned(items: &[&str]) -> Vec<String> {
    items.iter().map(|&item| item.to_owned()).collect()
}

fn filter(stored: StoredFilter) -> Option<SearchFilter> {
    let keyword = stored.keyword.filter(|keyword| !keyword.trim().is_empty())?;
    let keyword = keyword.trim().trim_end_matches(':').to_owned();

    Some(SearchFilter {
        name: stored.name.unwrap_or_else(|| keyword.clone()),
        keyword,
        extensions: stored.extensions.unwrap_or_default().into_iter().flatten().collect(),
        folders_only: stored.folders_only,
        files_only: stored.files_only,
    })
}

fn web_search(stored: StoredWebSearch) -> Option<WebSearch> {
    let keyword = stored.keyword.filter(|keyword| !keyword.trim().is_empty())?;
    let keyword = keyword.trim().to_owned();

    Some(WebSearch {
        url: stored.url.filter(|url| url.contains("{query}"))?,
        name: stored.name.filter(|name| !name.trim().is_empty()).unwrap_or_else(|| keyword.clone()),
        keyword,
    })
}

fn default_filters() -> Vec<SearchFilter> {
    let by_kind = |keyword: &str, name: &str, folders_only: bool| SearchFilter {
        keyword: keyword.to_owned(),
        name: name.to_owned(),
        extensions: Vec::new(),
        folders_only,
        files_only: !folders_only,
    };
    let by_extension = |keyword: &str, name: &str, extensions: &str| SearchFilter {
        keyword: keyword.to_owned(),
        name: name.to_owned(),
        extensions: extensions.split(' ').map(str::to_owned).collect(),
        folders_only: false,
        files_only: false,
    };

    vec![
        by_kind("folder", "Folders", true),
        by_kind("file", "Files", false),
        by_extension("doc", "Documents", "doc docx pdf txt rtf odt md xls xlsx csv ods ppt pptx odp epub"),
        by_extension("pic", "Pictures", "jpg jpeg png gif bmp webp svg ico tif tiff heic psd raw"),
        by_extension("audio", "Audio", "mp3 wav flac aac ogg m4a wma opus"),
        by_extension("video", "Video", "mp4 mkv avi mov wmv webm flv m4v mpg mpeg"),
        by_extension("zip", "Archives", "zip rar 7z tar gz bz2 xz iso cab"),
        by_extension("app", "Programs", "exe lnk msi bat cmd ps1 appref-ms url"),
        by_extension(
            "code",
            "Source code",
            "cs js ts tsx jsx py java kt c cpp h hpp go rs rb php json xml yml yaml html css sql sh ps1",
        ),
    ]
}

fn default_web_searches() -> Vec<WebSearch> {
    [
        ("gg", "Google", "https://www.google.com/search?q={query}"),
        ("bing", "Bing", "https://www.bing.com/search?q={query}"),
        ("ddg", "DuckDuckGo", "https://duckduckgo.com/?q={query}"),
        ("yt", "YouTube", "https://www.youtube.com/results?search_query={query}"),
        ("wiki", "Wikipedia", "https://en.wikipedia.org/w/index.php?search={query}"),
        ("gh", "GitHub", "https://github.com/search?q={query}"),
        ("maps", "Google Maps", "https://www.google.com/maps/search/{query}"),
    ]
    .map(|(keyword, name, url)| WebSearch {
        keyword: keyword.to_owned(),
        name: name.to_owned(),
        url: url.to_owned(),
    })
    .to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_from_before_a_list_existed_gets_the_defaults() {
        let settings = Settings::parse(r#"{ "theme": "dark", "maxResults": 5 }"#).unwrap();

        assert_eq!(settings.search_filters, default_filters());
        assert_eq!(settings.web_searches, default_web_searches());
        assert_eq!(settings.file_search.rarely_used_paths.len(), 8);
    }

    #[test]
    fn null_means_default_and_an_empty_list_means_off() {
        let settings = Settings::parse(
            "\u{feff}{ \"searchFilters\": [], \"webSearches\": null, \"fileSearch\": { \"doNotIndexPaths\": [], \"normalPriorityPaths\": null } }",
        )
        .unwrap();

        assert!(settings.search_filters.is_empty());
        assert_eq!(settings.web_searches, default_web_searches());
        assert!(settings.file_search.do_not_index_paths.is_empty());
        assert_eq!(settings.file_search.normal_priority_paths.len(), 3);
        assert!(Settings::parse("null").is_ok());
    }

    #[test]
    fn unusable_entries_are_dropped_and_the_rest_tidied() {
        let settings = Settings::parse(
            r#"{
                "searchFilters": [null, { "keyword": " " }, { "keyword": " log: ", "extensions": ["log", null] }],
                "webSearches": [{ "keyword": "x", "url": "https://no-placeholder" }, { "keyword": " so ", "name": "", "url": "https://so/{query}" }],
                "fileSearch": { "normalPriorityPaths": ["%userprofile%\\AppData\\Roaming\\Microsoft\\Windows"] }
            }"#,
        )
        .unwrap();

        assert_eq!(settings.search_filters.len(), 1);
        assert_eq!(settings.search_filters[0].keyword, "log");
        assert_eq!(settings.search_filters[0].name, "log");
        assert_eq!(settings.search_filters[0].extensions, ["log"]);
        assert_eq!(settings.web_searches.len(), 1);
        assert_eq!(settings.web_searches[0].name, "so");
        assert_eq!(settings.file_search.normal_priority_paths, [r"%APPDATA%\Microsoft\Windows\Start Menu"]);
    }

    #[test]
    fn a_broken_file_means_defaults_and_is_left_alone() {
        let path = std::env::temp_dir().join(format!("glide-settings-{}.json", std::process::id()));
        std::fs::write(&path, "{ \"theme\": ").unwrap();

        let settings = Settings::load(&path);

        assert_eq!(settings.search_filters, default_filters());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ \"theme\": ");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(Settings::load(&path).search_filters, default_filters());
    }
}
