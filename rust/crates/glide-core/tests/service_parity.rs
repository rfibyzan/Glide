//! Replays the journal records `tests/Glide.Parity` recorded from the C# index
//! service: the same records must make the same index and the same delta.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use glide_core::index::builder::{self, Block};
use glide_core::index::changes::Recorder;
use glide_core::index::quiet::ChangeFilter;
use glide_core::index::usn::Record;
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

/// The first element of the file; the batches follow it.
#[derive(Deserialize)]
struct Volume {
    folders: Vec<(u64, String)>,
    quiet: HashSet<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Batch {
    lost: HashSet<u64>,
    records: Vec<JournalRecord>,
    count: usize,
    trees: usize,
    quiet: usize,
    needs_rebuild: bool,
    /// The delta file, empty when there is none; not saved after every batch.
    saved: Option<String>,
    reset: bool,
}

#[derive(Deserialize)]
struct JournalRecord {
    id: u64,
    parent: u64,
    attributes: u32,
    reason: u32,
    name: String,
    relevant: bool,
    changed: bool,
}

#[test]
fn the_same_changes_make_the_same_delta() {
    let mut elements: Vec<serde_json::Value> = cases("changes.json");
    let volume: Volume = serde_json::from_value(elements.remove(0)).unwrap();
    let file = std::env::temp_dir().join(format!("glide-service-parity-{}.delta", std::process::id()));
    let mut filter = ChangeFilter::new(volume.quiet.clone());
    let mut recorder = Recorder::default();

    for (at, batch) in elements.into_iter().enumerate() {
        let batch: Batch = serde_json::from_value(batch).unwrap();
        let path_of = |id| {
            let found = volume.folders.iter().find(|(folder, _)| *folder == id && !batch.lost.contains(&id));
            found.map(|(_, path)| path.clone())
        };

        for expected in &batch.records {
            let name: Vec<u8> = expected.name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let record = Record {
                id: expected.id,
                parent: expected.parent,
                attributes: expected.attributes,
                reason: expected.reason,
                name: &name,
            };
            let relevant = filter.is_relevant(&record);
            let changed = relevant && recorder.apply(&record, path_of);
            assert_eq!((relevant, changed), (expected.relevant, expected.changed), "batch {at}: {record:?}");
        }

        recorder.end_batch();

        if let Some(saved) = &batch.saved {
            recorder.changes().save(&file).unwrap();
            assert_eq!(&std::fs::read_to_string(&file).unwrap_or_default(), saved, "batch {at}");
        }

        assert_eq!(recorder.needs_rebuild(), batch.needs_rebuild, "batch {at}");
        assert_eq!(filter.quiet_folders(), batch.quiet, "batch {at}");
        assert_eq!((recorder.changes().len(), recorder.changes().trees()), (batch.count, batch.trees));

        if batch.reset {
            recorder.reset();
            filter = ChangeFilter::new(volume.quiet.clone());
        }
    }

    let _ = std::fs::remove_file(&file);
}
