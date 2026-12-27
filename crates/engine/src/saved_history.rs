//! The history of a data directory over a restart (SPEC-0166): the file is read and written on a
//! thread of its own so that no input waits for it, and times pass between the monotonic clock and
//! UTC only while the date is checked against satellite time.

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use database::history::{History as Stored, Record};
use engine_api::{DateSource, EngineDate, Monotonic};
use navcore::history::{History, Kept, Point};

/// The time from one save to the next.
const EVERY: Duration = Duration::from_secs(60);

/// What the thread is told to save, and the time before which all goes.
type Batch = (Vec<Record>, i64);

/// Restores the saved history once and saves what is new, until it is dropped.
#[derive(Debug)]
pub struct Saver {
    to: Option<Sender<Batch>>,
    loaded: Receiver<Vec<Record>>,
    /// Read and not yet put back.
    waiting: Option<Vec<Record>>,
    restored: bool,
    saved: Instant,
    every: Duration,
    older: Duration,
    thread: Option<JoinHandle<()>>,
}

/// The date in milliseconds if it has been checked against satellite time.
fn checked(date: &EngineDate) -> Option<i64> {
    matches!(
        date.source,
        DateSource::ComputerChecked | DateSource::Satellites
    )
    .then_some(date.millis)
    .flatten()
}

impl Saver {
    /// Starts on the history of `data`, of which the last `older` is kept; `say` is given each
    /// problem.
    ///
    /// # Errors
    ///
    /// When the thread cannot be started.
    pub fn start(
        data: PathBuf,
        older: Duration,
        mut say: impl FnMut(String) + Send + 'static,
    ) -> io::Result<Self> {
        let (to, batches) = mpsc::channel::<Batch>();
        let (loads, loaded) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("history".to_owned())
            .spawn(move || {
                let mut stored = match Stored::open(&data) {
                    Ok(stored) => stored,
                    Err(problem) => return say(problem),
                };
                match stored.load() {
                    Ok(records) => {
                        // An engine that stopped wants nothing back.
                        let _ = loads.send(records);
                    }
                    Err(problem) => say(problem),
                }
                let mut said = None;
                for (records, from) in batches {
                    let problem = stored.save(&records, from).err();
                    if let Some(problem) = problem.clone().filter(|_| problem != said) {
                        say(problem);
                    }
                    said = problem;
                }
            })?;
        Ok(Self {
            to: Some(to),
            loaded,
            waiting: None,
            restored: false,
            saved: Instant::now(),
            every: EVERY,
            older,
            thread: Some(thread),
        })
    }

    /// Puts back what was saved once the date is checked, and saves what is new when it is time.
    pub fn look(&mut self, history: &mut History, now: Monotonic, date: &EngineDate) {
        if self.waiting.is_none() && !self.restored {
            self.waiting = self.loaded.try_recv().ok();
        }
        let Some(utc) = checked(date) else {
            return;
        };
        if let Some(records) = self.waiting.take() {
            self.restored = true;
            history.restore(kept(records, now, utc, self.older));
        }
        if self.saved.elapsed() >= self.every {
            self.saved = Instant::now();
            self.save(history.take_unsaved(false), now, utc);
        }
    }

    /// Saves all that is left, also what is still being gathered: for when the engine stops. With no
    /// checked date nothing is saved.
    pub fn finish(&mut self, history: &mut History, now: Monotonic, date: &EngineDate) {
        if let Some(utc) = checked(date) {
            self.save(history.take_unsaved(true), now, utc);
        }
    }

    fn save(&mut self, kept: Vec<Kept>, now: Monotonic, utc: i64) {
        if kept.is_empty() {
            return;
        }
        let records = kept
            .into_iter()
            .map(|kept| record(kept, now, utc))
            .collect();
        let older = i64::try_from(self.older.as_millis()).unwrap_or(i64::MAX);
        if let Some(to) = &self.to {
            // A thread that ended has said why.
            let _ = to.send((records, utc.saturating_sub(older)));
        }
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.to.take();
        if let Some(thread) = self.thread.take() {
            // What was sent is written before the thread ends.
            let _ = thread.join();
        }
    }
}

/// The UTC time of a monotonic one, when `now` is `utc`.
fn utc_of(at: Monotonic, now: Monotonic, utc: i64) -> i64 {
    let millis = |duration: Duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX);
    utc.saturating_sub(millis(now.since(at)))
        .saturating_add(millis(at.since(now)))
}

fn record(kept: Kept, now: Monotonic, utc: i64) -> Record {
    match kept {
        Kept::Point { of, point } => Record::Point {
            of,
            at: utc_of(point.point.at, now, utc),
            until: utc_of(point.until, now, utc),
            point: point.point,
        },
        Kept::Sample { path, sample } => Record::Sample {
            path,
            at: utc_of(sample.at, now, utc),
            sample,
        },
    }
}

/// The records of the last `older` before `utc`, placed on the monotonic clock. What is older, or
/// later than now, is dropped.
fn kept(records: Vec<Record>, now: Monotonic, utc: i64, older: Duration) -> Vec<Kept> {
    // How long ago a time was, if it is one that is taken back.
    let ago = |at: i64| {
        let ago = Duration::from_millis(u64::try_from(utc.checked_sub(at)?).ok()?);
        (ago <= older).then_some(ago)
    };
    records
        .into_iter()
        .filter_map(|record| {
            Some(match record {
                Record::Point {
                    of,
                    at,
                    until,
                    mut point,
                } => {
                    point.at = now.minus(ago(at)?);
                    let held = Duration::from_millis(u64::try_from(until.saturating_sub(at)).ok()?);
                    let until = point.at.plus(held.min(older));
                    Kept::Point {
                        of,
                        point: Point { point, until },
                    }
                }
                Record::Sample {
                    path,
                    at,
                    mut sample,
                } => {
                    sample.at = now.minus(ago(at)?);
                    Kept::Sample { path, sample }
                }
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
