//! What Glide is told about other programs, with nothing loaded into them:
//! letters typed into a file list, which window is in front, and where the
//! window under a bar goes.

use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::thread;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_NUMPAD0, VK_NUMPAD9, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, EVENT_OBJECT_DESTROY, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZESTART, GUI_INMENUMODE, GUI_POPUPMENUMODE, GUITHREADINFO,
    GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetParent, GetWindowThreadProcessId, KBDLLHOOKSTRUCT,
    MSG, PostMessageW, PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_KEYDOWN, WM_QUIT,
};

use crate::launcher::{self, WM_TYPED};
use crate::{dialog, log};

// Set by the window's thread, read by the hook's.
static TARGET: AtomicIsize = AtomicIsize::new(0);
static IN_EXPLORER: AtomicBool = AtomicBool::new(false);
static IN_DIALOGS: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);

/// Has letters typed into the file list of Explorer or of a file dialog sent to
/// `target` as [`WM_TYPED`]. Can be called again to change its mind.
///
/// Windows waits for a keyboard hook at every key pressed anywhere, so it has a
/// thread of its own that never does anything else.
pub(crate) fn catch_typing(target: HWND, in_explorer: bool, in_dialogs: bool) {
    static STARTED: Once = Once::new();

    TARGET.store(target.0 as isize, Ordering::Relaxed);
    IN_EXPLORER.store(in_explorer, Ordering::Relaxed);
    IN_DIALOGS.store(in_dialogs, Ordering::Relaxed);

    if in_explorer || in_dialogs {
        STARTED.call_once(|| {
            let thread = thread::Builder::new().name("Keyboard hook".to_owned()).stack_size(128 * 1024);

            if let Err(error) = thread.spawn(run_keyboard_hook) {
                log::write(format_args!("keyboard hook could not be started: {error}"));
            }
        });
    }
}

pub(crate) fn stop_catching() {
    let thread = THREAD.swap(0, Ordering::Relaxed);

    if thread != 0 {
        // SAFETY: the message carries nothing.
        let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

fn run_keyboard_hook() {
    // SAFETY: the hook is removed by the thread that set it, before it ends.
    unsafe {
        THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
        let module = GetModuleHandleW(None).ok().map(Into::into);

        let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0) {
            Ok(hook) => hook,
            Err(error) => {
                log::write(format_args!("keyboard hook unavailable: {error}"));
                return;
            }
        };

        let mut message = MSG::default();

        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }

        let _ = UnhookWindowsHookEx(hook);
    }
}

extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let wanted = IN_EXPLORER.load(Ordering::Relaxed) || IN_DIALOGS.load(Ordering::Relaxed);

    if code >= 0 && wparam.0 as u32 == WM_KEYDOWN && wanted {
        // SAFETY: for this kind of hook, `lparam` points to this structure.
        let key = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) }.vkCode;

        if let Some(typed) = typed(key, is_down)
            && let Some(window) = focused_file_list()
        {
            let target = HWND(TARGET.load(Ordering::Relaxed) as *mut _);
            // SAFETY: the message carries a letter and a handle.
            let _ = unsafe {
                PostMessageW(Some(target), WM_TYPED, WPARAM(typed.into()), LPARAM(window.0 as isize))
            };
            // Taken: the list itself would jump to a file with that letter.
            return LRESULT(1);
        }
    }

    // SAFETY: passes on what came in.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// The letter or digit a key types, in lower case. Every other key stays with
