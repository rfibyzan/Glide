//! The shell's icons for the rows on screen: large ones in the launcher, small
//! ones in the bars.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use findr_core::{drives, text};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
use windows::core::HSTRING;

use crate::{log, shell};

/// About two screens full; at more than this the cache starts over.
const MOST: usize = 48;

/// Files that carry an icon of their own. All others share one per extension,
/// which is looked up without touching the disk.
const OWN_ICON: [&str; 8] = [".exe", ".lnk", ".ico", ".url", ".appref-ms", ".msc", ".cpl", ".scr"];

#[derive(Default)]
pub(crate) struct Icons {
    /// By whether they are large, and by what rows with the same one share.
    kept: RefCell<HashMap<(bool, String), HICON>>,
    /// Ends when the warm-up has its first icon.
    first: Cell<Option<Receiver<()>>>,
}

impl Icons {
    /// The icons for the rows of one painting. None of them goes away before
    /// the next.
    pub(crate) fn of<'a>(
        &self,
        rows: impl Iterator<Item = (&'a str, bool)> + Clone,
        is_large: bool,
    ) -> Vec<HICON> {
        if self.kept.borrow().len() + rows.clone().count() > MOST {
            self.clear();
        }

        rows.map(|(path, is_directory)| self.get(path, is_directory, is_large)).collect()
    }

    /// A handle that is not valid when the shell has no icon.
    fn get(&self, path: &str, is_directory: bool, is_large: bool) -> HICON {
        let mut source = Source::of(path, is_directory);
        let key = (is_large, std::mem::take(&mut source.key));

        if let Some(&icon) = self.kept.borrow().get(&key) {
            return icon;
        }

        // While the shell gets ready for one thread, it tells another that all
        // went well and hands it no icon. The limit is for a shell that hangs.
        if let Some(first) = self.first.take() {
            let _ = first.recv_timeout(Duration::from_secs(1));
        }

        // The shell may let other messages in while it looks, so the cache is
        // not held meanwhile.
        let icon = source.load(is_directory, is_large);

        if let Some(double) = self.kept.borrow_mut().insert(key, icon) {
            destroy(double);
        }

        icon
    }

    pub(crate) fn clear(&self) {
        self.kept.take().into_values().for_each(destroy);
    }

    /// The first icon a process asks for makes the shell load its image lists,
    /// which took most of the first painting. Asking for about one screen of
    /// icons at the start, out of the way, moves that wait to where nobody
    /// sees it. They are those of the launcher.
    pub(crate) fn warm_up(&self, recent: &[String]) {
        const ROWS: usize = 10;

        // Reading an icon from a share or a stick can take seconds.
        let paths: Vec<String> =
            recent.iter().filter(|path| drives::is_fixed(path)).take(ROWS).cloned().collect();
        let (tell, first) = mpsc::channel();
        self.first.set(Some(first));

        let started = thread::Builder::new().name("Icon warm-up".to_owned()).spawn(move || {
            // SAFETY: this thread enters and leaves COM once, and it owns the
            // icons it asks for.
            let com = unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            };
            let mut seen = HashSet::new();
            let mut ask = |path: &str| {
                let is_directory = path.ends_with('\\');
                let source = Source::of(path, is_directory);

                if !seen.contains(&source.key) {
                    destroy(source.load(is_directory, true));
                    seen.insert(source.key);
                }
            };

            ask("file.txt");
            drop(tell);
            paths.iter().for_each(|path| ask(path));

            if com.is_ok() {
                // SAFETY: as above.
                unsafe { CoUninitialize() };
            }

            // What that read into memory is not needed again soon; the setting
            // up it did stays done.
            shell::trim_memory();
        });

        if let Err(error) = started {
            log::write(format_args!("icon warm-up failed: {error}"));
        }
    }
}

impl Drop for Icons {
    fn drop(&mut self) {
        self.clear();
    }
}

fn destroy(icon: HICON) {
    if !icon.is_invalid() {
        // SAFETY: the shell gave the icon to this cache, which has let go of it.
        let _ = unsafe { DestroyIcon(icon) };
    }
}

/// Which icon a path has: rows with the same key share it.
#[derive(Debug, PartialEq)]
struct Source {
    key: String,
    lookup: String,
    from_file: bool,
}

