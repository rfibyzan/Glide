//! The shell's icons for the rows on screen: large ones in the launcher, small
//! ones in the bars.
//!
//! Before the shell hands out an icon, it may wait for a virus scanner, for
//! what other programs added to it, or for a network. That can take seconds. So
//! threads of their own ask it, and the window paints with what is there.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::os::windows::io::AsRawHandle;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use findr_core::{drives, text};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetThreadId, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, DispatchMessageW, HICON, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_NOREMOVE,
    PM_REMOVE, PeekMessageW, PostMessageW, PostThreadMessageW, QS_ALLINPUT, WM_NULL,
};
use windows::core::HSTRING;

use crate::launcher::WM_ICONS;
use crate::{log, shell};

/// About two screens full; at more than this, only those on screen stay.
const MOST: usize = 48;

/// How long a painting waits for new icons. Most are there sooner, and a list
/// that shows with its icons is calmer than one that gets them a moment later.
const PATIENCE: Duration = Duration::from_millis(30);

/// Files that carry an icon of their own. All others share one per extension,
/// which is looked up without touching the disk.
const OWN_ICON: [&str; 8] = [".exe", ".lnk", ".ico", ".url", ".appref-ms", ".msc", ".cpl", ".scr"];

/// Whether an icon is large, and what rows with the same one share.
type Key = (bool, String);

type Load = fn(&Wanted) -> Icon;

pub(crate) struct Icons {
    kept: RefCell<HashMap<Key, Icon>>,
    /// One for icons that are shared and one for those that a file carries, so
    /// that a slow file does not hold up the others.
    lanes: [Lane; 2],
    loaded: Receiver<(Key, Icon)>,
}

impl Icons {
    /// Tells the window with [`WM_ICONS`] when an icon is there.
    pub(crate) fn new(window: HWND) -> Self {
        Self::with(window, load)
    }

    fn with(window: HWND, load: Load) -> Self {
        let (reply, loaded) = mpsc::channel();
        let lane = || Lane { work: Arc::default(), reply: reply.clone(), window: window.0 as isize, load };
        Self { kept: RefCell::default(), lanes: [lane(), lane()], loaded }
    }

    /// The icons for the rows of one painting. None of them goes away before
    /// the next. A handle is not valid when the shell has no icon, or none yet.
    pub(crate) fn of<'a>(&self, rows: impl Iterator<Item = (&'a str, bool)>, is_large: bool) -> Vec<HICON> {
        self.take_in();

        let rows: Vec<Wanted> =
            rows.map(|(path, is_directory)| Wanted::new(path, is_directory, is_large)).collect();
        let mut missing: Vec<&Wanted> = Vec::new();

        {
            let mut kept = self.kept.borrow_mut();

            for row in &rows {
                if !kept.contains_key(&row.key) && !missing.contains(&row) {
                    missing.push(row);
                }
            }

            if kept.len() + missing.len() > MOST {
                kept.retain(|key, _| rows.iter().any(|row| row.key == *key));
            }
        }

        let mut is_new = false;

        for (lane, from_file) in self.lanes.iter().zip([false, true]) {
            is_new |= lane.ask(missing.iter().filter(|row| row.from_file == from_file).copied());
        }

        if is_new {
            self.wait_for(&missing);
        }

        let kept = self.kept.borrow();
        rows.iter().map(|row| kept.get(&row.key).map_or(HICON::default(), |icon| icon.0)).collect()
    }

    fn wait_for(&self, missing: &[&Wanted]) {
        let until = Instant::now() + PATIENCE;

        while missing.iter().any(|row| !self.kept.borrow().contains_key(&row.key)) {
            let Ok((key, icon)) = self.loaded.recv_timeout(until.saturating_duration_since(Instant::now()))
            else {
                return;
            };

            self.kept.borrow_mut().insert(key, icon);
        }
    }

    /// Takes over what was loaded meanwhile. True when there was something.
    pub(crate) fn take_in(&self) -> bool {
        let before = self.kept.borrow().len();
        self.kept.borrow_mut().extend(self.loaded.try_iter());
        self.kept.borrow().len() != before
    }

    pub(crate) fn clear(&self) {
        self.kept.take();
    }

    /// The first icon a process asks for makes the shell load its image lists,
    /// which takes longer than a painting waits. Asking for about one screen of
    /// icons at the start, out of the way, moves that to where nobody sees it.
    /// They are those of the launcher.
    pub(crate) fn warm_up(&self, recent: &[String]) {
        const ROWS: usize = 10;

        // Reading an icon from a share or a stick can take seconds.
        let paths: Vec<String> =
            recent.iter().filter(|path| drives::is_fixed(path)).take(ROWS).cloned().collect();

        let started = thread::Builder::new().name("Icon warm-up".to_owned()).spawn(move || {
            // SAFETY: it only concerns this thread.
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
            let mut seen = HashSet::new();

            with_com(|| {
                for path in ["file.txt"].into_iter().chain(paths.iter().map(String::as_str)) {
                    let wanted = Wanted::new(path, path.ends_with('\\'), true);

                    if !seen.contains(&wanted.key) {
                        load(&wanted);
                        seen.insert(wanted.key);
                    }
                }
            });

            // What that read into memory is not needed again soon; the setting
            // up it did stays done.
            shell::trim_memory();
        });

        if let Err(error) = started {
            log::write(format_args!("icon warm-up failed: {error}"));
        }
    }
}

