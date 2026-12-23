//! When to rebuild an index. A rebuild reads a whole MFT twice, and searches
//! see changes through the delta meanwhile, so it can wait for a quiet moment.

use std::time::{Duration, Instant};

const QUIET: Duration = Duration::from_secs(3);
/// A disk that never rests is not waited for longer than this.
const MAX_DELAY: Duration = Duration::from_secs(15);

const MIN_INTERVAL: Duration = Duration::from_secs(60);
const MAX_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// A rebuild may take one part in this many of the time.
const COST_FACTOR: u32 = 6;

/// A rebuild that starts within this of being allowed follows the last one
/// back to back.
const SLACK: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Schedule {
    /// The first and the last change that the delta cannot express.
    changes: Option<(Instant, Instant)>,
    /// When the last rebuild ended, and how long the next must wait after it.
    last: Option<(Instant, Duration)>,
}

impl Schedule {
    pub fn changed(&mut self, now: Instant) {
        let first = self.changes.map_or(now, |(first, _)| first);
        self.changes = Some((first, now));
    }

    pub fn is_due(&self, now: Instant) -> bool {
        let may_start = self.last.is_none_or(|(ended, interval)| now - ended >= interval);
        let should_start =
            self.changes.is_some_and(|(first, last)| now - last >= QUIET || now - first >= MAX_DELAY);

        may_start && should_start
    }

    /// The wait after a rebuild doubles while a busy disk makes one follow the
    /// other as soon as it may.
    pub fn rebuilt(&mut self, started: Instant, ended: Instant) {
        let floor = MIN_INTERVAL.max((ended - started) * COST_FACTOR);
        let interval = match self.last {
            Some((last, interval)) if started - last < interval + SLACK => {
                floor.max(interval * 2).min(MAX_INTERVAL)
            }
            _ => floor,
        };

        self.last = Some((ended, interval));
        self.changes = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    /// The first whole second, up to an hour, at which a rebuild is due while
    /// `change` says whether something changes in that second.
    fn due_after(schedule: &mut Schedule, from: Instant, change: impl Fn(u64) -> bool) -> Option<u64> {
        (0..3600).find(|&second| {
            let now = from + secs(second);

            if change(second) {
                schedule.changed(now);
            }

            schedule.is_due(now)
        })
    }

    #[test]
    fn a_rebuild_waits_for_three_quiet_seconds_or_fifteen_busy_ones() {
        let start = Instant::now();
        assert_eq!(due_after(&mut Schedule::default(), start, |_| false), None);
        assert_eq!(due_after(&mut Schedule::default(), start, |second| second < 5), Some(7));
        assert_eq!(due_after(&mut Schedule::default(), start, |_| true), Some(15));
    }

    #[test]
    fn the_next_rebuild_waits_a_minute_or_six_times_the_last_one() {
        let start = Instant::now();

        for (took, wait) in [(5, 60), (10, 60), (20, 120)] {
            let mut schedule = Schedule::default();
            schedule.rebuilt(start, start + secs(took));
            assert_eq!(due_after(&mut schedule, start + secs(took), |second| second == 0), Some(wait));
        }
    }

    #[test]
    fn a_disk_that_stays_busy_is_rebuilt_less_and_less_often() {
        let mut schedule = Schedule::default();
        let mut now = Instant::now();
        let mut waits = Vec::new();

        for _ in 0..6 {
            schedule.rebuilt(now, now + secs(5));
            now += secs(5);
            let wait = due_after(&mut schedule, now, |_| true).unwrap();
            waits.push(wait);
            now += secs(wait);
        }

        assert_eq!(waits, [60, 120, 240, 480, 600, 600]);

        // After a pause the next wait is short again.
        now += secs(31);
        schedule.rebuilt(now, now + secs(5));
        assert_eq!(due_after(&mut schedule, now + secs(5), |second| second == 0), Some(60));
    }

    #[test]
    fn a_rebuild_takes_in_the_changes_before_it() {
        let mut schedule = Schedule::default();
        let start = Instant::now();
        schedule.changed(start);
        schedule.rebuilt(start + secs(3), start + secs(8));
        assert_eq!(due_after(&mut schedule, start + secs(8), |_| false), None);
    }
}
