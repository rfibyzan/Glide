//! Finding a folder's path by its id, which the service does for every change.
//! Any file on a volume can stand in for the volume, so this needs no
//! administrator rights.

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use glide_service::volume::{fixed_ntfs, path_by_id};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, GetFileInformationByHandle,
};

fn open(folder: &Path) -> File {
    OpenOptions::new().read(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(folder).unwrap()
}

fn id(folder: &Path) -> u64 {
    let folder = open(folder);
    let mut information = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open and the structure is written whole.
    unsafe { GetFileInformationByHandle(HANDLE(folder.as_raw_handle()), &mut information) }.unwrap();
    u64::from(information.nFileIndexHigh) << 32 | u64::from(information.nFileIndexLow)
}

#[test]
fn folders_are_found_by_their_id() {
    let top = std::env::temp_dir().join(format!("glide-paths-{}", std::process::id()));
    let deep = top.join("Ünï 😀").join(vec!["segment-of-a-long-path".repeat(10); 6].join("\\"));
    std::fs::create_dir_all(&deep).unwrap();
    let volume = open(&top);

    for folder in [&top, &deep] {
        // Without short names, and with the prefix of a long path.
        let whole = folder.canonicalize().unwrap();
        let expected = whole.to_str().unwrap().strip_prefix(r"\\?\").unwrap();
        assert_eq!(path_by_id(&volume, id(folder)).as_deref(), Some(expected));
    }

    assert!(deep.as_os_str().len() > 1024);
    let deleted = id(&deep);
    std::fs::remove_dir_all(top.join("Ünï 😀")).unwrap();
    assert_eq!(path_by_id(&volume, deleted), None);

    drop(volume);
    std::fs::remove_dir_all(&top).unwrap();
}

#[test]
fn the_system_drive_is_followed() {
    let system = std::env::var("SystemDrive").unwrap();
    assert!(fixed_ntfs().contains(&system.chars().next().unwrap()));
}
