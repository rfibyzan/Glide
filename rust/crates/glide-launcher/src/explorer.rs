//! The windows of File Explorer: which folders they show, and taking one of
//! them to another folder. Explorer hands out each tab as an `IWebBrowser2`
//! that works from another process, so nothing is loaded into Explorer. Every
//! call must come from the window's thread, which has set up COM.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use glide_core::text;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, IDispatch};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    Folder2, IShellFolderViewDual, IShellWindows, IWebBrowser2, PathCreateFromUrlW, SVSI_DESELECTOTHERS,
    SVSI_ENSUREVISIBLE, SVSI_FOCUSED, SVSI_SELECT, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{GW_HWNDNEXT, GetTopWindow, GetWindow};
use windows::core::{BSTR, HSTRING, Interface, PWSTR, Result};

use crate::{dialog, log};

const MOST_WINDOWS: i32 = 64;

pub(crate) struct Tab {
    browser: IWebBrowser2,
    pub(crate) frame: HWND,
    /// Whether it is the tab in front in its window.
    pub(crate) is_active: bool,
    /// Nothing for "This PC" and other places that are no folder.
    pub(crate) path: Option<String>,
}

/// Every tab of every Explorer window.
pub(crate) fn tabs() -> Vec<Tab> {
    let mut tabs: Vec<Tab> = Vec::new();
    // A window's title names its tab in front, or shows that tab's path.
    let mut titles: HashMap<isize, (String, bool)> = HashMap::new();

    // SAFETY: these calls only read, and only through live references.
    for browser in unsafe { browsers() }.unwrap_or_default() {
        let frame = HWND(unsafe { browser.HWND() }.map_or(0, |frame| frame.0) as *mut _);
        let path =
            unsafe { browser.LocationURL() }.ok().and_then(|url| path_of(&String::from_utf16_lossy(&url)));
        let name =
            unsafe { browser.LocationName() }.map(|name| String::from_utf16_lossy(&name)).unwrap_or_default();
        let (title, is_found) =
            titles.entry(frame.0 as isize).or_insert_with(|| (dialog::title_of(frame), false));
        let is_active = !*is_found && is_titled(title, &name, path.as_deref());
        *is_found |= is_active;
        tabs.push(Tab { browser, frame, is_active, path });
    }

    // Where no title fits, the first tab stands for its window.
    for (frame, _) in titles.into_iter().filter(|(_, (_, is_found))| !is_found) {
        if let Some(first) = tabs.iter_mut().find(|tab| tab.frame.0 as isize == frame) {
            first.is_active = true;
        }
    }

    tabs
}

/// The folders open in Explorer, each once: the windows from front to back,
/// and in each the tab in front first.
pub(crate) fn open_folders() -> Vec<String> {
    let mut tabs = tabs();
    let order = front_to_back();
    let mut folders: Vec<String> = Vec::new();

    tabs.sort_by_key(|tab| {
        (order.get(&(tab.frame.0 as isize)).copied().unwrap_or(usize::MAX), !tab.is_active)
    });

    for path in tabs.into_iter().filter_map(|tab| tab.path) {
        if !folders.iter().any(|folder| text::eq_ignore_case(folder, &path)) {
            folders.push(path);
        }
    }

    folders
}

/// Takes the tab in front of an Explorer window to a folder. Returns the tab,
/// or nothing when the window is gone.
pub(crate) fn navigate(frame: HWND, folder: &str) -> Option<IWebBrowser2> {
    if !Path::new(folder).is_dir() {
        return None;
    }

    let tab = tabs().into_iter().find(|tab| tab.frame == frame && tab.is_active)?;
    // On its way to Explorer, a pointer to nothing is an error. An empty value
    // stands for one that is left out.
    let empty = VARIANT::default();
    let left_out = Some(&raw const empty);

    // SAFETY: the values outlive the call.
    match unsafe { tab.browser.Navigate2(&VARIANT::from(folder), left_out, left_out, left_out, left_out) } {
        Ok(()) => Some(tab.browser),
        Err(error) => {
            log::write(format_args!("Explorer did not go to {folder}: {error}"));
            None
        }
    }
}

