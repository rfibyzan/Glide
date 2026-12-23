//! The icon in the notification area: the G lens in one color, dark on a light
//! taskbar and white on a dark one.

use std::cell::Cell;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFY_ICON_MESSAGE,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, GetSystemMetrics, HICON, LR_DEFAULTCOLOR, SM_CXSMICON,
};

use crate::launcher::WM_TRAY;
use crate::theme;

macro_rules! pictures {
    ($($size:literal),*) => {
        [$((
            $size,
            include_bytes!(concat!("../../../../src/Glide.App/Ui/Tray/tray-on-light-", $size, ".png")),
            include_bytes!(concat!("../../../../src/Glide.App/Ui/Tray/tray-on-dark-", $size, ".png")),
        )),*]
    };
}

/// Sizes with their pictures for a light and for a dark taskbar.
static PICTURES: [(i32, &[u8], &[u8]); 4] = pictures!(16, 20, 24, 32);

pub(crate) struct Tray {
    owner: HWND,
    icon: Cell<HICON>,
}

impl Tray {
    /// Shows the icon. Clicks on it reach `owner` as [`WM_TRAY`], with the mouse
    /// message in `lparam`.
    pub(crate) fn new(owner: HWND) -> Self {
        let tray = Self { owner, icon: Cell::new(picture(theme::taskbar_is_light())) };
        tray.show();
        tray
    }

    /// Shows the icon again after Explorer started anew and lost it.
    pub(crate) fn show(&self) {
        if !self.tell(NIM_ADD) {
            self.tell(NIM_MODIFY);
        }
    }

    /// Picks the picture that fits the taskbar as it is now.
    pub(crate) fn refresh(&self) {
        let old = self.icon.replace(picture(theme::taskbar_is_light()));
        self.tell(NIM_MODIFY);
        destroy(old);
    }

    fn tell(&self, what: NOTIFY_ICON_MESSAGE) -> bool {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.owner,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_TRAY,
            hIcon: self.icon.get(),
            ..Default::default()
        };

        for (to, from) in data.szTip.iter_mut().zip("Glide".encode_utf16()) {
            *to = from;
        }

        // SAFETY: the structure says how big it is.
        unsafe { Shell_NotifyIconW(what, &data) }.as_bool()
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.tell(NIM_DELETE);
        destroy(self.icon.get());
    }
}

fn destroy(icon: HICON) {
    if !icon.is_invalid() {
        // SAFETY: made by `picture`, and no longer shown.
        let _ = unsafe { DestroyIcon(icon) };
    }
}

/// The smallest picture that is not smaller than Windows' small icons.
fn picture(is_light: bool) -> HICON {
    // SAFETY: it only returns a number.
    let wanted = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let (_, on_light, on_dark) =
        PICTURES.iter().find(|(size, ..)| *size >= wanted).unwrap_or(&PICTURES[PICTURES.len() - 1]);
    let png = if is_light { on_light } else { on_dark };

    // SAFETY: the picture is complete and is copied. The number is the version
    // of the icon format.
    unsafe { CreateIconFromResourceEx(png, true, 0x0003_0000, wanted, wanted, LR_DEFAULTCOLOR) }
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_pictures_can_be_loaded() {
        for is_light in [true, false] {
            let icon = picture(is_light);
            assert!(!icon.is_invalid());
            destroy(icon);
        }
    }
}
