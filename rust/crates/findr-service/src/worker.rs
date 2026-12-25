//! Keeps one index per volume current.
//!
//! The journal is read every second. A file or folder that appears, goes or is
//! renamed is written to the volume's delta at once, which searches lay over
//! the index. The index itself is rebuilt only when the delta cannot tell what
//! changed, or has grown large.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use glide_core::index::builder::{self, Built};
use glide_core::index::changes::Recorder;
use glide_core::index::quiet::ChangeFilter;
use glide_core::index::usn;
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};

use crate::log::Log;
use crate::schedule::Schedule;
use crate::stop::Stop;
use crate::volume::{Position, Volume};

const POLL_INTERVAL: Duration = Duration::from_secs(1);
const RETRY_DELAY: Duration = Duration::from_secs(30);
/// A busy disk must not cost a file write every second.
const SAVE_INTERVAL: Duration = Duration::from_secs(2);
const MAX_CHANGES: usize = 5000;

const JOURNAL_BUFFER: usize = 64 * 1024;
const MFT_BUFFER: usize = 1 << 20;

/// The index of a volume, in the service's folder.
pub fn index_path(folder: &Path, letter: char) -> PathBuf {
    folder.join(format!("index-{}.gidx", letter.to_ascii_lowercase()))
}

/// Makes the index of one volume, in `folder`.
pub fn build(volume: &Volume, letter: char, folder: &Path, stop: &Stop) -> io::Result<Built> {
    let mut buffer = vec![0; MFT_BUFFER];

    builder::build(&index_path(folder, letter), &volume.root(), folder.to_str(), &mut |visit| {
        volume.read_all(&mut buffer, stop, visit)
    })
}

/// Follows the volumes until a stop is requested. Returns earlier only when
/// there is nothing to follow.
pub fn run(letters: &[char], folder: &Path, log: &Log, stop: &Stop) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;

    // A clean stop always ends the log with "stopped". Anything else means the
    // last run was killed, and is said here, so that the gap in the log is not
    // taken for a quiet day.
    if let Some(last) = log.last_line().filter(|line| !line.ends_with(" stopped")) {
        log.write(format!("the previous run ended without stopping cleanly; its last line was: {last}"));
    }

    log.write(format!("starting; index directory {}", folder.display()));

    let mut followed = Vec::new();

    for &letter in letters {
        match Volume::open(letter) {
            Ok(volume) => followed.push(Followed::new(letter, volume, folder)),
            Err(error) => log.write(format!("volume {letter}: cannot read the USN journal: {error}")),
        }
    }

    if followed.is_empty() {
        log.write("no volume could be opened; the service has nothing to index");
        return Ok(());
    }

    let mut buffer = vec![0; JOURNAL_BUFFER];

    // The first round makes every index, because no journal has been read yet.
    loop {
        for volume in &mut followed {
            if !stop.is_requested() {
                volume.poll(&mut buffer, folder, log, stop);
            }
        }

        if stop.wait(POLL_INTERVAL) {
            log.write("stopped");
            return Ok(());
        }
    }
}

struct Followed {
    letter: char,
    volume: Volume,
    delta: PathBuf,
    /// How far the journal has been read; none when only a rebuild can tell
    /// what is on the volume.
    position: Option<Position>,
    filter: ChangeFilter,
    recorder: Recorder,
    schedule: Schedule,
    /// After a failure, nothing is tried before this.
    not_before: Option<Instant>,
    /// Changes were recorded that the delta file does not hold.
    is_behind: bool,
    is_save_failing: bool,
    last_save: Option<Instant>,
}

impl Followed {
    fn new(letter: char, volume: Volume, folder: &Path) -> Self {
        Self {
            letter,
            volume,
            delta: index_path(folder, letter).with_extension("delta"),
            position: None,
            filter: ChangeFilter::default(),
            recorder: Recorder::default(),
            schedule: Schedule::default(),
            not_before: None,
            is_behind: false,
            is_save_failing: false,
            last_save: None,
        }
    }

    fn poll(&mut self, buffer: &mut [u8], folder: &Path, log: &Log, stop: &Stop) {
        let now = Instant::now();

        if self.not_before.is_some_and(|time| now < time) {
            return;
        }

        let Self { volume, filter, recorder, .. } = self;

        let Some(position) = &mut self.position else {
            self.rebuild(folder, log, stop);
            return;
        };

        let needed_rebuild = recorder.needs_rebuild();
        let mut is_relevant = false;
        let mut is_changed = false;

        let read = volume.read_changes(position, buffer, |records| {
            for record in usn::records(records) {
                if filter.is_relevant(&record) {
                    is_relevant = true;
                    is_changed |= recorder.apply(&record, |id| volume.path_of(id));
                }
            }
        });

        if let Err(error) = read {
            // The journal was made anew, or has overwritten what was not read
            // yet. The same read would fail again.
            log.write(format!("{}: reading the journal failed: {error}", self.letter));
            self.position = None;
            self.not_before = Some(now + RETRY_DELAY);
            return;
        }

        recorder.end_batch();

        // Only a read that found something moves the quiet time along: waiting
        // for a rebuild must not put it off.
        let is_new = is_relevant || (recorder.needs_rebuild() && !needed_rebuild);

        if is_new && (recorder.needs_rebuild() || recorder.changes().len() > MAX_CHANGES) {
            self.schedule.changed(now);
        }

        self.is_behind |= is_changed;

        if self.is_behind && self.last_save.is_none_or(|last| now - last >= SAVE_INTERVAL) {
            self.save(log);
        }

        if self.schedule.is_due(now) {
            self.rebuild(folder, log, stop);
        }
    }

    fn rebuild(&mut self, folder: &Path, log: &Log, stop: &Stop) {
        let started = Instant::now();

        // The position is taken first: what changes during the build is read
        // again after it.
        let built = self
            .volume
            .position()
            .and_then(|position| Ok((position, build(&self.volume, self.letter, folder, stop)?)));
        let ended = Instant::now();

        match built {
            Ok((position, built)) => {
                log.write(format!(
                    "{}: indexed {} entries ({} journal records, {} directories, {} quiet) in {} ms",
                    self.letter,
                    built.entries,
                    built.records,
                    built.directories,
                    built.quiet.len(),
                    (ended - started).as_millis()
                ));

                self.position = Some(position);
                self.filter = ChangeFilter::new(built.quiet);
                self.recorder.reset();
                self.schedule.rebuilt(started, ended);
                // The index holds the changes now, so this deletes the delta.
                self.save(log);
            }
            Err(_) if stop.is_requested() => {}
            Err(error) => {
                log.write(format!("{}: rebuild failed: {error}", self.letter));
                self.not_before = Some(ended + RETRY_DELAY);
                self.schedule.rebuilt(started, ended);
                self.schedule.changed(ended);
            }
        }

        // SAFETY: the handle stands for this process, and the largest value
        // twice means: give back what is not in use.
        let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    }

    fn save(&mut self, log: &Log) {
        self.last_save = Some(Instant::now());
        let saved = self.recorder.changes().save(&self.delta);

        // A search has the file open, most likely. It is tried again, and
        // searches see the last delta until then.
        if let Err(error) = &saved
            && !self.is_save_failing
        {
            log.write(format!("{}: writing the delta failed, trying again shortly: {error}", self.letter));
        }

        self.is_behind = saved.is_err();
        self.is_save_failing = saved.is_err();
    }
}