/// An icon the shell gave to this process. Any of its threads may use it, and
/// it goes with its last owner.
struct Icon(HICON);

// SAFETY: Windows keeps icons by process and not by thread.
unsafe impl Send for Icon {}

impl Drop for Icon {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: nobody else has it.
            let _ = unsafe { DestroyIcon(self.0) };
        }
    }
}

/// Asks the shell for one icon after the other, on a thread that is there for
/// as long as there is something to ask.
struct Lane {
    work: Arc<Work>,
    reply: Sender<(Key, Icon)>,
    /// The window's handle, as a number that may go to another thread.
    window: isize,
    load: Load,
}

#[derive(Default)]
struct Work {
    queue: Mutex<Queue>,
}

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Wanted>,
    /// What the shell is being asked for.
    current: Option<Wanted>,
    /// The id of the thread, while there is one.
    thread: Option<u32>,
}

impl Lane {
    /// Has these icons loaded, and no more those that still wait from before:
    /// their rows are gone. True when one of them is new.
    fn ask<'a>(&self, wanted: impl Iterator<Item = &'a Wanted>) -> bool {
        let mut queue = self.work.lock();
        let wanted: VecDeque<Wanted> =
            wanted.filter(|&wanted| queue.current.as_ref() != Some(wanted)).cloned().collect();
        let is_new = wanted.iter().any(|wanted| !queue.waiting.contains(wanted));
        queue.waiting = wanted;

        if is_new && queue.thread.is_none() {
            let (work, reply, window, load) = (self.work.clone(), self.reply.clone(), self.window, self.load);
            let started = thread::Builder::new()
                .name("Icons".to_owned())
                .spawn(move || with_com(|| work.serve(load, &reply, window)));

            match started {
                // SAFETY: the handle is open for as long as `thread` is there.
                Ok(thread) => queue.thread = Some(unsafe { GetThreadId(HANDLE(thread.as_raw_handle())) }),
                Err(error) => {
                    log::write(format_args!("icons could not be loaded: {error}"));
                    return false;
                }
            }
        } else if let Some(thread) = queue.thread.filter(|_| is_new) {
            // SAFETY: the message carries nothing. A thread that cannot get it
            // yet looks at the queue before it waits.
            let _ = unsafe { PostThreadMessageW(thread, WM_NULL, WPARAM(0), LPARAM(0)) };
        }

        is_new
    }
}

impl Work {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn serve(&self, load: Load, reply: &Sender<(Key, Icon)>, window: isize) {
        // Looking for a message is what lets the thread get any.
        // SAFETY: the structure is a message.
        let _ = unsafe { PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE) };

