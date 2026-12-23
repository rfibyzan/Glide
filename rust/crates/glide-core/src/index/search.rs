//! Searching index files by streaming them. Nothing is mapped or kept but one
//! read buffer per worker, so a query costs a sequential read and no memory
//! that has to stay.

use std::fs::File;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use super::delta;
use super::file::{self, ASCII_PATH_FLAG, DIRECTORY_FLAG};
use super::reader::{self, RecordReader};
use crate::constraints::Constraints;
use crate::priority::Priorities;
use crate::scorer::{SearchResult, Terms, TopList};

/// How much of an index one worker scans before taking the next piece.
pub const SCAN_CHUNK_BYTES: u64 = 1024 * 1024;

const PARALLEL_THRESHOLD_BYTES: u64 = 2 * 1024 * 1024;
const MAX_WORKERS: usize = 8;
const ROWS_PER_CANCEL_CHECK: u32 = 4096;

const MAX_DELTA_OVERFETCH: usize = 1000;
const ROWS_PER_DELETED_FOLDER: usize = 50;
const MAX_REFETCH: usize = 16_000;

/// Attempts at a scan whose files the service replaces meanwhile.
const MAX_ATTEMPTS: u32 = 4;

#[derive(Debug)]
pub enum SearchError {
    Io(io::Error),
    /// A newer query took over; there is nothing to show.
    Cancelled,
}

impl From<io::Error> for SearchError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Cancelled => f.write_str("The search was cancelled."),
        }
    }
}

impl std::error::Error for SearchError {}

/// Everything about a query but the files it runs over.
struct Scan<'a> {
    terms: &'a Terms,
    constraints: Option<&'a Constraints>,
    priorities: &'a Priorities,
    cancel: &'a AtomicBool,
}

/// The best rows over several index files, one per volume, ranked as if every
/// path were in one index, with the service's recent changes laid over them. A
/// query without terms or constraints lists the first rows as stored.
pub fn search(
    indexes: &[PathBuf],
    query: &str,
    limit: usize,
    constraints: Option<&Constraints>,
    priorities: &Priorities,
    cancel: &AtomicBool,
) -> Result<Vec<SearchResult>, SearchError> {
    let terms = Terms::new(query);

    if limit == 0 {
        return Ok(Vec::new());
    }

    if terms.is_empty() && constraints.is_none() {
        return Ok(first_rows(indexes, limit)?);
    }

    let volumes: Vec<_> = indexes
        .iter()
        .filter(|index| covers_scope(index, constraints))
        .map(|index| (index.as_path(), delta::load_for(index)))
        .collect();

    // The delta hides rows the index still has, so more are fetched than shown.
    // A deleted folder can hide many and counts for more than one.
    let wanted: Vec<_> = volumes
        .iter()
        .map(|(index, delta)| {
            let hidden = delta.removed_count() + delta.removed_tree_count() * ROWS_PER_DELETED_FOLDER;
            (*index, limit + hidden.min(MAX_DELTA_OVERFETCH))
        })
        .collect();

    let scan = Scan { terms: &terms, constraints, priorities, cancel };
    let scanned = scan.volumes(&wanted)?;
    let mut merged = TopList::new(limit);

    for (((index, delta), (_, fetch)), mut rows) in volumes.iter().zip(wanted).zip(scanned) {
        let mut fetch = fetch;

        // Too much was hidden and the index has more: a folder deleted with
        // thousands of matches in it must not leave the list short.
        while fetch < MAX_REFETCH
            && rows.len() == fetch
            && rows.iter().filter(|row| !delta.hides(&row.path)).take(limit).count() < limit
        {
            fetch = (fetch * 4).min(MAX_REFETCH);
            rows = scan.volumes(&[(*index, fetch)])?.remove(0);
        }

        for row in rows.iter().filter(|row| !delta.hides(&row.path)) {
            // Best first: once one is turned away, so is the rest.
            if !merged.offer(row.score, &row.path, row.is_directory) {
                break;
            }
        }

        for (path, is_directory) in delta.added() {
            if constraints.is_none_or(|rules| rules.accepts(path, *is_directory))
                && let Some(score) = terms.score(path, priorities, merged.floor())
            {
                merged.offer(score, path, *is_directory);
            }
        }
    }

    let mut rows = merged.into_rows();

    for row in &mut rows {
        row.positions = terms.highlight(&row.path);
    }

    Ok(rows)
}

