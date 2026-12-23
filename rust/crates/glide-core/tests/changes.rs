//! Recording changes and saving them: what the replay of the C# service in
//! `service_parity.rs` does not reach.

use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use glide_core::index::changes::{Changes, Recorder};
use glide_core::index::delta::IndexDelta;
use glide_core::index::usn::{DIRECTORY, FILE_CREATE, FILE_DELETE, Record};

struct File(PathBuf);

impl File {
    fn new(name: &str) -> Self {
        Self(std::env::temp_dir().join(format!("glide-changes-{name}-{}.delta", std::process::id())))
    }

    fn text(&self) -> String {
        std::fs::read_to_string(&self.0).unwrap()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn path(path: &str) -> String {
    path.to_owned()
}

fn apply(recorder: &mut Recorder, id: u64, name: &str, reason: u32, attributes: u32) -> bool {
    let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    recorder.apply(&Record { id, parent: 40, attributes, reason, name: &name }, |_| Some(path(r"C:\work")))
}

#[test]
fn a_search_reads_back_what_was_saved() {
    let file = File::new("read-back");
    let mut changes = Changes::default();
    changes.add(path(r"C:\work\build\old.txt"), false);
    changes.add(path(r"C:\work\build two\keep.txt"), false);
    changes.remove_tree(path(r"C:\work\build"));
    changes.remove(path(r"C:\relatório.pdf"));
    changes.add(path(r"C:\work\build"), true);
    changes.add(path(r"C:\work\build\new.txt"), false);
    changes.save(&file.0).unwrap();

    let read = IndexDelta::parse(&file.text());
    let added =
        [(r"C:\work\build two\keep.txt", false), (r"C:\work\build", true), (r"C:\work\build\new.txt", false)];
    assert_eq!(read.added(), added.map(|(name, is_directory)| (path(name), is_directory)));
    assert!(read.hides(r"C:\WORK\build\old.txt") && read.hides(r"C:\RELATÓRIO.pdf"));
    assert!(!read.hides(r"C:\work\build three\a.txt"));
}

#[test]
fn no_changes_mean_no_file() {
    let file = File::new("empty");
    Changes::default().save(&file.0).unwrap();
    std::fs::write(&file.0, "glide-delta 2\n-\tC:\\old.txt\n").unwrap();
    Changes::default().save(&file.0).unwrap();
    assert!(!file.0.exists());
}

// The C# launcher opens the file so that nobody may replace it meanwhile.
#[test]
fn a_file_that_cannot_be_replaced_now_is_saved_later() {
    let file = File::new("held");
    std::fs::write(&file.0, "the old changes").unwrap();
    let mut changes = Changes::default();
    changes.add(path(r"C:\a.txt"), false);

    let reader = OpenOptions::new().read(true).share_mode(1).open(&file.0).unwrap();
    assert!(changes.save(&file.0).is_err());
    assert!(Changes::default().save(&file.0).is_err());
    assert!(!file.0.with_extension("delta.tmp").exists());
    drop(reader);

    assert_eq!(file.text(), "the old changes");
    changes.save(&file.0).unwrap();
    assert_eq!(file.text(), "glide-delta 2\n+\tf\tC:\\a.txt\n");
}

// node_modules: thousands of folders, each reported deleted on its own.
#[test]
fn a_big_tree_deleted_from_the_bottom_up_leaves_one_folder() {
    let file = File::new("big-tree");
    let mut changes = Changes::default();

    for i in 0..20_000 {
        changes.add(format!(r"C:\app\node_modules\p{}\f{i}.js", i % 3000), false);
    }

    let started = Instant::now();

    for i in 0..3000 {
        changes.remove_tree(format!(r"C:\app\node_modules\p{i}"));
    }

    changes.remove_tree(path(r"C:\app\node_modules"));
    changes.save(&file.0).unwrap();

    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    assert_eq!(file.text(), "glide-delta 2\n-\tC:\\app\\node_modules\nx\tC:\\app\\node_modules\n");
    assert_eq!((changes.len(), changes.trees()), (2, 1));
}

#[test]
fn many_deleted_folders_ask_for_a_rebuild() {
    let mut recorder = Recorder::default();

    for id in 0..200 {
        assert!(apply(&mut recorder, id, &format!("d{id}"), FILE_DELETE, DIRECTORY));
    }

    assert!(!recorder.needs_rebuild());
    apply(&mut recorder, 200, "one more", FILE_DELETE, DIRECTORY);
    assert!(recorder.needs_rebuild());

    recorder.reset();
    assert!(!recorder.needs_rebuild() && recorder.changes().is_empty());
}

#[test]
fn a_folder_is_looked_up_once() {
    let mut recorder = Recorder::default();
    let mut lookups = 0;

    for id in 0..10 {
        let record = Record { id, parent: 40, attributes: 0, reason: FILE_CREATE, name: &[b'a', 0] };
        recorder.apply(&record, |_| {
            lookups += 1;
            Some(path(r"C:\"))
        });
    }

    assert_eq!(lookups, 1);
    assert_eq!(recorder.changes().len(), 1);
}

#[test]
fn a_removal_explains_only_records_read_with_it_or_just_before() {
    let mut recorder = Recorder::default();
    let lost = |recorder: &mut Recorder| {
        let record = Record { id: 1, parent: 7, attributes: 0, reason: FILE_CREATE, name: &[b'a', 0] };
        recorder.apply(&record, |_| None);
        recorder.end_batch();
    };

    lost(&mut recorder);
    apply(&mut recorder, 7, "folder 7", FILE_DELETE, DIRECTORY);
    recorder.end_batch();
    recorder.end_batch();
    assert!(!recorder.needs_rebuild());

    // Record 7 was used again, for a folder that nothing accounts for.
    lost(&mut recorder);
    recorder.end_batch();
    assert!(recorder.needs_rebuild());
}
