//! What Findr asks of Windows once a row is chosen: opening, showing in
//! Explorer, properties, dragging, and the clipboard.

use std::cell::Cell;
use std::path::Path;

use windows::Win32::Foundation::{DRAGDROP_S_DROP, HANDLE, HWND};
use windows::Win32::System::Com::{IBindCtx, IDataObject};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_UNICODETEXT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, OleInitialize,
};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Shell::{
    BHID_DataObject, ILCreateFromPathW, ILFree, IShellItem, SHCreateItemFromParsingName, SHOP_FILEPATH,
    SHObjectProperties, SHOpenFolderAndSelectItems, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXDRAG, SM_CYDRAG, SW_SHOW};
use windows::core::{HRESULT, HSTRING, Interface, PCWSTR, w};

use crate::log;

/// Opens a file, folder, program or address, as a double-click does.
pub(crate) fn open(target: &str, arguments: &str, folder: Option<&str>) -> bool {
    let (target, arguments, folder) =
        (HSTRING::from(target), HSTRING::from(arguments), folder.map(HSTRING::from));
    let optional = |text: &HSTRING| if text.is_empty() { PCWSTR::null() } else { PCWSTR(text.as_ptr()) };

    // SAFETY: the strings outlive the call.
    let started = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &target,
            optional(&arguments),
            folder.as_ref().map_or(PCWSTR::null(), optional),
            SW_SHOW,
        )
    };
    // Up to 32 is an error; anything else means nothing.
    started.0 as usize > 32
}

/// The memory of this process in MB: all of it that is in use, and the part no
/// other process shares.
pub(crate) fn memory_in_use() -> (f64, f64) {
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let mut memory = PROCESS_MEMORY_COUNTERS_EX { cb: size, ..Default::default() };
    // SAFETY: the structure says how big it is, and starts like the one the call
    // asks for.
    let _ = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut memory).cast(), size) };
    let megabytes = |bytes: usize| bytes as f64 / f64::from(1 << 20);
    (megabytes(memory.WorkingSetSize), megabytes(memory.PrivateUsage))
}

/// Opens the folder of a file in Explorer with the file selected.
pub(crate) fn show_in_folder(path: &str) -> bool {
    // SAFETY: the list is freed once, after its last use.
    unsafe {
        let item = ILCreateFromPathW(&HSTRING::from(path));

        if item.is_null() {
            return false;
        }

        let shown = SHOpenFolderAndSelectItems(item, None, 0);
        ILFree(Some(item));
        shown.is_ok()
    }
}

pub(crate) fn show_properties(path: &str) {
    // SAFETY: the string outlives the call.
    if !unsafe { SHObjectProperties(None, SHOP_FILEPATH, &HSTRING::from(path), None) }.as_bool() {
        log::write(format_args!("properties: SHObjectProperties failed for {path}"));
    }
}

/// Opens Windows Terminal in the folder, or the folder of a file. Without
/// Windows Terminal, the Command Prompt.
pub(crate) fn open_terminal(path: &str) {
    let folder = Some(path).filter(|path| Path::new(path).is_dir()).or_else(|| crate::rows::folder_of(path));
    let Some(folder) = folder.filter(|folder| Path::new(folder).is_dir()) else {
        return;
    };

    // The dot keeps the last backslash of a drive away from the quote.
    let arguments = format!(r#"-d "{}\.""#, folder.trim_end_matches('\\'));

    if !open("wt.exe", &arguments, Some(folder)) {
        open("cmd.exe", "", Some(folder));
    }
}

/// Whether the pointer has gone far enough from where the button went down to
/// mean a drag.
pub(crate) fn is_drag(from: (i32, i32), to: (i32, i32)) -> bool {
    let limit = |metric| unsafe { GetSystemMetrics(metric) }.max(4) / 2;
    (to.0 - from.0).abs() > limit(SM_CXDRAG) || (to.1 - from.1).abs() > limit(SM_CYDRAG)
}

/// Lets the user drag a file or folder out of the window, until the button is
/// released. Must run on the window's thread. True when it was dropped.
pub(crate) fn drag(owner: HWND, path: &str) -> bool {
    match try_drag(owner, path) {
        Ok(dropped) => dropped,
        Err(error) => {
            log::write(format_args!("drag of {path} failed: {error}"));
            false
        }
    }
}

fn try_drag(owner: HWND, path: &str) -> windows::core::Result<bool> {
    thread_local!(static OLE_IS_READY: Cell<bool> = const { Cell::new(false) });

    // Of the crate's version one cannot tell "dropped" from "cancelled".
    windows::core::link!("shell32.dll" "system" fn SHDoDragDrop(owner: HWND, data: *mut core::ffi::c_void, source: *mut core::ffi::c_void, allowed: u32, effect: *mut u32) -> HRESULT);

    // SAFETY: the pointers handed over are valid for the calls, and a missing
    // drop source means the shell's own.
    unsafe {
        if !OLE_IS_READY.get() {
            OleInitialize(None)?;
            OLE_IS_READY.set(true);
        }

        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None::<&IBindCtx>)?;
        let data: IDataObject = item.BindToHandler(None::<&IBindCtx>, &BHID_DataObject)?;
        let allowed = (DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK).0;
        let done = SHDoDragDrop(owner, data.as_raw(), std::ptr::null_mut(), allowed, &mut 0);
        done.ok()?;
        Ok(done == DRAGDROP_S_DROP)
    }
}

