//! `settings.json`. Whatever is missing, or `null`, has its default; whatever
//! a hand edit got wrong is put right on loading.

use std::io::{self, ErrorKind};
use std::path::Path;

use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

use crate::shortcut::Shortcut;
use crate::{json, text};

pub const MOST_ROWS: i32 = 9;
pub const FEWEST_ROWS: i32 = 3;
pub const DEFAULT_LAUNCHER_WIDTH: i32 = 680;
pub const MIN_LAUNCHER_WIDTH: i32 = 480;
pub const MIN_BAR_WIDTH: i32 = 300;
pub const MAX_WIDTH: i32 = 1600;

// The order of the fields is their order in the file.

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub hotkey: Hotkey,
    pub theme: Theme,
    /// What is behind the search window and the bars shows through, blurred.
    pub glass: bool,
    pub show_tray_icon: bool,
    pub hide_when_losing_focus: bool,
    pub max_results: i32,
    pub file_search: FileSearch,
    pub integration: Integration,
    pub search_filters: Vec<SearchFilter>,
    pub web_searches: Vec<WebSearch>,
    pub custom_commands: Vec<CustomCommand>,
    pub open_folder_with: OpenFolderWith,
    pub layout: Layout,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", from = "String")]
pub enum Theme {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Hotkey {
    pub modifiers: Vec<String>,
    pub key: String,
    /// Pressing it while Glide is open hides Glide.
    pub press_again_hides: bool,
    pub disable_in_full_screen: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FileSearch {
    pub hide_system_and_hidden: bool,
    pub high_priority_paths: Vec<String>,
    pub normal_priority_paths: Vec<String>,
    pub rarely_used_paths: Vec<String>,
    pub rarely_used_patterns: Vec<String>,
    pub do_not_index_paths: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Integration {
    pub enable_file_dialog_integration: bool,
    pub enable_quick_switch: bool,
    /// Takes an open or save dialog to the folder of the last Explorer window.
    pub quick_switch_hotkey: String,
    pub explorer_type_to_search: bool,
    pub dialog_type_to_search: bool,
    /// A search bar under every open or save dialog.
    pub dialog_search_bar: bool,
}

/// A filter typed as `keyword:`, for example `doc: budget`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchFilter {
    pub keyword: String,
    pub name: String,
    pub extensions: Vec<String>,
    pub folders_only: bool,
    pub files_only: bool,
}

/// A web search typed as `keyword terms`; `{query}` in the URL marks where the
/// terms go.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WebSearch {
    pub keyword: String,
    pub name: String,
    pub url: String,
}

/// A command of the user's, offered among the results.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomCommand {
    pub title: String,
    pub target: String,
    pub arguments: String,
}

/// A file manager to use instead of Explorer; `%1` in its arguments is the
/// folder. No path means Explorer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OpenFolderWith {
    pub path: String,
    pub arguments: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Layout {
    pub launcher: Placement,
    pub explorer_bar: Placement,
    pub dialog_bar: Placement,
}

/// Where a window opens and how big it is. Sizes are pixels at 100% scaling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Placement {
    /// Whether `x` and `y` count, instead of Glide's own spot for the window.
    pub custom: bool,
    /// The spot as shares of the room around the window, so that it survives
    /// another resolution: 0 is the left or top edge, 1 the right or bottom.
    #[serde(serialize_with = "share")]
    pub x: f64,
    #[serde(serialize_with = "share")]
    pub y: f64,
    /// 0 for the default.
    pub width: i32,
    /// The most rows of a bar; 0 for as many as fit.
    pub rows: i32,
    /// The dialog bar only: over the dialog's list instead of under the dialog.
    pub inside: bool,
}

