//! The launcher: the search window, its bars in Explorer and under dialogs,
//! the shortcuts and the tray icon. Drawn with GDI, without a UI framework.

mod access;
mod actions;
mod copied;
mod dialog;
mod explorer;
mod gdi;
mod hooks;
mod icons;
mod input;
mod launcher;
mod layout;
mod log;
mod options;
mod paint;
mod rows;
mod search;
mod shell;
mod spoken;
mod theme;
mod tray;

use std::path::PathBuf;

use glide_core::index::file;
use glide_core::settings::{Settings, Theme};
use glide_core::store::Store;
use glide_core::{folders, shortcut::Shortcut};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SendMessageW};
use windows::core::{PCWSTR, w};

use crate::launcher::{CLASS, WM_SHOW, WM_SHOW_SETTINGS};

pub const USAGE: &str = "\
Without a command, starts the launcher, or opens the settings of the one that runs:
  --show                open the window at once
  --settings            open the settings at once
  --theme dark|light    use this theme until Glide is closed
  --hotkey <shortcut>   use this shortcut, such as Ctrl+Alt+Space, until Glide is closed
  --index <path>        search this index file, or those in this folder
  --no-index            search the user's folder instead of an index
  --scan <folder>       search this folder instead of an index
  --max-entries <n>     how much of a folder to search (75000)
  --snapshot <file>     search the paths in this file, one per line";

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Where the launcher searches.
pub(crate) enum Source {
    Indexes(Vec<PathBuf>),
    Paths(Store),
    /// A folder to look through first. Unless the user chose it, an index the
    /// service writes later takes its place.
    Folder {
        root: PathBuf,
        most: usize,
        is_chosen: bool,
    },
}

pub(crate) struct Start {
    pub(crate) settings: Settings,
    pub(crate) hotkey: Option<Shortcut>,
    pub(crate) source: Source,
    pub(crate) show: bool,
    pub(crate) show_settings: bool,
}

/// Runs until the user exits. Returns at once when a launcher already runs, of
/// this version or the one in C#: they share a mutex, a window class and the
/// messages.
pub fn run(args: &[String]) -> Result<()> {
    let has = |name: &str| args.iter().any(|arg| arg == name);
    let value = |name: &str| {
        let at = args.iter().position(|arg| arg == name)?;
        args.get(at + 1).map(String::as_str)
    };

    // SAFETY: the mutex is kept, by never closing it, until the process ends.
    let is_first = unsafe {
        CreateMutexW(None, true, w!(r"Local\Glide.Singleton"))?;
        GetLastError() != ERROR_ALREADY_EXISTS
    };

    if !is_first {
        let message = if has("--show") { WM_SHOW } else { WM_SHOW_SETTINGS };

        // SAFETY: the message carries nothing.
        unsafe {
            if let Ok(window) = FindWindowW(CLASS, PCWSTR::null()) {
                SendMessageW(window, message, None, None);
            }
        }

        return Ok(());
    }

    let settings_file =
        folders::user_file("settings.json").ok_or("Windows does not say where settings go.")?;
    let mut settings = Settings::load_or_create(&settings_file);

    if let Some(theme) = value("--theme") {
        settings.theme = Theme::from(theme.to_owned());
    }

    let most = match value("--max-entries") {
        None => 75_000,
        Some(number) => {
            number.parse().map_err(|_| format!("--max-entries expects a number, not {number}"))?
        }
    };
    let folder = |root: Option<&str>| {
        let root = root.map(PathBuf::from).or_else(folders::profile).unwrap_or_else(|| r"C:\".into());
        Source::Folder { root, most, is_chosen: has("--no-index") || has("--scan") }
    };

    let source = if let Some(list) = value("--snapshot") {
        Source::Paths(Store::parse(&std::fs::read_to_string(list)?))
    } else if has("--no-index") || has("--scan") {
        folder(value("--scan"))
    } else {
        let indexes = match value("--index") {
            Some(path) => file::resolve(path.as_ref()),
            None => folders::installed_indexes(),
        };
        if indexes.is_empty() { folder(None) } else { Source::Indexes(indexes) }
    };

    // SAFETY: both only concern this process and this thread, which keeps its
    // apartment until the process ends.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    launcher::run(Start {
        settings,
        hotkey: value("--hotkey").and_then(Shortcut::from_spec),
        source,
        show: has("--show"),
        show_settings: has("--settings"),
    })
}

/// The Explorer tabs as Quick Switch and the bars see them.
pub fn explorer_tabs() -> String {
    // SAFETY: as in `run`.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut text = String::new();

    for tab in explorer::tabs() {
        let state = if tab.is_active { "active" } else { "      " };
        let path = tab.path.as_deref().unwrap_or("(virtual folder)");
        text += &format!("frame 0x{:X}  {state}  {path}\n", tab.frame.0 as usize);
    }

    text += "open folders, most recent first:\n";

    for folder in explorer::open_folders() {
        text += &format!("  {folder}\n");
    }

    text
}

/// The dialogs on screen, and which of them Glide takes for file dialogs.
pub fn dialogs() -> String {
    dialog::describe_all()
}
