//! The alerts on disk (SPEC-0214): what was saved is read at the start, and every change is written
//! on a thread of its own, so that no disk delays an alert.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use database::alerts::{AlertStore, Entry, FILE, Saved};
use engine_api::{
    AlertHistory, AlertHistoryError, AlertHistoryPage, AlertHistoryRequest, AlertId, Call, Change,
    Condition, Priority, Values, When,
};

/// How long the writer waits before it tries again.
const RETRY: Duration = Duration::from_secs(1);

/// How many transitions wait for a disk that does not take them; the oldest goes first.
const WAITING: usize = 10_000;

/// How long a stopping engine waits for the last write.
const LAST_WRITE: Duration = Duration::from_secs(5);

/// Whether what changes is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// It is, as far as is known.
    Saving,
    /// It is not, and why.
    NotSaving(String),
}

/// What the history last took of each alert that is listed.
#[derive(Debug, Default)]
struct Kept(BTreeMap<AlertId, Held>);

/// What of an alert, when it changes, is history.
#[derive(Debug, PartialEq)]
struct Held {
    priority: Priority,
    condition: Condition,
    acknowledged: bool,
    keys: Values,
    text: Option<String>,
    call: Option<Box<Call>>,
}

impl Kept {
    /// Whether this is history: anything but an update that changes only values (SPEC-0214).
    fn takes(&mut self, entry: &Entry) -> bool {
        let alert = &entry.alert;
        if entry.change == Change::Removed {
            self.0.remove(&alert.id);
            return true;
        }
        let held = Held {
            priority: alert.priority,
            condition: alert.condition,
            acknowledged: alert.acknowledged.is_some(),
            keys: alert.details.keys.clone(),
            text: alert.details.text.clone(),
            call: alert.details.call.clone(),
        };
        let before = self.0.insert(alert.id, held);
        entry.change != Change::Updated || before.as_ref() != self.0.get(&alert.id)
    }
}

#[derive(Debug)]
struct Pending {
    kept: Kept,
    saved: Option<Saved>,
    history: VecDeque<Entry>,
    stop: bool,
    status: Status,
}

#[derive(Debug)]
struct Shared {
    pending: Mutex<Pending>,
    news: Condvar,
}

fn lock(shared: &Shared) -> MutexGuard<'_, Pending> {
    shared
        .pending
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Writes the alerts of one data directory.
#[derive(Debug)]
pub struct AlertLog {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

/// Reads what was saved, and says why it cannot be.
fn load(data: &Path) -> (Option<AlertStore>, Option<Saved>, Option<String>) {
    // A directory with no file has nothing saved; the writer makes one as it starts.
    if std::fs::symlink_metadata(data.join(FILE)).is_err() {
        return (None, None, None);
    }
    let read = AlertStore::open(data).and_then(|store| Ok((store.load()?, store)));
    match read {
        Ok((saved, store)) => (Some(store), saved, None),
        Err(why) => (None, None, Some(why.to_string())),
    }
}

impl AlertLog {
    /// Starts the writer, and gives what was saved. A file that cannot be read is left as it is
    /// until it is moved away.
    ///
    /// # Errors
    ///
    /// When the thread cannot be started.
    pub fn start(data: &Path) -> std::io::Result<(Self, Option<Saved>)> {
        let (store, saved, refused) = load(data);
        let blocked = refused.is_some();
        let shared = Arc::new(Shared {
            pending: Mutex::new(Pending {
                kept: Kept::default(),
                saved: None,
                history: VecDeque::new(),
                stop: false,
                status: refused.map_or(Status::Saving, Status::NotSaving),
            }),
            news: Condvar::new(),
        });
        let writer = Writer {
            data: data.to_owned(),
            store,
            blocked,
            shared: Arc::clone(&shared),
        };
        let thread = std::thread::Builder::new()
            .name("alerts".to_owned())
            .spawn(move || writer.run())?;
        Ok((
            Self {
                shared,
                thread: Some(thread),
            },
            saved,
        ))
    }