impl Source {
    fn of(path: &str, is_directory: bool) -> Self {
        // A drive has an icon of its own, and one that can be asked for.
        if (2..=3).contains(&path.len()) && path.as_bytes()[1] == b':' {
            let root = if path.len() == 2 { format!(r"{path}\") } else { path.to_owned() };
            return Self { key: text::fold(path), lookup: root, from_file: true };
        }

        if is_directory {
            return Self { key: "<folder>".to_owned(), lookup: "folder".to_owned(), from_file: false };
        }

        let name = text::name_of(path);
        let extension = name.rfind('.').map_or("", |at| &name[at..]);
        let extension = if extension == "." { "" } else { extension };

        // Not on a network: reading the file could take seconds.
        if !path.starts_with(r"\\") && OWN_ICON.iter().any(|own| text::eq_ignore_case(own, extension)) {
            return Self { key: text::fold(path), lookup: path.to_owned(), from_file: true };
        }

        let key = if extension.is_empty() { "<file>".to_owned() } else { text::fold(extension) };
        Self { key, lookup: format!("file{extension}"), from_file: false }
    }

    fn load(&self, is_directory: bool, is_large: bool) -> HICON {
        let mut info = SHFILEINFOW::default();
        let attributes = if is_directory { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
        let mut flags = SHGFI_ICON | if is_large { SHGFI_LARGEICON } else { SHGFI_SMALLICON };

        if !self.from_file {
            flags |= SHGFI_USEFILEATTRIBUTES;
        }

        // SAFETY: the structure is as big as it says.
        let found = unsafe {
            SHGetFileInfoW(
                &HSTRING::from(&self.lookup),
                attributes,
                Some(&mut info),
                size_of::<SHFILEINFOW>() as u32,
                flags,
            )
        };

        if found == 0 { HICON::default() } else { info.hIcon }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};
    use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    use super::*;

    #[test]
    fn files_share_an_icon_unless_they_carry_their_own() {
        let of = |path, is_directory| {
            let Source { key, lookup, from_file } = Source::of(path, is_directory);
            (key, lookup, from_file)
        };
        let source = |key: &str, lookup: &str, from_file| (key.to_owned(), lookup.to_owned(), from_file);

        assert_eq!(of(r"C:\a\Report.PDF", false), source(".PDF", "file.PDF", false));
        assert_eq!(of(r"C:\a\report.pdf", false).0, ".PDF");
        assert_eq!(of(r"C:\a.b\file", false), source("<file>", "file", false));
        assert_eq!(of(r"C:\a\file.", false).0, "<file>");
        assert_eq!(of(r"C:\a\Tool.EXE", false), source(r"C:\A\TOOL.EXE", r"C:\a\Tool.EXE", true));
        assert_eq!(of(r"\\nas\a\tool.exe", false), source(".EXE", "file.exe", false));
        assert_eq!(of(r"C:\a.exe", true), source("<folder>", "folder", false));
        assert_eq!(of(r"D:\", true), source(r"D:\", r"D:\", true));
        assert_eq!(of("D:", true).1, r"D:\");
        assert_eq!(of("é", false).0, "<file>");
    }

    fn width(icon: HICON) -> i32 {
        let (mut parts, mut picture) = (ICONINFO::default(), BITMAP::default());

        // SAFETY: the two bitmaps are copies for the caller, who deletes them.
        unsafe {
            GetIconInfo(icon, &mut parts).unwrap();
            let size = size_of::<BITMAP>() as i32;
            GetObjectW(parts.hbmMask.into(), size, Some((&raw mut picture).cast()));
            let _ = DeleteObject(parts.hbmMask.into());
            let _ = DeleteObject(parts.hbmColor.into());
        }

        picture.bmWidth
    }

    #[test]
    fn icons_are_kept_until_there_are_too_many() {
        // The only test that asks the shell, so that the first icons of this
        // process are asked for while the warm-up is at it.
        let icons = Icons::default();
        icons.warm_up(&[]);
        thread::sleep(Duration::from_millis(15));

        let rows = [(r"C:\a\x.txt", false), (r"D:\b\y.TXT", false), (r"C:\a", true)];
        let first = icons.of(rows.into_iter(), true);
        assert!(first.iter().all(|icon| !icon.is_invalid()), "{first:?}");
        assert_eq!(first[0], first[1]);
        assert_ne!(first[0], first[2]);

        // A bar has small ones of the same files, and the large ones stay.
        let small = icons.of(rows.into_iter(), false);
        assert!(width(small[0]) > 0 && width(small[0]) < width(first[0]));
        assert_eq!(icons.of(rows.into_iter(), true), first);
        icons.clear();
        icons.of(rows.into_iter(), true);

        let made_up: Vec<String> = (0..MOST).map(|number| format!(r"C:\x.made-up-{number}")).collect();
        let of = |rows: &[String]| icons.of(rows.iter().map(|path| (&**path, false)), true).len();
        assert_eq!(of(&made_up[..MOST - 2]), MOST - 2);
        assert_eq!(icons.kept.borrow().len(), MOST);
        assert_eq!(of(&made_up[MOST - 2..]), 2);
        assert_eq!(icons.kept.borrow().len(), 2);
    }
}
