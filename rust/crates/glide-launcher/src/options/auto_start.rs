//! "Start Glide when Windows starts". It is kept where Windows reads it and not
//! in the settings, so that the check mark always tells what will happen.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("Glide");

pub(crate) fn is_on() -> bool {
    is_on_in(KEY)
}

/// Has Windows start this program at sign-in, or no longer. False when it
/// refused.
pub(crate) fn set(is_on: bool) -> bool {
    // A test has no say in what starts with Windows.
    cfg!(test) || set_in(KEY, is_on)
}

fn is_on_in(key: PCWSTR) -> bool {
    let mut size = 0;
    // SAFETY: only the size is asked for.
    let found =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, key, NAME, RRF_RT_REG_SZ, None, None, Some(&mut size)) };
    // An empty text is a zero and nothing else.
    found == ERROR_SUCCESS && size > 2
}

fn set_in(key: PCWSTR, is_on: bool) -> bool {
    if !is_on {
        // SAFETY: the names are constants.
        let gone = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) };
        return gone == ERROR_SUCCESS || gone == ERROR_FILE_NOT_FOUND;
    }

    let Ok(program) = std::env::current_exe() else {
        return false;
    };

    let command = HSTRING::from(format!("\"{}\"", program.display()));
    let size = (command.len() + 1) * 2;
    // SAFETY: the text ends in a zero, which the size counts.
    let written = unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, key, NAME, REG_SZ.0, Some(command.as_ptr().cast()), size as u32)
    };
    written == ERROR_SUCCESS
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Registry::RegDeleteKeyW;

    use super::*;

    #[test]
    fn it_can_be_turned_on_and_off() {
        // Not the real key: that would start the test at every sign-in.
        let key = w!(r"Software\Glide.Test");
        assert!(set_in(key, false) && !is_on_in(key));
        assert!(set_in(key, true) && is_on_in(key));
        assert!(set_in(key, true) && is_on_in(key));
        assert!(set_in(key, false) && !is_on_in(key));
        // SAFETY: the name is a constant.
        let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, key) };
    }
}
