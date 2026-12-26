//! Reading a volume's MFT and change journal. Opening a volume needs
//! administrator rights, or the account the service runs under.

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;

use findr_core::index::builder::Block;
use findr_core::index::usn;
use windows::Win32::Foundation::{CloseHandle, ERROR_HANDLE_EOF, HANDLE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_BACKUP_NAME, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_SEQUENTIAL_SCAN, FILE_ID_DESCRIPTOR, FILE_ID_DESCRIPTOR_0,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdType, GetDriveTypeW,
    GetFinalPathNameByHandleW, GetLogicalDrives, GetVolumeInformationW, OpenFileById, VOLUME_NAME_DOS,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    FSCTL_ENUM_USN_DATA, FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_USN_JOURNAL, MFT_ENUM_DATA_V0,
    READ_USN_JOURNAL_DATA_V0, USN_JOURNAL_DATA_V0,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, Owned, PCWSTR};

use crate::stop::Stop;

/// The journal keeps data writes too; the kernel leaves those out for us.
const NAME_CHANGES: u32 = usn::FILE_CREATE | usn::FILE_DELETE | usn::RENAME_OLD_NAME | usn::RENAME_NEW_NAME;

/// A flood of changes must not keep one read going for ever.
const MAX_READS: usize = 64;

const DRIVE_FIXED: u32 = 3;

pub struct Volume {
    letter: char,
    file: File,
}

/// How far the journal has been read.
#[derive(Clone, Copy, Debug)]
pub struct Position {
    journal: u64,
    next: i64,
}

impl Volume {
    pub fn open(letter: char) -> io::Result<Self> {
        let device = format!(r"\\.\{letter}:");
        let file = OpenOptions::new()
            .read(true)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0)
            .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_SEQUENTIAL_SCAN).0)
            .open(&device)
            .map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("cannot open {device}, which needs administrator rights: {error}"),
                )
            })?;

        Ok(Self { letter, file })
    }

    /// What every path on the volume begins with, such as `C:\`.
    pub fn root(&self) -> String {
        format!(r"{}:\", self.letter)
    }

    /// The end of the journal: what is read from here on has yet to happen.
    pub fn position(&self) -> io::Result<Position> {
        let mut journal = USN_JOURNAL_DATA_V0::default();
        let size = size_of_val(&journal) as u32;

        // SAFETY: the output is a plain structure of the size given.
        unsafe { self.control(FSCTL_QUERY_USN_JOURNAL, None, 0, (&raw mut journal).cast(), size) }?;
        Ok(Position { journal: journal.UsnJournalID, next: journal.NextUsn })
    }

    /// Hands over the records of every file on the volume, by record number.
    /// Fails with [`ErrorKind::Interrupted`] once a stop is requested.
    pub fn read_all(&self, buffer: &mut [u8], stop: &Stop, visit: Block) -> io::Result<()> {
        let mut request = MFT_ENUM_DATA_V0 { HighUsn: i64::MAX, ..Default::default() };

        loop {
            if stop.is_requested() {
                return Err(ErrorKind::Interrupted.into());
            }

            // The answer begins with the number to go on from.
            let answer = self.read(FSCTL_ENUM_USN_DATA, &request, buffer)?;
            let Some((next, records)) = answer.split_first_chunk().filter(|(_, records)| !records.is_empty())
            else {
                return Ok(());
            };

            request.StartFileReferenceNumber = u64::from_le_bytes(*next);
            visit(records)?;
        }
    }

    /// Hands over the changes of names since `position`, and moves it on.
    pub fn read_changes(
        &self,
        position: &mut Position,
        buffer: &mut [u8],
        mut visit: impl FnMut(&[u8]),
    ) -> io::Result<()> {
        for _ in 0..MAX_READS {
            let request = READ_USN_JOURNAL_DATA_V0 {
                StartUsn: position.next,
                ReasonMask: NAME_CHANGES,
                UsnJournalID: position.journal,
                ..Default::default()
            };

            let answer = self.read(FSCTL_READ_USN_JOURNAL, &request, buffer)?;
            let Some((next, records)) = answer.split_first_chunk() else {
                return Ok(());
            };

            visit(records);
            let next = i64::from_le_bytes(*next);

            if next <= position.next {
                return Ok(());
            }

            position.next = next;

            if records.is_empty() {
                return Ok(());
            }
        }

        Ok(())
    }

    /// The path of a file or folder as it is now, or nothing when it is gone.
    pub fn path_of(&self, id: u64) -> Option<String> {
        if usn::number(id) == usn::ROOT { Some(self.root()) } else { path_by_id(&self.file, id) }
    }

    fn read<'a, T>(&self, code: u32, request: &T, buffer: &'a mut [u8]) -> io::Result<&'a [u8]> {
        let request_size = size_of::<T>() as u32;
        let size = buffer.len().try_into().unwrap_or(u32::MAX);

        // SAFETY: the kernel reads the request and writes the buffer, each
        // within the size given.
        let length = unsafe {
            let request = Some((&raw const *request).cast());
            self.control(code, request, request_size, buffer.as_mut_ptr().cast(), size)
        }?;
        Ok(&buffer[..length as usize])
    }

    /// # Safety
    ///
    /// Both pointers must be good for as many bytes as the sizes say.
    unsafe fn control(
        &self,
        code: u32,
        request: Option<*const c_void>,
        request_size: u32,
        answer: *mut c_void,
        answer_size: u32,
    ) -> io::Result<u32> {
        let mut length = 0;

        let done = unsafe {
            DeviceIoControl(
                HANDLE(self.file.as_raw_handle()),
                code,
                request,
                request_size,
                Some(answer),
                answer_size,
                Some(&mut length),
                None,
            )
        };

        match done {
            // The end of the MFT.
            Err(error) if error.code() == ERROR_HANDLE_EOF.to_hresult() => Ok(0),
            Err(error) => {
                Err(io::Error::other(format!("request 0x{code:08X} failed on {}: {error}", self.letter)))
            }
            Ok(()) => Ok(length),
        }
    }
}

