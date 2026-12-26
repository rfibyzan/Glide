//! What an index build does when something goes wrong, and with names no test
//! volume has. `service_parity.rs` compares what it writes with recorded files.

use std::io::{self, Read};
use std::path::PathBuf;

use findr_core::index::builder::{Block, build};
use findr_core::index::{file, usn};

const NAME_AT: usize = 60;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("findr-builder-{name}-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn files(&self) -> Vec<String> {
        let entries = std::fs::read_dir(&self.0).unwrap();
        entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn record(id: u64, parent: u64, name: &str, attributes: u32) -> Vec<u8> {
    let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut record = vec![0; (NAME_AT + name.len()).next_multiple_of(8)];
    let length = record.len() as u32;
    record[..4].copy_from_slice(&length.to_le_bytes());
    record[4] = 2;
    record[8..16].copy_from_slice(&id.to_le_bytes());
    record[16..24].copy_from_slice(&parent.to_le_bytes());
    record[52..56].copy_from_slice(&attributes.to_le_bytes());
    record[56..58].copy_from_slice(&(name.len() as u16).to_le_bytes());
    record[58] = NAME_AT as u8;
    record[NAME_AT..NAME_AT + name.len()].copy_from_slice(&name);
    record
}

fn paths(index: &std::path::Path) -> Vec<String> {
    let bytes = std::fs::read(index).unwrap();
    let header = file::read_header(&file::open(index).unwrap()).unwrap();
    let mut paths = Vec::new();
    let mut rest = &bytes[file::HEADER_SIZE..];

    // The flags come first, and may be zero like the end of a path.
    while let [_, after @ ..] = rest {
        let end = after.iter().position(|&byte| byte == 0).unwrap();
        paths.push(String::from_utf8(after[..end].to_vec()).unwrap());
        rest = &after[end + 1..];
    }

    assert_eq!(paths.len(), header.count as usize);
    paths
}

#[test]
fn a_failed_build_leaves_the_old_index_and_nothing_else() {
    let folder = Folder::new("failed");
    let index = folder.0.join("index-c.gidx");
    std::fs::write(&index, "the old index").unwrap();
    let block = [record(10, 5, "docs", usn::DIRECTORY), record(11, 10, "a.txt", 0)].concat();

    for failing_pass in [1, 2] {
        let mut pass = 0;
        let mut read = |visit: Block| {
            pass += 1;
            visit(&block)?;
            if pass == failing_pass { Err(io::Error::other("the volume is gone")) } else { Ok(()) }
        };

        assert!(build(&index, r"C:\", None, &mut read).is_err());
        assert_eq!(std::fs::read(&index).unwrap(), b"the old index");
        assert_eq!(folder.files(), ["index-c.gidx"]);
    }

    assert!(
        build(&folder.0.join("missing").join("a.gidx"), r"C:\", None, &mut |visit| visit(&block)).is_err()
    );
}

#[test]
fn an_index_is_replaced_while_a_search_reads_it() {
    let folder = Folder::new("open");
    let index = folder.0.join("index-c.gidx");
    std::fs::write(&index, "the old index").unwrap();
    let mut reader = file::open(&index).unwrap();

    build(&index, r"C:\", None, &mut |visit| visit(&record(10, 5, "docs", usn::DIRECTORY))).unwrap();

    let mut old = String::new();
    reader.read_to_string(&mut old).unwrap();
    assert_eq!(old, "the old index");
    assert_eq!(paths(&index), [r"C:\docs"]);
    assert_eq!(folder.files(), ["index-c.gidx"]);
}

#[test]
fn very_long_names_and_paths_are_kept_whole() {
    let folder = Folder::new("long");
    let index = folder.0.join("index-c.gidx");
    let long = "é".repeat(20_000);
    let mut block = record(10, 5, &long, usn::DIRECTORY);
    block.extend(record(11, 10, &long, 0));

    build(&index, r"C:\", None, &mut |visit| visit(&block)).unwrap();
    assert_eq!(paths(&index), [format!(r"C:\{long}"), format!(r"C:\{long}\{long}")]);
}

#[test]
fn a_volume_without_records_makes_an_empty_index() {
    let folder = Folder::new("empty");
    let index = folder.0.join("index-c.gidx");
    let built = build(&index, r"C:\", None, &mut |_| Ok(())).unwrap();

    assert_eq!((built.entries, built.records, built.directories), (0, 0, 0));
    assert!(paths(&index).is_empty());
}