/// Explorer, and so does any with Ctrl, Alt or Win. Shift with a digit is a
/// sign on most keyboards.
fn typed(key: u32, is_down: impl Fn(VIRTUAL_KEY) -> bool) -> Option<u8> {
    const PAD_0: u32 = VK_NUMPAD0.0 as u32;
    const PAD_9: u32 = VK_NUMPAD9.0 as u32;

    if [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(&is_down) {
        return None;
    }

    match key {
        0x41..=0x5A => Some(key as u8 + 32),
        _ if is_down(VK_SHIFT) => None,
        0x30..=0x39 => Some(key as u8),
        PAD_0..=PAD_9 => Some(b'0' + (key - PAD_0) as u8),
        _ => None,
    }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: it only reads the keyboard.
    unsafe { GetAsyncKeyState(key.0.into()) < 0 }
}

/// The Explorer window or file dialog in front, when its file list has the
/// keyboard: not the address bar, a name being changed or an open menu. Runs
/// inside the hook, so it only asks Windows what it knows at once.
fn focused_file_list() -> Option<HWND> {
    // SAFETY: a window that is gone makes these calls fail and nothing else.
    unsafe {
        let window = GetForegroundWindow();
        let wanted = match &*dialog::class_of(window) {
            "CabinetWClass" => &IN_EXPLORER,
            dialog::CLASS => &IN_DIALOGS,
            _ => return None,
        };

        if !wanted.load(Ordering::Relaxed) {
            return None;
        }

        let thread = GetWindowThreadProcessId(window, None);
        let mut state = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(thread, &mut state).ok()?;

        let is_menu_open = state.flags.0 & (GUI_INMENUMODE.0 | GUI_POPUPMENUMODE.0) != 0;
        let is_list = dialog::class_of(state.hwndFocus) == "DirectUIHWND"
            && dialog::class_of(GetParent(state.hwndFocus).ok()?) == "SHELLDLL_DefView";
        (!is_menu_open && is_list).then_some(window)
    }
}

/// A subscription to events of other windows. They arrive on the thread that
/// asked, between its messages.
pub(crate) struct Watch(HWINEVENTHOOK);

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the hook was set by this thread and is removed once.
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}

/// Reports every window of another program that comes to the front.
pub(crate) fn watch_foreground() -> Option<Watch> {
    // SAFETY: the callback stays where it is.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };

    let is_set = !hook.is_invalid();
    log::write(if is_set { "foreground watch installed" } else { "foreground watch could not be installed" });
    is_set.then_some(Watch(hook))
}

/// Reports when a window moves, closes or is minimized. Only its own thread is
/// listened to, so the many events of other programs never get here.
pub(crate) fn watch_window(window: HWND) -> Vec<Watch> {
    let mut process = 0;
    // SAFETY: as above; the number has a place to go.
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };

    if thread == 0 {
        return Vec::new();
    }

    [EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_DESTROY, EVENT_SYSTEM_MINIMIZESTART]
        .into_iter()
        .map(|event| unsafe {
            SetWinEventHook(event, event, None, Some(on_window_event), process, thread, WINEVENT_OUTOFCONTEXT)
        })
        .filter(|hook| !hook.is_invalid())
        .map(Watch)
        .collect()
}

extern "system" fn on_foreground(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if object == 0 {
        launcher::with(|launcher| launcher.on_foreground(window));
    }
}

extern "system" fn on_window_event(
    _: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    // The window itself and not one of its controls.
    if object == 0 && child == 0 {
        launcher::with(|launcher| launcher.on_dialog_event(window, event == EVENT_OBJECT_LOCATIONCHANGE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_letters_and_digits_are_taken() {
        let none = |_| false;
        let with = |held: VIRTUAL_KEY| move |key| key == held;

        assert_eq!(typed(b'A'.into(), none), Some(b'a'));
        assert_eq!(typed(b'Z'.into(), with(VK_SHIFT)), Some(b'z'));
        assert_eq!(typed(b'7'.into(), none), Some(b'7'));
        assert_eq!(typed(b'7'.into(), with(VK_SHIFT)), None);
        assert_eq!(typed(VK_NUMPAD9.0.into(), none), Some(b'9'));

        for held in [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN] {
            assert_eq!(typed(b'A'.into(), with(held)), None);
        }

        for key in [0x71, 0x2E, 0x28, 0x20, 0x0D, 0xBE] {
            assert_eq!(typed(key, none), None, "{key:X}");
        }
    }
}
