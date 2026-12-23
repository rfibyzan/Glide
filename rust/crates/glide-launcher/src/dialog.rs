//! The open and save dialogs of other programs, driven from outside through
//! their windows: a path is typed into the name box and confirmed.

use glide_core::placement::Rect;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetDlgItem, GetParent, GetWindowRect, GetWindowTextW, IDOK,
    IsWindow, IsWindowVisible, PostMessageW, SendMessageW, WM_COMMAND, WM_GETTEXT, WM_SETTEXT,
};
use windows::core::BOOL;

use crate::gdi;

pub(crate) const CLASS: &str = "#32770";

/// The name box of an open dialog.
const NAME_COMBO: i32 = 0x047C;

#[derive(Clone, Copy)]
pub(crate) struct FileDialog {
    pub(crate) window: HWND,
    name_box: HWND,
}

impl FileDialog {
    /// Every message box has the same class, so a dialog only counts when it
    /// shows a folder and has a box for a name.
    pub(crate) fn of(window: HWND) -> Option<Self> {
        if class_of(window) != CLASS {
            return None;
        }

        let mut shows_folder = false;
        let mut first_edit = None;

        for child in children(window) {
            match &*class_of(child) {
                "SHELLDLL_DefView" | "DUIViewWndClassName" => shows_folder = true,
                "Edit" if first_edit.is_none() && is_visible(child) => first_edit = Some(child),
                _ => {}
            }
        }

        if !shows_folder {
            return None;
        }

        // An open dialog has a combo box with a known number. Elsewhere, as in
        // a save dialog, the first box is the one for the name.
        // SAFETY: a window that is gone has no children.
        let combo = unsafe { GetDlgItem(Some(window), NAME_COMBO) }.ok();
        let name_box = combo.and_then(|combo| match &*class_of(combo) {
            "Edit" => Some(combo),
            _ => children(combo).into_iter().find(|&child| class_of(child) == "Edit" && is_visible(child)),
        });

        Some(Self { window, name_box: name_box.or(first_edit)? })
    }

    pub(crate) fn is_open(&self) -> bool {
        is_window(self.window) && is_window(self.name_box)
    }

    /// Where the part with the name box and the buttons begins on screen.
    pub(crate) fn panel_top(&self) -> Option<i32> {
        // SAFETY: a window that is gone has no parent.
        let parent = unsafe { GetParent(self.name_box) }.ok();
        let combo =
            parent.filter(|&parent| parent != self.window && class_of(parent).starts_with("ComboBox"));
        let area = window_rect(combo.unwrap_or(self.name_box))?;
        (area.height() > 0).then_some(area.top)
    }

    /// Goes to a folder, or chooses a file. Confirming a folder leaves its path
    /// in the name box; when that takes a name the user typed, the name is
    /// returned, to be put back in a moment.
    pub(crate) fn enter(&self, path: &str, is_folder: bool) -> Option<NameToRestore> {
        let typed = text_of(self.name_box);
        let path = if is_folder && !path.ends_with('\\') { format!(r"{path}\") } else { path.to_owned() };
        set_text(self.name_box, &path);

        // SAFETY: the message carries no pointers.
        unsafe {
            let button = GetDlgItem(Some(self.window), IDOK.0).unwrap_or_default();
            let _ = PostMessageW(
                Some(self.window),
                WM_COMMAND,
                WPARAM(IDOK.0 as usize),
                LPARAM(button.0 as isize),
            );
        }

        let is_name = !typed.is_empty() && !typed.contains([':', '\\', '/']);
        (is_folder && is_name).then_some(NameToRestore { name_box: self.name_box, name: typed })
    }
}

pub(crate) struct NameToRestore {
    name_box: HWND,
    name: String,
}

impl NameToRestore {
    pub(crate) fn restore(&self) {
        if is_window(self.name_box) {
            set_text(self.name_box, &self.name);
        }
    }
}

/// Every dialog on screen, whether Glide takes it for a file dialog, and the
/// classes of the windows in it.
pub(crate) fn describe_all() -> String {
    let mut text = String::new();

    for dialog in top_level().into_iter().filter(|&window| is_visible(window) && class_of(window) == CLASS) {
        let found = FileDialog::of(dialog);
        let name_box = found.map_or(0, |found| found.name_box.0 as usize);
        let mut classes: Vec<_> = children(dialog)
            .into_iter()
            .map(|child| class_of(child) + if is_visible(child) { "" } else { "(hidden)" })
            .collect();
        classes.sort_unstable();
        classes.dedup();

        text += &format!(
            "0x{:X} \"{}\" fileDialog={} edit=0x{name_box:X}\n   children: {}\n",
            dialog.0 as usize,
            title_of(dialog),
            found.is_some(),
            classes.join(", ")
        );
    }

    if text.is_empty() { "no visible #32770 windows\n".to_owned() } else { text }
}

// SAFETY, for every call below: a handle of a window that is gone makes them
// fail and nothing else, and the buffers are as long as the calls are told.

pub(crate) fn is_window(window: HWND) -> bool {
    unsafe { IsWindow(Some(window)) }.as_bool()
}

fn is_visible(window: HWND) -> bool {
    unsafe { IsWindowVisible(window) }.as_bool()
}

pub(crate) fn class_of(window: HWND) -> String {
    let mut name = [0; 64];
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

pub(crate) fn title_of(window: HWND) -> String {
    let mut title = [0; 512];
    let length = unsafe { GetWindowTextW(window, &mut title) };
    String::from_utf16_lossy(&title[..length.max(0) as usize])
}

pub(crate) fn window_rect(window: HWND) -> Option<Rect> {
    let mut area = Default::default();
    unsafe { GetWindowRect(window, &mut area) }.ok()?;
    Some(gdi::from_win(area))
}

fn text_of(window: HWND) -> String {
    let mut text = [0u16; 1024];
    let (room, start) = (WPARAM(text.len()), LPARAM(text.as_mut_ptr() as isize));
    let length = unsafe { SendMessageW(window, WM_GETTEXT, Some(room), Some(start)) };
    String::from_utf16_lossy(&text[..(length.0.max(0) as usize).min(text.len() - 1)])
}

fn set_text(window: HWND, text: &str) {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe { SendMessageW(window, WM_SETTEXT, None, Some(LPARAM(text.as_ptr() as isize))) };
}

fn children(window: HWND) -> Vec<HWND> {
    let mut found = Vec::new();
    let _ = unsafe { EnumChildWindows(Some(window), Some(collect), LPARAM(&raw mut found as isize)) };
    found
}

fn top_level() -> Vec<HWND> {
    let mut found = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut found as isize)) };
    found
}

extern "system" fn collect(window: HWND, found: LPARAM) -> BOOL {
    // SAFETY: both callers pass a list that lives until the last call.
    unsafe { &mut *(found.0 as *mut Vec<HWND>) }.push(window);
    true.into()
}