/// How many paths an index holds.
pub fn count(index: &Path) -> io::Result<u32> {
    Ok(file::read_header(&file::open(index)?)?.count)
}

/// The service names files `index-c.gidx`, one per volume, so a query below
/// `D:\` can skip the others. Files named differently are always searched.
pub fn covers_scope(index: &Path, constraints: Option<&Constraints>) -> bool {
    let Some(drive) = constraints.and_then(Constraints::scope_drive) else {
        return true;
    };

    match index.file_stem().and_then(|stem| stem.to_str()).map(str::as_bytes) {
        Some([prefix @ .., volume])
            if prefix.eq_ignore_ascii_case(b"index-") && volume.is_ascii_alphabetic() =>
        {
            volume.to_ascii_uppercase() == drive
        }
        _ => true,
    }
}

fn first_rows(indexes: &[PathBuf], limit: usize) -> io::Result<Vec<SearchResult>> {
    let mut rows = Vec::new();
    let mut reader = RecordReader::new();

    for index in indexes {
        let file = file::open(index)?;
        let header = file::read_header(&file)?;
        reader.seek(header.records_offset, header.records_offset + header.records_length);

        while rows.len() < limit {
            let Some(record) = reader.next(&file)? else {
                break;
            };

            rows.push(SearchResult {
                path: String::from_utf8_lossy(record.path).into_owned(),
                is_directory: record.flags & DIRECTORY_FLAG != 0,
                score: 0,
                positions: Vec::new(),
            });
        }
    }

    Ok(rows)
}

/// The pieces of a scan, cut from the files as they were at one moment.
struct Plan<'a> {
    volumes: Vec<Volume<'a>>,
    chunks: Vec<Chunk>,
    bytes: u64,
}

struct Volume<'a> {
    path: &'a Path,
    limit: usize,
    identity: Identity,
}

/// Tells an index from the one that replaced it at the same path.
type Identity = (u64, u64, u64);

fn identity(file: &File) -> io::Result<Identity> {
    let file = file.metadata()?;
    Ok((file.last_write_time(), file.creation_time(), file.file_size()))
}

struct Chunk {
    volume: usize,
    start: u64,
    end: u64,
}

