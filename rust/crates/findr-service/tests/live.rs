//! The service on a real volume, into a folder of the test's own. It needs an
//! elevated prompt: `cargo test -p findr-service -- --ignored`.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use findr_core::index::search;
use findr_core::priority::Priorities;
use findr_core::settings::FileSearch;
use findr_service::log::Log;
use findr_service::stop::Stop;
use findr_service::{volume, worker};

/// A folder for one test, and the volume its service follows. It is on the volume
/// that holds the build, and not the temporary folder, which is a quiet one.
struct Folder(PathBuf, char);

impl Folder {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
        std::fs::create_dir_all(path.join("index")).unwrap();
        let letter = path.to_str().unwrap().chars().next().unwrap().to_ascii_uppercase();
        Self(path, letter)
    }

    fn index(&self) -> PathBuf {
        worker::index_path(&self.0.join("index"), self.1)
    }

    fn unfinished(&self) -> bool {
        let files = std::fs::read_dir(self.0.join("index")).unwrap();
        files.flatten().any(|file| file.path().extension().is_some_and(|extension| extension == "tmp"))
    }

    fn finds(&self, name: &str) -> bool {
        let priorities = Priorities::new(&FileSearch::default());
        let rows = search::search(&[self.index()], name, 20, None, &priorities, &AtomicBool::new(false));
        rows.is_ok_and(|rows| rows.iter().any(|row| row.path.ends_with(&format!(r"\{name}"))))
    }

    /// Runs the service on this volume while `check` does.
    fn serve(&self, check: impl FnOnce(&Stop)) {
        struct StopAtEnd<'a>(&'a Stop);

        impl Drop for StopAtEnd<'_> {
            fn drop(&mut self) {
                self.0.request();
            }
        }

        volume::enable_backup_privilege();
        volume::Volume::open(self.1).expect("run this from an elevated prompt");
        let stop = Stop::new();
        let folder = self.0.join("index");

        std::thread::scope(|scope| {
            scope.spawn(|| worker::run(&[self.1], &folder, &Log::new(&folder), &stop).unwrap());
            let _stop = StopAtEnd(&stop);
            check(&stop);
        });
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.0.join("index").join("service.log")).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn wait_for(what: &str, limit: Duration, mut is_true: impl FnMut() -> bool) {
    let started = Instant::now();

    while !is_true() {
        assert!(started.elapsed() < limit, "waited {limit:?} for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }

    println!("{what}: {:?}", started.elapsed());
}

const SOON: Duration = Duration::from_secs(10);

#[test]
#[ignore = "reads a whole volume, which needs an elevated prompt"]
fn changes_on_a_volume_are_found_within_seconds() {
    let folder = Folder::new("live");
    let docs = folder.0.join("docs");
    std::fs::create_dir_all(docs.join("inner")).unwrap();
    std::fs::write(docs.join("inner").join("zq-before.txt"), "").unwrap();

    folder.serve(|_| {
        wait_for("the first index", Duration::from_secs(120), || folder.index().exists());
        assert!(folder.finds("zq-before.txt"));

        std::fs::write(docs.join("zq-created.txt"), "").unwrap();
        wait_for("a new file", SOON, || folder.finds("zq-created.txt"));

        std::fs::rename(docs.join("zq-created.txt"), docs.join("zq-rénamed.txt")).unwrap();
        wait_for("a renamed file", SOON, || folder.finds("zq-rénamed.txt"));
        assert!(!folder.finds("zq-created.txt"));

        std::fs::create_dir(docs.join("zq-folder")).unwrap();
        std::fs::write(docs.join("zq-folder").join("zq-below.txt"), "").unwrap();
        wait_for("a file in a new folder", SOON, || folder.finds("zq-below.txt"));

        std::fs::remove_dir_all(&docs).unwrap();
        wait_for("a deleted tree", SOON, || !folder.finds("zq-before.txt"));
        assert!(!folder.finds("zq-rénamed.txt") && !folder.finds("zq-below.txt"));
    });

    let log = folder.log();
    println!("{log}");
    assert!(log.trim_end().ends_with(" stopped"));
    assert!(log.contains(" journal records, ") && !log.contains("failed"));
    assert!(!folder.unfinished());
}

#[test]
#[ignore = "reads a whole volume, which needs an elevated prompt"]
fn a_stop_during_a_rebuild_is_quick_and_leaves_nothing_half_done() {
    // The system volume: a small one is indexed before anybody can stop it.
    let system = std::env::var("SystemDrive").unwrap().chars().next().unwrap();
    let mut folder = Folder::new("stop");
    folder.1 = system;
    std::fs::write(folder.index(), "the old index").unwrap();
    let mut asked = None;

    folder.serve(|stop| {
        wait_for("the rebuild to write", Duration::from_secs(120), || folder.unfinished());
        stop.request();
        asked = Some(Instant::now());
    });

    let took = asked.unwrap().elapsed();
    assert!(took < Duration::from_secs(5), "{took:?}");
    assert_eq!(std::fs::read(folder.index()).unwrap(), b"the old index");
    assert!(!folder.unfinished());
    assert!(folder.log().trim_end().ends_with(" stopped"));
}
