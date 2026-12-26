//! Where Findr keeps its files.

use std::path::PathBuf;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_ProgramData, FOLDERID_RoamingAppData, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath,
};
use windows::core::GUID;

use crate::index::file;

/// Where the service keeps the index files.
pub fn index_folder() -> Option<PathBuf> {
    Some(known(&FOLDERID_ProgramData)?.join("Findr"))
}

/// The index files the service wrote, one per volume, by name.
pub fn installed_indexes() -> Vec<PathBuf> {
    let Some(folder) = index_folder() else {
        return Vec::new();
    };

    let mut indexes = file::resolve(&folder);
    indexes.retain(|index| {
        let name = index.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        name.starts_with("index-")
    });
    indexes
}

/// A file of the user's, such as `settings.json`.
pub fn user_file(name: &str) -> Option<PathBuf> {
    Some(known(&FOLDERID_RoamingAppData)?.join("Findr").join(name))
}

/// A file of the user's that stays on this machine, such as a log.
pub fn local_file(name: &str) -> Option<PathBuf> {
    Some(known(&FOLDERID_LocalAppData)?.join("Findr").join(name))
}

/// The user's own folder, such as `C:\Users\Ana`.
pub fn profile() -> Option<PathBuf> {
    known(&FOLDERID_Profile)
}

fn known(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the returned string is copied before it is freed, once, with the
    // function its documentation asks for.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let copy = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.as_ptr().cast()));
        copy
    }
}