impl<'a> Plan<'a> {
    fn new(wanted: &[(&'a Path, usize)]) -> io::Result<Self> {
        let mut plan = Self { volumes: Vec::with_capacity(wanted.len()), chunks: Vec::new(), bytes: 0 };

        for (volume, &(path, limit)) in wanted.iter().enumerate() {
            let file = file::open(path)?;
            let header = file::read_header(&file)?;
            let cuts = reader::cut(&file, header, SCAN_CHUNK_BYTES)?;

            plan.chunks.extend(cuts.into_iter().map(|(start, end)| Chunk { volume, start, end }));
            plan.volumes.push(Volume { path, limit, identity: identity(&file)? });
            plan.bytes += header.records_length;
        }

        Ok(plan)
    }
}

impl Scan<'_> {
    /// The best rows of each index, given how many are wanted. The files are cut
    /// into chunks the workers take in turn, so a small volume does not wait for
    /// a large one.
    fn volumes(&self, wanted: &[(&Path, usize)]) -> Result<Vec<Vec<SearchResult>>, SearchError> {
        for _ in 0..MAX_ATTEMPTS {
            if let Some(rows) = self.run(&Plan::new(wanted)?)? {
                return Ok(rows);
            }
        }

        Err(io::Error::other("The index files keep changing.").into())
    }

    /// `None` when the service replaced a file after the plan was made: the
    /// chunks do not fit the new one.
    fn run(&self, plan: &Plan) -> Result<Option<Vec<Vec<SearchResult>>>, SearchError> {
        let Plan { volumes, chunks, bytes } = plan;
        let cpus = thread::available_parallelism().map_or(1, usize::from);
        let workers =
            if *bytes < PARALLEL_THRESHOLD_BYTES { 1 } else { MAX_WORKERS.min(cpus).min(chunks.len()) };
        let next = AtomicUsize::new(0);
        let work = || self.work(volumes, chunks, &next);

        let parts = thread::scope(|scope| {
            let others: Vec<_> = (1..workers).map(|_| scope.spawn(work)).collect();
            let mut parts = vec![work()];
            parts.extend(others.into_iter().map(|worker| worker.join().expect("a scan worker panicked")));
            parts
        });

        let mut best: Vec<_> = volumes.iter().map(|volume| TopList::new(volume.limit)).collect();

        for part in parts {
            let Some(lists) = part? else {
                return Ok(None);
            };

            for (best, list) in best.iter_mut().zip(lists) {
                for row in list.into_rows() {
                    if !best.offer(row.score, &row.path, row.is_directory) {
                        break;
                    }
                }
            }
        }

        Ok(Some(best.into_iter().map(TopList::into_rows).collect()))
    }

    fn work(
        &self,
        volumes: &[Volume],
        chunks: &[Chunk],
        next: &AtomicUsize,
    ) -> Result<Option<Vec<TopList>>, SearchError> {
        // Windows runs reads on one handle one after the other, so each worker
        // opens its own.
        let mut files = Vec::with_capacity(volumes.len());

        for volume in volumes {
            let file = file::open(volume.path)?;

            if identity(&file)? != volume.identity {
                return Ok(None);
            }

            files.push(file);
        }

        let mut lists: Vec<_> = volumes.iter().map(|volume| TopList::new(volume.limit)).collect();
        let mut reader = RecordReader::new();
        let mut units = Vec::new();

        while let Some(chunk) = chunks.get(next.fetch_add(1, Ordering::Relaxed)) {
            reader.seek(chunk.start, chunk.end);
            self.chunk(&files[chunk.volume], &mut reader, &mut units, &mut lists[chunk.volume])?;
        }

        Ok(Some(lists))
    }

    fn chunk(
        &self,
        file: &File,
        reader: &mut RecordReader,
        units: &mut Vec<u16>,
        top: &mut TopList,
    ) -> Result<(), SearchError> {
        let mut until_check = 0;

        while let Some(record) = reader.next(file)? {
            if until_check == 0 {
                until_check = ROWS_PER_CANCEL_CHECK;

                if self.cancel.load(Ordering::Relaxed) {
                    return Err(SearchError::Cancelled);
                }
            }

            until_check -= 1;

            let is_directory = record.flags & DIRECTORY_FLAG != 0;
            let is_ascii = record.flags & ASCII_PATH_FLAG != 0;

            if self.constraints.is_some_and(|rules| !rules.accepts_bytes(record.path, is_directory)) {
                continue;
            }

            let score = if is_ascii && self.terms.is_ascii() {
                self.terms.score_bytes(record.path, self.priorities, top.floor())
            } else {
                units.clear();
                units.extend(String::from_utf8_lossy(record.path).encode_utf16());
                self.terms.score_units(units, self.priorities, top.floor())
            };

            if let Some(score) = score {
                top.offer_bytes(score, record.path, is_ascii, is_directory);
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::FileSearch;

    #[test]
    fn a_plan_is_dropped_when_its_file_was_replaced() {
        let path = std::env::temp_dir().join(format!("glide-plan-{}.gidx", std::process::id()));
        let write = |name: &str| {
            let mut bytes = b"GLIDX002\x02\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\x28\0\0\0\0\0\0\0".to_vec();
            bytes.extend((name.len() as u64 + 2).to_le_bytes());
            bytes.push(ASCII_PATH_FLAG);
            bytes.extend(name.bytes().chain([0]));
            std::fs::write(&path, bytes).unwrap();
        };
        let scan = Scan {
            terms: &Terms::new("report"),
            constraints: None,
            priorities: &Priorities::new(&FileSearch::default()),
            cancel: &AtomicBool::new(false),
        };

        write(r"C:\report");
        let plan = Plan::new(&[(&path, 5)]).unwrap();
        assert_eq!(scan.run(&plan).unwrap().unwrap()[0].len(), 1);

        write(r"C:\another report");
        assert!(scan.run(&plan).unwrap().is_none());
        assert_eq!(scan.volumes(&[(&path, 5)]).unwrap()[0][0].path, r"C:\another report");
        std::fs::remove_file(&path).unwrap();
    }
}