/// A file to select once its folder is shown: Explorer goes there in its own
/// time, so this has to be tried again and again.
pub(crate) struct Selection {
    browser: IWebBrowser2,
    folder: String,
    name: String,
    until: Instant,
}

impl Selection {
    pub(crate) fn new(browser: IWebBrowser2, folder: &str, path: &str) -> Self {
        Self {
            browser,
            folder: folder.trim_end_matches('\\').to_owned(),
            name: text::name_of(path.trim_end_matches('\\')).to_owned(),
            until: Instant::now() + Duration::from_secs(2),
        }
    }

    /// True when there is nothing left to try.
    pub(crate) fn try_now(&self) -> bool {
        // SAFETY: the calls go through live references.
        unsafe { self.select() }.unwrap_or(false) || Instant::now() >= self.until
    }

    unsafe fn select(&self) -> Result<bool> {
        unsafe {
            let view: IShellFolderViewDual = self.browser.Document()?.cast()?;
            let folder = view.Folder()?;
            let shown = String::from_utf16_lossy(&folder.cast::<Folder2>()?.Self_()?.Path()?);

            if !text::eq_ignore_case(shown.trim_end_matches('\\'), &self.folder) {
                return Ok(false);
            }

            if let Ok(item) = folder.ParseName(&BSTR::from(&self.name))
                && let Ok(item) = item.cast::<IDispatch>()
            {
                let how = SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0;
                let _ = view.SelectItem(&VARIANT::from(item), how);
            }

            Ok(true)
        }
    }
}

unsafe fn browsers() -> Result<Vec<IWebBrowser2>> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let count = windows.Count()?.min(MOST_WINDOWS);
        Ok((0..count).filter_map(|at| windows.Item(&VARIANT::from(at)).ok()?.cast().ok()).collect())
    }
}

fn is_titled(title: &str, name: &str, path: Option<&str>) -> bool {
    let title = title.encode_utf16().collect::<Vec<_>>();
    let starts = |text: &str| {
        let text: Vec<u16> = text.encode_utf16().collect();
        text::starts_with_ignore_case(&title, &text).then_some(text.len())
    };

    (!name.is_empty() && (starts(name) == Some(title.len()) || starts(&format!("{name} -")).is_some()))
        || path.is_some_and(|path| !path.is_empty() && starts(path).is_some())
}

/// `file:///D:/Macro%20Game` is `D:\Macro Game`.
fn path_of(url: &str) -> Option<String> {
    if !url.get(..5)?.eq_ignore_ascii_case("file:") {
        return None;
    }

    let mut path = [0; 2048];
    let mut length = path.len() as u32;
    // SAFETY: the buffer is as long as the call is told.
    unsafe { PathCreateFromUrlW(&HSTRING::from(url), PWSTR(path.as_mut_ptr()), &mut length, 0) }.ok()?;
    Some(String::from_utf16_lossy(&path[..length as usize]))
}

fn front_to_back() -> HashMap<isize, usize> {
    const MOST: usize = 4096;

    let mut order = HashMap::new();
    // SAFETY: a window that went away meanwhile ends the walk.
    let mut next = unsafe { GetTopWindow(None) };

    while let Ok(window) = next
        && order.len() < MOST
        && !order.contains_key(&(window.0 as isize))
    {
        order.insert(window.0 as isize, order.len());
        next = unsafe { GetWindow(window, GW_HWNDNEXT) };
    }

    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_names_the_tab_in_front() {
        assert!(is_titled("Reports", "reports", None));
        assert!(is_titled("Reports - File Explorer", "Reports", None));
        assert!(!is_titled("Reports 2 - File Explorer", "Reports", None));
        assert!(is_titled(r"D:\Área\x - File Explorer", "x", Some(r"d:\área\X")));
        assert!(!is_titled("", "", None) && !is_titled("x", "", Some("")));
    }

    #[test]
    fn addresses_become_paths() {
        assert_eq!(path_of("file:///D:/Macro%20Game").as_deref(), Some(r"D:\Macro Game"));
        assert_eq!(path_of("FILE://nas/share/a").as_deref(), Some(r"\\nas\share\a"));
        assert_eq!(path_of("").or(path_of("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}")), None);
    }
}
