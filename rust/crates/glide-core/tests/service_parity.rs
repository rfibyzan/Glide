//! Replays the journal records `tests/Glide.Parity` recorded from the C# index
//! service: the same records must make the same index and the same delta.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use glide_core::index::builder::{self, Block};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexRun {
    quiet_folder: Option<String>,
    entries: u32,
    records: u64,
    directories: usize,
    quiet: HashSet<u64>,
}

fn shared(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../parity/service").join(name)
}

fn cases<T: serde::de::DeserializeOwned>(name: &str) -> T {
    serde_json::from_slice(&std::fs::read(shared(name)).unwrap()).unwrap()
}

#[test]
fn the_same_records_make_the_same_index() {
    let records = std::fs::read(shared("records.bin")).unwrap();
    let expected = std::fs::read(shared("index.gidx")).unwrap();
    let index = std::env::temp_dir().join(format!("glide-service-parity-{}.gidx", std::process::id()));

    let mut read = |visit: Block| -> io::Result<()> {
        let mut rest = records.as_slice();

        while let Some((length, after)) = rest.split_first_chunk() {
            let (block, after) = after.split_at(u32::from_le_bytes(*length) as usize);
            visit(block)?;
            rest = after;
        }

        Ok(())
    };

    for run in cases::<Vec<IndexRun>>("records.json") {
        let built = builder::build(&index, r"C:\", run.quiet_folder.as_deref(), &mut read).unwrap();
        let bytes = std::fs::read(&index).unwrap();
        std::fs::remove_file(&index).unwrap();

        assert!(bytes == expected, "the index differs at byte {:?}", first_difference(&bytes, &expected));
        assert_eq!(built.quiet, run.quiet, "{:?}", run.quiet_folder);
        assert_eq!(
            (built.entries, built.records, built.directories),
            (run.entries, run.records, run.directories)
        );
    }
}

fn first_difference(a: &[u8], b: &[u8]) -> Option<usize> {
    a.iter().zip(b).position(|(a, b)| a != b)
}