/// The clipboard, open for as long as this lives.
struct Clipboard;

impl Clipboard {
    fn open(owner: HWND) -> Option<Self> {
        // SAFETY: closed again when dropped.
        unsafe { OpenClipboard(Some(owner)) }.ok().map(|()| Self)
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: this program opened it.
        let _ = unsafe { CloseClipboard() };
    }
}

/// True when the text is on the clipboard.
pub(crate) fn copy(owner: HWND, text: &str) -> bool {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let Some(_open) = Clipboard::open(owner) else {
        return false;
    };

    // SAFETY: the block is as large as what is written to it. It is given to
    // the clipboard and not touched afterwards. When the clipboard does not
    // take it, those few bytes are lost, nothing worse.
    unsafe {
        let _ = EmptyClipboard();

        let Ok(block) = GlobalAlloc(GMEM_MOVEABLE, size_of_val(&*units)) else {
            return false;
        };
        let start = GlobalLock(block).cast::<u16>();

        if start.is_null() {
            return false;
        }

        start.copy_from_nonoverlapping(units.as_ptr(), units.len());
        let _ = GlobalUnlock(block);
        SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(block.0))).is_ok()
    }
}

pub(crate) fn pasted(owner: HWND) -> Option<String> {
    let _open = Clipboard::open(owner)?;

    // SAFETY: the block belongs to the clipboard, which stays open until the
    // text is copied; no more is read than the block holds.
    unsafe {
        let block = windows::Win32::Foundation::HGLOBAL(GetClipboardData(CF_UNICODETEXT.0.into()).ok()?.0);
        let start = GlobalLock(block).cast::<u16>();

        if start.is_null() {
            return None;
        }

        let units = std::slice::from_raw_parts(start, GlobalSize(block) / 2);
        let text = units.split(|&unit| unit == 0).next().map(String::from_utf16_lossy);
        let _ = GlobalUnlock(block);
        text
    }
}

/// Hands memory that is not in use back to Windows.
pub(crate) fn trim_memory() {
    // SAFETY: it only concerns this process.
    let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use findr_core::placement::Rect;

    use super::*;
    use crate::launcher::tests::window;

    /// Nothing is written here: the clipboard is that of whoever runs the
    /// tests.
    #[test]
    fn a_text_is_not_copied_while_another_window_has_the_clipboard() {
        let (opened, is_open) = mpsc::channel();
        let (done, is_done) = mpsc::channel::<()>();

        let other = thread::spawn(move || {
            let window = window(Rect::at(0, 0, 1, 1));
            // Any program may have it for a moment.
            let open = (0..100).find_map(|_| {
                Clipboard::open(window).or_else(|| {
                    thread::sleep(Duration::from_millis(10));
                    None
                })
            });
            opened.send(open.is_some()).unwrap();
            let _ = is_done.recv();
        });

        assert!(is_open.recv().unwrap());
        assert!(!copy(window(Rect::at(0, 0, 1, 1)), "text"));
        drop(done);
        other.join().unwrap();
    }
}