    /// Takes the alerts as they are now and what happened to them. It does not wait for the disk.
    pub fn keep(&self, saved: Saved, history: impl IntoIterator<Item = Entry>) {
        let mut pending = lock(&self.shared);
        pending.saved = Some(saved);
        for entry in history {
            if pending.kept.takes(&entry) {
                pending.history.push_back(entry);
            }
        }
        let over = pending.history.len().saturating_sub(WAITING);
        pending.history.drain(..over);
        drop(pending);
        self.shared.news.notify_one();
    }

    /// Whether what changes is saved.
    pub fn status(&self) -> Status {
        lock(&self.shared).status.clone()
    }
}

impl Drop for AlertLog {
    fn drop(&mut self) {
        lock(&self.shared).stop = true;
        self.shared.news.notify_one();
        let deadline = Instant::now() + LAST_WRITE;
        if let Some(thread) = self.thread.take() {
            while !thread.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}

struct Writer {
    data: PathBuf,
    store: Option<AlertStore>,
    /// The file that was there at the start cannot be read, so nothing is written while it is there.
    blocked: bool,
    shared: Arc<Shared>,
}

impl Writer {
    fn run(mut self) {
        // The file is made now, on this thread, so that the first change takes one write and is on
        // disk in time on a slow one (#1119). A disk that refuses is reported by the first write.
        if self.store.is_none() && !self.blocked {
            self.store = AlertStore::open(&self.data).ok();
        }
        let mut failed = false;
        loop {
            let mut pending = lock(&self.shared);
            if failed && !pending.stop {
                pending = self
                    .shared
                    .news
                    .wait_timeout_while(pending, RETRY, |pending| !pending.stop)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
            while pending.saved.is_none() && !pending.stop {
                pending = self
                    .shared
                    .news
                    .wait(pending)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            let stop = pending.stop;
            let Some(saved) = pending.saved.take() else {
                return;
            };
            let history: Vec<Entry> = std::mem::take(&mut pending.history).into();
            drop(pending);
            let done = self.write(&saved, &history);
            failed = done.is_err();
            let mut pending = lock(&self.shared);
            match done {
                Ok(()) => pending.status = Status::Saving,
                Err(why) => {
                    pending.status = Status::NotSaving(why);
                    // Tried again, with what has come since.
                    pending.saved.get_or_insert(saved);
                    for entry in history.into_iter().rev() {
                        pending.history.push_front(entry);
                    }
                    let over = pending.history.len().saturating_sub(WAITING);
                    pending.history.drain(..over);
                }
            }
            if stop {
                return;
            }
        }
    }

    fn write(&mut self, saved: &Saved, history: &[Entry]) -> Result<(), String> {
        if self.blocked {
            if std::fs::symlink_metadata(self.data.join(FILE)).is_ok() {
                let pending = lock(&self.shared);
                return Err(match &pending.status {
                    Status::NotSaving(why) => why.clone(),
                    Status::Saving => "the saved alerts cannot be read".to_owned(),
                });
            }
            self.blocked = false;
        }
        let mut store = match self.store.take() {
            Some(store) => store,
            None => AlertStore::open(&self.data).map_err(|error| error.to_string())?,
        };
        store
            .save(saved, history)
            .map_err(|error| error.to_string())?;
        self.store = Some(store);
        Ok(())
    }
}

/// The history of one data directory, read beside an engine that writes it or with none.
#[derive(Debug)]
pub struct History {
    data: PathBuf,
}

impl History {
    pub fn new(data: &Path) -> Self {
        Self {
            data: data.to_owned(),
        }
    }
}

impl AlertHistory for History {
    fn alert_history(
        &self,
        request: &AlertHistoryRequest<When>,
    ) -> Result<AlertHistoryPage, AlertHistoryError> {
        let resolve = crate::local_time::resolver(&self.data);
        let time = |what, when: &Option<When>| {
            when.clone()
                .map(|when| resolve(what, when))
                .transpose()
                .map_err(AlertHistoryError::Time)
        };
        let request = AlertHistoryRequest {
            from: time("from", &request.from)?,
            to: time("to", &request.to)?,
            kind: request.kind.clone(),
            id: request.id,
            before: request.before,
            limit: request.limit,
        };
        if !self.data.join(FILE).exists() {
            return Ok(AlertHistoryPage::default());
        }
        AlertStore::open(&self.data)?.history(&request)
    }
}

#[cfg(test)]
mod tests;
