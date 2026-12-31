//! The crew's watches (SPEC-0232): what they write over Bluetooth is added to a file of the session,
//! and confirmed. A record changes nothing else (ADR-0003): this has no way to the boat's data.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use config::reference::Doc;
use config::{Applies, Definition, Kind, Literal, Settings, Value};
use engine_api::Event;
use ingest::watch::{self, Received, Record};
use transport::bluetooth::{self, Heard, Offer};

/// The setting that asks for the watches.
const RECEIVE: &str = "watch.receive";

/// The definitions.
pub const DEFINITIONS: &[Definition] = &[Definition {
    key: RECEIVE,
    kind: Kind::Bool,
    default: Some(Literal::Bool(false)),
    applies: Applies::AfterRestart,
    description: "Whether the crew's watches may report to this computer over Bluetooth.",
    doc: Doc::new(
        "watches",
        "On, the computer offers a Bluetooth service that watches write their records to; they are \
         kept in watch-sessions/ of the data directory and change nothing else.",
    ),
}];

/// Whether the settings ask for the watches.
pub fn asked(settings: &Settings) -> bool {
    matches!(settings.get(RECEIVE), Some((Value::Bool(true), _)))
}

/// The directory of the sessions' files within the data directory.
const DIRECTORY: &str = "watch-sessions";

/// How often what was received is confirmed.
const CONFIRM_EVERY: Duration = Duration::from_millis(500);
/// How long one wait for something heard lasts.
const LOOK: Duration = Duration::from_millis(100);

/// The UTC second that names a session, from the computer's clock in milliseconds.
fn second(milliseconds: i64) -> u64 {
    u64::try_from(milliseconds / 1000).unwrap_or(0)
}

/// The records of one run of the engine.
#[derive(Debug)]
struct Session {
    path: PathBuf,
    file: Option<File>,
    received: Received,
    /// The watches heard since the last confirmations.
    heard: BTreeSet<u8>,
    /// The watches that have reported at all.
    reporting: BTreeSet<u8>,
}

impl Session {
    /// A session that started at this UTC second. Its file is made with the first record.
    fn new(data: &Path, started: u64) -> Self {
        Self {
            path: data.join(DIRECTORY).join(format!("{started}.wrist")),
            file: None,
            received: Received::default(),
            heard: BTreeSet::new(),
            reporting: BTreeSet::new(),
        }
    }

    /// Adds what a watch wrote to the file, when it is a record not yet received. Gives the watch's
    /// number with its first record.
    fn take(&mut self, bytes: &[u8]) -> io::Result<Option<u8>> {
        let Ok(record) = Record::parse(bytes) else {
            return Ok(None);
        };
        if self.received.take(&record) {
            let file = match &mut self.file {
                Some(file) => file,
                none => {
                    if let Some(directory) = self.path.parent() {
                        std::fs::create_dir_all(directory)?;
                    }
                    let file = File::options().create(true).append(true).open(&self.path)?;
                    none.insert(file)
                }
            };
            file.write_all(bytes)?;
        }
        self.heard.insert(record.watch);
        Ok(self.reporting.insert(record.watch).then_some(record.watch))
    }

    /// The confirmations for the watches heard since the last call, once the file is on the disk.
    fn confirmations(&mut self) -> io::Result<Vec<[u8; 3]>> {
        if self.heard.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(file) = &self.file {
            file.sync_data()?;
        }
        Ok(std::mem::take(&mut self.heard)
            .into_iter()
            .filter_map(|watch| self.received.confirmation(watch))
            .collect())
    }
}

/// Takes what is heard until `stop`. After a record could not be written nothing more is confirmed,
/// so that the watches keep what they have.
fn serve(
    mut session: Session,
    heard: &Receiver<Heard>,
    mut notify: impl FnMut(Vec<u8>),
    mut say: impl FnMut(Event),
    stop: &AtomicBool,
) {
    let mut confirmed = Instant::now();
    let mut failed = false;
    let fail = |error: io::Error, say: &mut dyn FnMut(Event)| {
        say(Event::Problem(format!(
            "watch records cannot be written, so the watches keep them: {error}"
        )));
        true
    };
    while !stop.load(Ordering::Acquire) {
        match heard.recv_timeout(LOOK) {
            Ok(Heard::Written(bytes)) if !failed => match session.take(&bytes) {
                Ok(Some(watch)) => say(Event::WatchReporting { watch }),
                Ok(None) => {}
                Err(error) => failed = fail(error, &mut say),
            },
            Ok(Heard::Written(_)) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Heard::Problem(why)) => say(Event::Problem(format!("watch reports: {why}"))),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if !failed && confirmed.elapsed() >= CONFIRM_EVERY {
            confirmed = Instant::now();
            match session.confirmations() {
                Ok(confirmations) => {
                    for confirmation in confirmations {
                        notify(confirmation.to_vec());
                    }
                }
                Err(error) => failed = fail(error, &mut say),
            }
        }
    }
}

/// Listening for the watches, until it is dropped.
#[derive(Debug)]
pub struct Watches {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watches {
    /// Offers the service of SPEC-0232 and keeps what is written to it in the data directory.
    ///
    /// # Errors
    ///
    /// When this system cannot, or the thread cannot be started.
    pub fn start(data: &Path, say: impl FnMut(Event) + Send + 'static) -> Result<Self, String> {
        let peripheral = bluetooth::offer(Offer {
            name: "boat",
            service: watch::SERVICE,
            written: watch::RECORD,
            notified: watch::CONFIRMATION,
        })?;
        let session = Session::new(data, second(crate::inputs::computer_clock()));
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("watches".to_owned())
            .spawn(move || {
                serve(
                    session,
                    peripheral.heard(),
                    |value| peripheral.notify(value),
                    say,
                    &stopped,
                );
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Watches {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // A panic has been printed where it happened.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests;
