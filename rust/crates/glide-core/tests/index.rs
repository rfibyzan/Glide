//! How a search treats index files: chunk borders, several volumes, deltas,
//! damage, and files replaced under it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::slice;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use glide_core::constraints::Constraints;
use glide_core::index::file::{ASCII_PATH_FLAG, DIRECTORY_FLAG, HEADER_SIZE, VERSION, resolve};
use glide_core::index::search::{SCAN_CHUNK_BYTES, SearchError, count, covers_scope, search};
use glide_core::priority::Priorities;
use glide_core::scorer::{SearchResult, Terms};
use glide_core::settings::FileSearch;
use glide_core::text;

/// A folder of its own for each test, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("glide-core-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn index(&self, name: &str, paths: &[String]) -> PathBuf {
        let index = self.0.join(name);
        std::fs::write(&index, index_bytes(paths)).unwrap();
        index
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An index as the service writes it; a path ending in a backslash is a folder.
fn index_bytes(paths: &[String]) -> Vec<u8> {
    let mut records = Vec::new();

    for path in paths {
        let name = path.trim_end_matches('\\');
        let directory = if name.len() < path.len() { DIRECTORY_FLAG } else { 0 };
        records.push(directory | if name.is_ascii() { ASCII_PATH_FLAG } else { 0 });
        records.extend_from_slice(name.as_bytes());
        records.push(0);
    }

    let mut bytes = b"GLIDX002".to_vec();
    bytes.extend(VERSION.to_le_bytes());
    bytes.extend((paths.len() as u32).to_le_bytes());
    bytes.extend(0u64.to_le_bytes());
    bytes.extend((HEADER_SIZE as u64).to_le_bytes());
    bytes.extend((records.len() as u64).to_le_bytes());
    bytes.extend(records);
    bytes
}

fn default_priorities() -> Priorities {
    Priorities::new(&FileSearch::default())
}

fn run(indexes: &[PathBuf], query: &str, limit: usize) -> Result<Vec<SearchResult>, SearchError> {
    search(indexes, query, limit, None, &default_priorities(), &AtomicBool::new(false))
}

fn paths(rows: Vec<SearchResult>) -> Vec<String> {
    rows.into_iter().map(|row| row.path).collect()
}

fn owned(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|&path| path.to_owned()).collect()
}

/// Every rule applied to every path, then sorted: no chunks, no early exits.
fn plain_scan(all: &[String], query: &str, limit: usize) -> Vec<(String, i32)> {
    let (terms, priorities) = (Terms::new(query), default_priorities());
    let mut rows: Vec<_> = all
        .iter()
        .filter_map(|path| terms.score(path, &priorities, i32::MIN).map(|score| (path.clone(), score)))
        .collect();

    rows.sort_by(|(a, a_score), (b, b_score)| {
        let name_len = |path| text::utf16_len(text::name_of(path));
        b_score.cmp(a_score).then(name_len(a).cmp(&name_len(b))).then_with(|| text::compare(a, b))
    });
    rows.truncate(limit);
    rows
}

// Every record is 64 bytes, so each chunk begins exactly on a record; the ones
// there are what a wrong border would drop, repeat or misread.
#[test]
fn records_on_chunk_borders_are_found_once() {
    let folder = Folder::new();
    let per_chunk = SCAN_CHUNK_BYTES as usize / 64;

    for (parent, name) in [("folder", "ascii.gidx"), ("fólde", "other.gidx")] {
        let mut expected = Vec::new();
        let all: Vec<String> = (0..per_chunk * 3 + 100)
            .map(|i| {
                let on_border = matches!(i % per_chunk, 0 | 1) || i % per_chunk == per_chunk - 1;
                let kind = if on_border { "hitt" } else { "miss" };
                let mut path = format!(r"C:\data\{parent}\{kind}-{i:06}-file-name");
                path.push_str(&"_".repeat(58 - path.len()));
                path.push_str(".txt");

                if on_border {
                    expected.push(path.clone());
                }

                path
            })
            .collect();

        let index = folder.index(name, &all);
        assert_eq!(std::fs::metadata(&index).unwrap().len(), (HEADER_SIZE + all.len() * 64) as u64);

        let mut found = paths(run(&[index], "hitt", 500).unwrap());
        found.sort();
        assert_eq!(found, expected);
    }
}

