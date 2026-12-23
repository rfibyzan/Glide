//! Makes an index file from every record of a volume, read twice: once for the
//! folders, once for the files, which are written as they come. Only folders
//! are held in memory.

use std::collections::HashSet;
use std::io;
use std::path::Path;

use super::directories::Directories;
use super::quiet::{FolderRules, Kind};
use super::usn;
use super::writer::IndexWriter;

/// Records before this one are NTFS's own files, such as `$MFT`, in the root.
const FIRST_USER_RECORD: u64 = 16;

/// Takes one block of records.
pub type Block<'a> = &'a mut dyn FnMut(&[u8]) -> io::Result<()>;

pub struct Built {
    pub entries: u32,
    pub records: u64,
    pub directories: usize,
    /// Record numbers of the folders whose changes are not followed.
    pub quiet: HashSet<u64>,
}

/// Replaces the index at `path`. `read` hands over all records of the volume
/// `root`, such as `C:\`, and is called twice; `own` is the service's folder.
/// After an error the old index is still there.
pub fn build(
    path: &Path,
    root: &str,
    own: Option<&str>,
    read: &mut dyn FnMut(Block) -> io::Result<()>,
) -> io::Result<Built> {
    let mut directories = Directories::default();
    let mut records = 0;

    read(&mut |block| {
        for record in usn::records(block) {
            records += 1;

            if record.is_directory() && !record.is_root() {
                directories.add(&record);
            }
        }

        Ok(())
    })?;

    directories.link();

    let rules = FolderRules::new(own);
    let mut writer = IndexWriter::create(path)?;
    let mut written = vec![false; directories.len()];
    let mut quiet = HashSet::new();
    let mut folder = root.to_owned();
    let mut chain = Vec::new();

    for (row, written) in written.iter_mut().enumerate() {
        if !directories.path(row, root.len(), &mut folder, &mut chain) {
            continue;
        }

        let kind = rules.kind(&folder);

        if kind != Kind::Normal {
            quiet.insert(directories.number(row));
        }

        if kind != Kind::Metadata {
            *written = true;
            writer.write(&folder, true)?;
        }
    }

    // Files of one folder often follow each other, so its path is kept. The
    // root is no row, and is `None` here.
    let mut kept = None;
    let mut file = String::new();

    read(&mut |block| {
        for record in usn::records(block) {
            if record.is_directory() || record.is_root() {
                continue;
            }

            let parent = match usn::number(record.parent) {
                usn::ROOT if usn::number(record.id) < FIRST_USER_RECORD => continue,
                usn::ROOT => None,
                number => match directories.find(number) {
                    Some(row) if written[row] => Some(row),
                    _ => continue,
                },
            };

            if kept != Some(parent) {
                kept = Some(parent);

                if let Some(row) = parent {
                    directories.path(row, root.len(), &mut folder, &mut chain);
                    folder.push('\\');
                } else {
                    folder.truncate(root.len());
                }
            }

            file.clear();
            file.push_str(&folder);
            record.push_name(&mut file);
            writer.write(&file, false)?;
        }

        Ok(())
    })?;

    let directories = written.iter().filter(|&&written| written).count();
    Ok(Built { entries: writer.finish()?, records, directories, quiet })
}