/// The path of the file with this id on the volume that `neighbour` is on.
pub fn path_by_id(neighbour: &File, id: u64) -> Option<String> {
    let descriptor = FILE_ID_DESCRIPTOR {
        dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32,
        Type: FileIdType,
        Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: id as i64 },
    };

    // SAFETY: the descriptor holds an id of the type it names, and the handle
    // is owned here alone.
    let file = unsafe {
        Owned::new(
            OpenFileById(
                HANDLE(neighbour.as_raw_handle()),
                &descriptor,
                FILE_READ_ATTRIBUTES.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                FILE_FLAG_BACKUP_SEMANTICS,
            )
            .ok()?,
        )
    };

    let mut path = vec![0; 1024];

    loop {
        // SAFETY: the length of the buffer goes with it.
        let length = unsafe { GetFinalPathNameByHandleW(*file, &mut path, VOLUME_NAME_DOS) } as usize;

        if length == 0 {
            return None;
        }

        if length < path.len() {
            let path = String::from_utf16_lossy(&path[..length]);
            return Some(path.strip_prefix(r"\\?\").map(str::to_owned).unwrap_or(path));
        }

        path.resize(length + 1, 0);
    }
}

/// The letters of the fixed drives with an NTFS volume.
pub fn fixed_ntfs() -> Vec<char> {
    // SAFETY: it only returns a set of bits.
    let drives = unsafe { GetLogicalDrives() };

    ('A'..='Z')
        .enumerate()
        .filter(|&(bit, letter)| drives & (1 << bit) != 0 && is_fixed_ntfs(letter))
        .map(|(_, letter)| letter)
        .collect()
}

fn is_fixed_ntfs(letter: char) -> bool {
    let root = HSTRING::from(format!(r"{letter}:\"));
    let mut system = [0; 32];

    // SAFETY: the root is a terminated string, and the length of the buffer
    // goes with it.
    let is_known = unsafe {
        GetDriveTypeW(&root) == DRIVE_FIXED
            && GetVolumeInformationW(&root, None, None, None, None, Some(&mut system)).is_ok()
    };

    is_known && String::from_utf16_lossy(&system).trim_end_matches('\0').eq_ignore_ascii_case("NTFS")
}

/// The service's account may read whole volumes, but the right is switched off
/// until asked for. Without it, opening a volume fails and says so.
pub fn enable_backup_privilege() {
    // SAFETY: the structures are plain and live through the calls, and the
    // token is closed once.
    unsafe {
        let mut token = HANDLE::default();

        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token).is_err() {
            return;
        }

        let mut luid = LUID::default();

        if LookupPrivilegeValueW(PCWSTR::null(), SE_BACKUP_NAME, &mut luid).is_ok() {
            let privileges = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
            };
            let _ = AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None);
        }

        let _ = CloseHandle(token);
    }
}