#[test]
fn parallel_scan_of_several_volumes_ranks_like_a_plain_one() {
    let folder = Folder::new();
    let c: Vec<String> = (0..90_000)
        .map(|i| match i {
            _ if i % 1000 == 0 => {
                format!(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Report {i}.lnk")
            }
            _ if i % 500 == 0 => {
                format!(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\r-e-p-o-r-t {i}.lnk")
            }
            _ if i % 5 == 0 => format!(r"C:\data\area{}\report-{i}.txt", i % 97),
            _ => format!(r"C:\data\area{}\record-{i}.txt", i % 97),
        })
        .collect();
    let d: Vec<String> = (0..90_000)
        .map(|i| match i {
            _ if i % 600 == 0 => format!(r"D:\data\.git\report{i}"),
            _ if i % 300 == 0 => format!(r"D:\data\node_modules\report{i}"),
            _ if i % 7 == 0 => format!(r"D:\data\área{}\Report-{i}.md", i % 89),
            _ => format!(r"D:\data\área{}\reader-😀-{i}.md", i % 89),
        })
        .collect();
    let indexes = [folder.index("index-c.gidx", &c), folder.index("index-d.gidx", &d)];
    let all: Vec<String> = c.into_iter().chain(d).collect();

    for index in &indexes {
        assert!(std::fs::metadata(index).unwrap().len() > 2 * SCAN_CHUNK_BYTES);
    }

    for (query, limit) in [("report", 50), ("r", 100), ("data 77", 20), ("área", 60), ("zzzz", 5)] {
        let expected = plain_scan(&all, query, limit);

        for _ in 0..5 {
            let rows = run(&indexes, query, limit).unwrap();
            assert_eq!(rows.into_iter().map(|row| (row.path, row.score)).collect::<Vec<_>>(), expected);
        }
    }

    let cancelled = search(&indexes, "report", 50, None, &default_priorities(), &AtomicBool::new(true));
    assert!(matches!(cancelled, Err(SearchError::Cancelled)));
}

#[test]
fn a_delta_that_hides_the_best_rows_does_not_shorten_the_list() {
    let folder = Folder::new();
    let mut all: Vec<String> = (0..20_000).map(|i| format!(r"C:\gone\report{i}")).collect();
    all.extend((0..60).map(|i| format!(r"C:\kept\a-longer-report-name-{i:02}.txt")));
    let index = folder.index("index-c.gidx", &all);

    std::fs::write(
        folder.0.join("index-c.delta"),
        "glide-delta 2\nx\tC:\\GONE\n+\tf\tC:\\gone\\report new\n",
    )
    .unwrap();

    let found = paths(run(slice::from_ref(&index), "report", 50).unwrap());
    assert_eq!(found.len(), 50);
    assert_eq!(found[0], r"C:\gone\report new");
    assert!(found[1..].iter().all(|path| path.starts_with(r"C:\kept\")));

    // Read again once the file changes, and gone when the file is.
    std::fs::write(folder.0.join("index-c.delta"), "glide-delta 1\n-\tC:\\kept\\none\n").unwrap();
    assert_eq!(paths(run(slice::from_ref(&index), "report", 1).unwrap()), [r"C:\gone\report0"]);
    std::fs::remove_file(folder.0.join("index-c.delta")).unwrap();
    assert_eq!(paths(run(&[index], "report", 1).unwrap()), [r"C:\gone\report0"]);
}

#[test]
fn damaged_and_foreign_files_are_errors() {
    let folder = Folder::new();
    let whole = index_bytes(&owned(&[r"C:\report.txt", r"C:\docs\"]));
    let mut other_version = whole.clone();
    other_version[8] = 3;
    let mut endless = whole.clone();
    endless[32..40].fill(0xFF);

    for (name, bytes) in [
        ("text.gidx", b"not an index".as_slice()),
        ("long text.gidx", [b'x'; 100].as_slice()),
        ("empty.gidx", b"".as_slice()),
        ("cut in a record.gidx", &whole[..HEADER_SIZE + 2]),
        ("cut after a record.gidx", &whole[..whole.len() - 3]),
        ("version.gidx", &other_version),
        ("endless.gidx", &endless),
    ] {
        let path = folder.0.join(name);
        std::fs::write(&path, bytes).unwrap();
        assert!(matches!(run(&[path], "report", 5), Err(SearchError::Io(_))), "{name}");
    }

    assert!(matches!(run(&[folder.0.join("missing.gidx")], "report", 5), Err(SearchError::Io(_))));
}

#[test]
fn a_file_replaced_during_a_search_never_mixes_old_and_new() {
    let folder = Folder::new();
    // Records of different lengths, so a border from one file is wrong in the other.
    let old: Vec<String> = (0..60_000).map(|i| format!(r"C:\old folder\some report {i:06}.txt")).collect();
    let new: Vec<String> = (0..90_000).map(|i| format!(r"C:\new\report{i:06}")).collect();
    let known: [HashSet<&String>; 2] = [old.iter().collect(), new.iter().collect()];
    let versions = [index_bytes(&old), index_bytes(&new)];
    let index = folder.0.join("index-c.gidx");
    std::fs::write(&index, &versions[0]).unwrap();

    let done = AtomicBool::new(false);

    std::thread::scope(|scope| {
        scope.spawn(|| {
            let next = folder.0.join("next.tmp");

            for round in 1.. {
                if done.load(Ordering::Relaxed) {
                    break;
                }

                std::fs::write(&next, &versions[round % 2]).unwrap();
                std::fs::rename(&next, &index).expect("a search must not block the service");
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        });

        let mut answered = 0;

        for _ in 0..100 {
            let Ok(rows) = run(slice::from_ref(&index), "report", 50) else {
                continue;
            };

            answered += 1;
            let found = paths(rows);
            assert_eq!(found.len(), 50);
            assert!(known.iter().any(|version| found.iter().all(|path| version.contains(path))), "{found:?}");
        }

        done.store(true, Ordering::Relaxed);
        assert!(answered > 80, "only {answered} searches of 100 were answered");
    });
}

#[test]
fn an_empty_query_lists_the_first_rows_across_files() {
    let folder = Folder::new();
    let first = folder.index("a.gidx", &owned(&[r"C:\b.txt", r"C:\docs\"]));
    let second = folder.index("b.gidx", &owned(&[r"D:\x", r"D:\y"]));
    let indexes = [first.clone(), second];

    let rows = run(&indexes, "", 3).unwrap();
    assert!(rows[1].is_directory && !rows[0].is_directory);
    assert_eq!(paths(rows), [r"C:\b.txt", r"C:\docs", r"D:\x"]);
    assert!(run(&indexes, "docs", 0).unwrap().is_empty());
    assert!(run(&[], "docs", 5).unwrap().is_empty());
    assert_eq!(count(&first).unwrap(), 2);
}

#[test]
fn a_very_long_path_is_read_whole() {
    let folder = Folder::new();
    let deep = format!(r"C:\{}\target-file.txt", [r"segment"; 4000].join("\\"));
    let mut all: Vec<String> = (0..4000).map(|i| format!(r"C:\filler\{i}")).collect();
    all.push(deep.clone());

    assert_eq!(paths(run(&[folder.index("a.gidx", &all)], "target", 5).unwrap()), [deep]);
}

#[test]
fn index_files_are_found_by_folder_or_name() {
    let folder = Folder::new();
    let d = folder.index("index-D.gidx", &owned(&[r"D:\x"]));
    let c = folder.index("index-c.gidx", &owned(&[r"C:\x"]));
    std::fs::write(folder.0.join("broken.gidx"), "no").unwrap();
    std::fs::write(folder.0.join("index-c.delta"), "glide-delta 2\n").unwrap();

    assert_eq!(resolve(&folder.0), [c.clone(), d.clone()]);
    assert_eq!(resolve(&c), slice::from_ref(&c));
    assert!(resolve(&folder.0.join("broken.gidx")).is_empty());

    let below_d = Constraints::new(false, false, &[] as &[&str], Some(r"d:\x"));
    assert!(covers_scope(&d, below_d.as_ref()) && !covers_scope(&c, below_d.as_ref()));
    assert!(covers_scope(Path::new("other.gidx"), below_d.as_ref()) && covers_scope(&c, None));
}