impl Settings {
    /// Reads the file. One that is missing or broken means the defaults. A
    /// broken one is kept as `settings.json.bad`, because the next save would
    /// lose what a typo made unreadable.
    pub fn load(path: &Path) -> Self {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                if error.kind() != ErrorKind::NotFound {
                    eprintln!("Glide: error loading settings, using defaults: {error}");
                }

                return Self::default();
            }
        };

        Self::parse(&String::from_utf8_lossy(&bytes)).unwrap_or_else(|error| {
            eprintln!("Glide: settings are not valid JSON, using defaults: {error}");
            let mut kept = path.as_os_str().to_owned();
            kept.push(".bad");

            if let Err(error) = std::fs::copy(path, kept) {
                eprintln!("Glide: could not keep a copy of the broken settings: {error}");
            }

            Self::default()
        })
    }

    /// [`Self::load`], and writes the defaults where there is no file, so that
    /// there is something to edit.
    pub fn load_or_create(path: &Path) -> Self {
        let settings = Self::load(path);

        if !path.exists()
            && let Err(error) = settings.save(path)
        {
            eprintln!("Glide: error saving settings: {error}");
        }

        settings
    }

    pub fn parse(json: &str) -> serde_json::Result<Self> {
        match without_nulls(serde_json::from_str(json.trim_start_matches('\u{feff}'))?) {
            Value::Null => Ok(Self::default()),
            value => Ok(serde_json::from_value::<Self>(value)?.tidy()),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        json::save(path, self)
    }

    /// Drops entries that cannot work and brings the rest into range. Loading
    /// does this; values edited in a window need it before they are used.
    pub fn tidy(mut self) -> Self {
        // Before v0.6.1 the default listed all of Microsoft\Windows, which
        // includes Recent and lifted every shortcut there. Only the Start Menu
        // was meant.
        for path in &mut self.file_search.normal_priority_paths {
            if text::eq_ignore_case(path, r"%USERPROFILE%\AppData\Roaming\Microsoft\Windows") {
                *path = START_MENU.to_owned();
            }
        }

        self.max_results = if self.max_results <= 0 { MOST_ROWS } else { self.max_results.min(MOST_ROWS) };

        self.search_filters.retain_mut(|filter| {
            filter.keyword = filter.keyword.trim().trim_end_matches(':').to_owned();
            or_else(&mut filter.name, &filter.keyword);
            !filter.keyword.is_empty()
        });

        self.web_searches.retain_mut(|search| {
            search.keyword = search.keyword.trim().to_owned();
            or_else(&mut search.name, &search.keyword);
            !search.keyword.is_empty() && search.url.contains("{query}")
        });

        self.custom_commands.retain(|command| !is_blank(&command.title) && !is_blank(&command.target));
        or_else(&mut self.open_folder_with.arguments, &OpenFolderWith::default().arguments);

        self.layout.launcher.tidy(MIN_LAUNCHER_WIDTH);
        self.layout.explorer_bar.tidy(MIN_BAR_WIDTH);
        self.layout.dialog_bar.tidy(MIN_BAR_WIDTH);
        self
    }
}

impl Hotkey {
    pub fn shortcut(&self) -> Option<Shortcut> {
        Shortcut::new(&self.modifiers, &self.key)
    }

    pub fn set(&mut self, shortcut: Shortcut) {
        let spec = shortcut.to_string();
        let mut names: Vec<String> = spec.split('+').map(str::to_owned).collect();
        self.key = names.pop().unwrap_or_default();
        self.modifiers = names;
    }

    /// Such as `Ctrl+Space`; one that cannot work, as it is in the file.
    pub fn name(&self) -> String {
        let as_written = || [&self.modifiers[..], std::slice::from_ref(&self.key)].concat().join("+");
        self.shortcut().map_or_else(as_written, |shortcut| shortcut.to_string())
    }
}

impl Placement {
    fn tidy(&mut self, min_width: i32) {
        if self.width != 0 {
            self.width = self.width.clamp(min_width, MAX_WIDTH);
        }

        if self.rows != 0 {
            self.rows = self.rows.clamp(FEWEST_ROWS, MOST_ROWS);
        }

        for share in [&mut self.x, &mut self.y] {
            *share = if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.5 };
        }
    }
}

impl From<String> for Theme {
    fn from(name: String) -> Self {
        match &*name {
            "dark" => Self::Dark,
            "light" => Self::Light,
            _ => Self::System,
        }
    }
}

fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

fn or_else(text: &mut String, default: &str) {
    if is_blank(text) {
        *text = default.to_owned();
    }
}

fn without_nulls(value: Value) -> Value {
    match value {
        Value::Array(items) => items.into_iter().filter(|item| !item.is_null()).map(without_nulls).collect(),
        Value::Object(fields) => fields
            .into_iter()
            .filter(|(_, value)| !value.is_null())
            .map(|(name, value)| (name, without_nulls(value)))
            .collect(),
        other => other,
    }
}

/// Writes 1 and not 1.0, as .NET does.
fn share<S: Serializer>(share: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    if share.fract() == 0.0 {
        serializer.serialize_i64(*share as i64)
    } else {
        serializer.serialize_f64(*share)
    }
}

const START_MENU: &str = r"%APPDATA%\Microsoft\Windows\Start Menu";

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: Hotkey::default(),
            theme: Theme::default(),
            glass: true,
            show_tray_icon: true,
            hide_when_losing_focus: true,
            max_results: MOST_ROWS,
            file_search: FileSearch::default(),
            integration: Integration::default(),
            search_filters: default_filters(),
            web_searches: default_web_searches(),
            custom_commands: Vec::new(),
            open_folder_with: OpenFolderWith::default(),
            layout: Layout::default(),
        }
    }
}

impl Default for Hotkey {
    fn default() -> Self {
        Self {
            modifiers: owned(&["Ctrl", "Shift", "Alt"]),
            key: "/".to_owned(),
            press_again_hides: true,
            disable_in_full_screen: true,
        }
    }
}