        while let Some(wanted) = self.next() {
            let icon = load(&wanted);

            if reply.send((wanted.key, icon)).is_ok() {
                // SAFETY: the message carries nothing, and a window that is
                // gone makes the call fail.
                let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_ICONS, WPARAM(0), LPARAM(0)) };
            }
        }
    }

    /// The next icon to load. Nothing when there was none for a while, and then
    /// the thread ends: what the shell set up for it takes time to set up again
    /// between two letters, and memory to keep.
    fn next(&self) -> Option<Wanted> {
        const LINGER: Duration = Duration::from_secs(5);

        let until = Instant::now() + LINGER;
        self.lock().current = None;

        loop {
            let left = until.saturating_duration_since(Instant::now());
            let mut queue = self.lock();

            if !queue.waiting.is_empty() || left.is_zero() {
                queue.current = queue.waiting.pop_front();

                if queue.current.is_none() {
                    queue.thread = None;
                }

                return queue.current.clone();
            }

            drop(queue);
            answer_messages(left);
        }
    }
}

/// Waits for messages and hands them on. What other programs added to the shell
/// may have windows on this thread, and others wait for those to answer.
fn answer_messages(longest: Duration) {
    let mut message = MSG::default();

    // SAFETY: the structure is a message, and there is nothing else to wait for.
    unsafe {
        MsgWaitForMultipleObjectsEx(None, longest.as_millis() as u32 + 1, QS_ALLINPUT, MWMO_INPUTAVAILABLE);

        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

fn with_com(act: impl FnOnce()) {
    // SAFETY: the thread enters and leaves COM once.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        act();

        if com.is_ok() {
            CoUninitialize();
        }
    }
}

/// An icon to ask the shell for.
#[derive(Clone, Debug, PartialEq)]
struct Wanted {
    key: Key,
    lookup: String,
    from_file: bool,
    is_directory: bool,
}

impl Wanted {
    fn new(path: &str, is_directory: bool, is_large: bool) -> Self {
        let Source { key, lookup, from_file } = Source::of(path, is_directory);
        Self { key: (is_large, key), lookup, from_file, is_directory }
    }
}

fn load(wanted: &Wanted) -> Icon {
    // While the shell gets ready for one thread, it tells another that all went
    // well and hands it no icon.
    static IS_READY: Once = Once::new();

    IS_READY.call_once(|| drop(ask_shell(&Wanted::new("file.txt", false, true))));
    ask_shell(wanted)
}

fn ask_shell(wanted: &Wanted) -> Icon {
    let mut info = SHFILEINFOW::default();
    let attributes = if wanted.is_directory { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    let mut flags = SHGFI_ICON | if wanted.key.0 { SHGFI_LARGEICON } else { SHGFI_SMALLICON };

    if !wanted.from_file {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }

    // SAFETY: the structure is as big as it says.
    let found = unsafe {
        SHGetFileInfoW(
            &HSTRING::from(&wanted.lookup),
            attributes,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };

    Icon(if found == 0 { HICON::default() } else { info.hIcon })
}

/// Which icon a path has: rows with the same key share it.
#[derive(Clone, Debug, PartialEq)]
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
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};
    use windows::Win32::UI::WindowsAndMessaging::{
        CopyIcon, GetIconInfo, ICONINFO, IDI_APPLICATION, LoadIconW, SMTO_NORMAL, SendMessageTimeoutW,
    };

    use findr_core::placement::Rect;

    use super::*;
    use crate::launcher::tests::window;

    /// The icons once all of them are there.
    fn all(icons: &Icons, rows: &[(&str, bool)], is_large: bool) -> Vec<HICON> {
        let until = Instant::now() + Duration::from_secs(10);

        loop {
            let found = icons.of(rows.iter().copied(), is_large);

            if rows.iter().all(|&(path, is_directory)| {
                icons.kept.borrow().contains_key(&Wanted::new(path, is_directory, is_large).key)
            }) {
                return found;
            }

            assert!(Instant::now() < until, "no icons for {rows:?}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// A shell that needs half a second for a file with "slow" in its name.
    fn some_icon(wanted: &Wanted) -> Icon {
        if wanted.lookup.contains("slow") {
            thread::sleep(Duration::from_millis(500));
        }

        // SAFETY: the icon is one of Windows' own, and the copy is for this
        // process.
        Icon(unsafe { CopyIcon(LoadIconW(None, IDI_APPLICATION).unwrap()) }.unwrap())
    }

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
    fn a_slow_icon_holds_up_neither_the_window_nor_the_other_icons() {
        let window = window(Rect::at(0, 0, 1, 1));
        let icons = Icons::with(window, some_icon);
        let rows = [(r"C:\a\slow.exe", false), (r"C:\a\b.txt", false), (r"C:\a", true)];
        let is_there = || icons.of(rows.into_iter(), true).iter().map(|icon| !icon.is_invalid()).collect();
        let timed = || {
            let started = Instant::now();
            let there: Vec<bool> = is_there();
            (there, started.elapsed())
        };

        let (there, took) = timed();
        assert_eq!(there, [false, true, true]);
        assert!(took < Duration::from_millis(250), "{took:?}");
        // Nothing new to wait for.
        let (there, took) = timed();
        assert_eq!(there, [false, true, true]);
        assert!(took < PATIENCE, "{took:?}");

        // The window is told once it is there.
        let told = || {
            let mut message = MSG::default();
            // SAFETY: the structure is a message.
            unsafe { PeekMessageW(&mut message, Some(window), WM_ICONS, WM_ICONS, PM_REMOVE) }.as_bool()
        };
        while told() {}
        assert!(!icons.take_in());
        assert!((0..500).any(|_| told() || {
            thread::sleep(Duration::from_millis(10));
            false
        }));
        assert!(icons.take_in() && !icons.take_in());
        assert_eq!(is_there(), [true; 3]);
    }

    /// Programs that add to the shell have windows on the thread that asks it,
    /// and whoever sends a message to all windows waits for each of them.
    #[test]
    fn windows_on_an_idle_icon_thread_still_answer() {
        static WINDOW: Mutex<isize> = Mutex::new(0);

        let icons = Icons::with(HWND::default(), |wanted| {
            *WINDOW.lock().unwrap() = window(Rect::at(0, 0, 1, 1)).0 as isize;
            some_icon(wanted)
        });
        all(&icons, &[("C:\\a.exe", false)], true);
        let window = HWND(*WINDOW.lock().unwrap() as *mut _);
        let answers = || {
            // SAFETY: the message carries nothing, and nothing waits longer.
            unsafe { SendMessageTimeoutW(window, WM_NULL, WPARAM(0), LPARAM(0), SMTO_NORMAL, 1000, None) }
        };
        assert_ne!(answers().0, 0);
        // And it still loads icons after that.
        all(&icons, &[("C:\\b.exe", false)], true);
    }

    #[test]
    fn icons_of_rows_that_are_gone_are_not_asked_for() {
        static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

        let icons = Icons::with(HWND::default(), |wanted| {
            ASKED.lock().unwrap().push(wanted.lookup.clone());
            some_icon(wanted)
        });
        icons.of([("C:\\slow.exe", false), ("C:\\b.exe", false), ("C:\\c.exe", false)].into_iter(), true);
        all(&icons, &[("C:\\c.exe", false), ("C:\\d.exe", false)], true);
        assert_eq!(*ASKED.lock().unwrap(), ["C:\\slow.exe", "C:\\c.exe", "C:\\d.exe"]);
    }

    #[test]
    fn icons_are_kept_until_there_are_too_many() {
        let icons = Icons::new(HWND::default());
        icons.warm_up(&[]);

        let rows = [(r"C:\a\x.txt", false), (r"D:\b\y.TXT", false), (r"C:\a", true)];
        let first = all(&icons, &rows, true);
        assert!(first.iter().all(|icon| !icon.is_invalid()), "{first:?}");
        assert_eq!(first[0], first[1]);
        assert_ne!(first[0], first[2]);

        // A bar has small ones of the same files, and the large ones stay.
        let small = all(&icons, &rows, false);
        assert!(width(small[0]) > 0 && width(small[0]) < width(first[0]));
        assert_eq!(all(&icons, &rows, true), first);
        icons.clear();
        assert!(icons.kept.borrow().is_empty());
        let first = all(&icons, &rows, true);

        // Those on screen outlast the others.
        let made_up: Vec<String> = (0..MOST).map(|number| format!(r"C:\x.made-up-{number}")).collect();
        let mut many: Vec<(&str, bool)> = made_up.iter().map(|path| (&**path, false)).collect();
        all(&icons, &many[..MOST - 2], true);
        assert_eq!(icons.kept.borrow().len(), MOST);
        many.clear();
        many.push((r"C:\x.one-more", false));
        many.extend(rows);
        assert_eq!(all(&icons, &many, true)[1..], first);
        assert_eq!(icons.kept.borrow().len(), 3);
    }
}