impl Default for FileSearch {
    fn default() -> Self {
        Self {
            hide_system_and_hidden: true,
            high_priority_paths: Vec::new(),
            normal_priority_paths: owned(&[
                r"%USERPROFILE%\AppData\Roaming\Microsoft\Internet Explorer",
                START_MENU,
                r"%ProgramData%\Microsoft\Windows\Start Menu",
            ]),
            rarely_used_paths: owned(&[
                r"%SystemDrive%\Windows.old",
                r"%SystemDrive%\$WINDOWS.~BT",
                r"%SystemDrive%\$Windows.~WS",
                r"%ProgramData%",
                r"%SystemRoot%",
                r"%USERPROFILE%\AppData",
                r"%ProgramW6432%",
                r"%ProgramFiles(x86)%",
            ]),
            rarely_used_patterns: owned(&[r"^\.", "^~", r"^[\.]+$", "^node_modules$", r"^\$"]),
            do_not_index_paths: owned(&[r"\$Recycle.Bin", r"\System Volume Information"]),
        }
    }
}

impl Default for Integration {
    fn default() -> Self {
        Self {
            enable_file_dialog_integration: true,
            enable_quick_switch: true,
            quick_switch_hotkey: "Ctrl+G".to_owned(),
            explorer_type_to_search: true,
            dialog_type_to_search: true,
            dialog_search_bar: true,
        }
    }
}

impl Default for OpenFolderWith {
    fn default() -> Self {
        Self { path: String::new(), arguments: "\"%1\"".to_owned() }
    }
}

impl Default for Placement {
    fn default() -> Self {
        Self { custom: false, x: 0.5, y: 0.5, width: 0, rows: 0, inside: false }
    }
}

fn owned(items: &[&str]) -> Vec<String> {
    items.iter().map(|&item| item.to_owned()).collect()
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
    fn null_means_default_and_an_empty_list_means_off() {
        let settings = Settings::parse(
            r#"{ "maxResults": null, "showTrayIcon": null, "searchFilters": [], "webSearches": null,
                 "fileSearch": { "doNotIndexPaths": [], "normalPriorityPaths": null, "rarelyUsedPaths": ["a", null] } }"#,
        )
        .unwrap();

        assert!(settings.show_tray_icon && settings.max_results == 9);
        assert!(settings.search_filters.is_empty());
        assert_eq!(settings.web_searches, default_web_searches());
        assert!(settings.file_search.do_not_index_paths.is_empty());
        assert_eq!(settings.file_search.normal_priority_paths.len(), 3);
        assert_eq!(settings.file_search.rarely_used_paths, ["a"]);
    }

    #[test]
    fn it_is_glass_unless_that_was_turned_off() {
        let is_glass = |file: &str| Settings::parse(file).unwrap().glass;
        assert!(is_glass("{}") && is_glass(r#"{ "glass": null }"#));
        assert!(!is_glass(r#"{ "glass": false }"#));
    }

    /// Before the theme was black, white and grey, there was an accent color to
    /// choose.
    #[test]
    fn an_accent_is_left_out() {
        for accent in ["\"violet\"", "\"magenta\"", "null", "7"] {
            let settings =
                Settings::parse(&format!(r#"{{ "accent": {accent}, "theme": "light" }}"#)).unwrap();
            assert_eq!(settings.theme, Theme::Light);
            assert!(!serde_json::to_string(&settings).unwrap().contains("accent"));
        }
    }

    #[test]
    fn a_shortcut_goes_in_as_it_comes_out() {
        let mut hotkey = Hotkey { press_again_hides: false, ..Hotkey::default() };
        assert_eq!(hotkey.name(), "Ctrl+Shift+Alt+/");

        hotkey.set(Shortcut::from_spec("windows+pgdn").unwrap());
        assert_eq!((&hotkey.modifiers[..], &*hotkey.key), (&["Win".to_owned()][..], "PageDown"));
        assert_eq!(hotkey.shortcut(), Shortcut::from_spec("Win+PageDown"));
        assert!(!hotkey.press_again_hides);

        // One that does not work is shown as it was written.
        hotkey.key = "nope".to_owned();
        assert_eq!((hotkey.shortcut(), &*hotkey.name()), (None, "Win+nope"));
    }

    #[test]
    fn a_filter_without_a_name_goes_by_its_keyword() {
        let settings = Settings::parse(r#"{ "searchFilters": [{ "keyword": " log: " }] }"#).unwrap();
        assert_eq!((&*settings.search_filters[0].keyword, &*settings.search_filters[0].name), ("log", "log"));
    }

    #[test]
    fn a_missing_file_is_created_and_a_failed_save_leaves_the_old_one() {
        let folder = std::env::temp_dir().join(format!("glide-settings-{}", std::process::id()));
        let file = folder.join("settings.json");

        assert_eq!(Settings::load_or_create(&file), Settings::default());
        let saved = std::fs::read(&file).unwrap();

        // A folder in the way of the temporary file.
        std::fs::create_dir(folder.join("settings.json.tmp")).unwrap();
        let changed = Settings { theme: Theme::Dark, ..Settings::default() };
        assert!(changed.save(&file).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), saved);

        std::fs::remove_dir_all(&folder).unwrap();
    }
}
