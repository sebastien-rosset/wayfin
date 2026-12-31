//! The crew's watches: what they write over Bluetooth is added to a file of the session and
//! confirmed (SPEC-0232), and the boat's values are notified to them (SPEC-0234). Neither changes
//! the boat's data (ADR-0003): this has no way to it.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use config::reference::Doc;
use config::{Applies, Definition, Kind, Literal, Settings, Value};
use engine_api::{Event, Freshness, Key, Quality, Reading, StatementOrigin, Value as Said, View};
use ingest::watch::{self, Received, Record, in_steps};
use transport::bluetooth::{self, Heard, Offer};

/// The setting that asks for the watches.
const RECEIVE: &str = "watch.receive";

/// The setting that asks for the boat's values to be sent to them.
const SEND: &str = "watch.send";

/// The definitions.
pub const DEFINITIONS: &[Definition] = &[
    Definition {
        key: RECEIVE,
        kind: Kind::Bool,
        default: Some(Literal::Bool(false)),
        applies: Applies::AfterRestart,
        description: "Whether the crew's watches may report to this computer over Bluetooth.",
        doc: Doc::new(
            "watches",
            "On, the computer offers a Bluetooth service that watches write their records to; they \
             are kept in watch-sessions/ of the data directory and change nothing else.",
        )
        .related(&["watch.send"]),
    },
    Definition {
        key: SEND,
        kind: Kind::Bool,
        default: Some(Literal::Bool(false)),
        applies: Applies::AfterRestart,
        description: "Whether the boat's values are sent over Bluetooth to any watch near it.",
        doc: Doc::new(
            "watches",
            "On, the wind, speed, heading, depth and active course values are sent over Bluetooth \
             about once a second. Any watch near the boat can read them.",
        )
        .related(&["watch.receive"]),
    },
];

/// What the settings ask of the watch link.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Asked {
    /// Keep what the watches report.
    pub receive: bool,
    /// Send them the boat's values.
    pub send: bool,
}

/// What the settings ask.
pub fn asked(settings: &Settings) -> Asked {
    let on = |key| matches!(settings.get(key), Some((Value::Bool(true), _)));
    Asked {
        receive: on(RECEIVE),
        send: on(SEND),
    }
}

/// The values that are sent: the number of each, its path and its step (SPEC-0234).
const PATHS: [(u8, &str, f64); 12] = [
    (1, "environment.wind.angleApparent", 0.001),
    (2, "environment.wind.speedApparent", 0.01),
    (3, "environment.wind.angleTrueWater", 0.001),
    (4, "environment.wind.speedTrue", 0.01),
    (5, "environment.wind.directionTrue", 0.001),
    (6, "navigation.speedOverGround", 0.01),
    (7, "navigation.courseOverGroundTrue", 0.001),
    (8, "navigation.headingTrue", 0.001),
    (9, "navigation.speedThroughWater", 0.01),
    (10, "environment.depth.belowTransducer", 0.01),
    (11, "environment.depth.belowKeel", 0.01),
    (12, "environment.depth.belowSurface", 0.01),
];

/// The numbers of what the course gives.
const DISTANCE: u8 = 16;
const BEARING: u8 = 17;
const CROSS_TRACK: u8 = 18;
const TIME_TO_GO: u8 = 19;
const END_DISTANCE: u8 = 20;
const END_TIME: u8 = 21;
/// Whether there is an active course: 1 or 0.
const COURSE: u8 = 22;

/// Where the messages of [`feed`] go.
pub type Feed = SyncSender<Vec<Vec<u8>>>;

/// How often the values are sent.
pub const FEED_EVERY: Duration = Duration::from_secs(1);

/// Whether a value may be told: live, good, and from the boat or the engine, as for Signal K.
fn sendable(reading: &Reading) -> bool {
    reading.freshness == Freshness::Fresh
        && reading.quality == Quality::Good
        && matches!(
            reading.origin,
            StatementOrigin::Input | StatementOrigin::Engine
        )
}

/// The messages of one second: the values that can be told now, then the next point's name.
/// `end` is the distance and time to the end of the course. While a log is `replaying`, the values
/// are sent as replayed ones: they are not the boat now, the course over it included.
pub fn feed(view: &View, end: Option<(f64, f64)>, replaying: bool) -> Vec<Vec<u8>> {
    let mut values = Vec::new();
    let mut tell = |number: u8, value: Option<f64>, step: f64| {
        if let Some(count) = value.and_then(|value| in_steps(value, step)) {
            values.push((number, count));
        }
    };
    for (number, path, step) in PATHS {
        let reading = Key::own(path).ok().and_then(|key| view.get(&key));
        let value = match reading {
            Some(reading) if sendable(&reading) => match reading.value {
                Said::Number(value) => Some(value),
                _ => None,
            },
            _ => None,
        };
        tell(number, value, step);
    }
    let course = view.course();
    tell(COURSE, Some(if course.is_some() { 1.0 } else { 0.0 }), 1.0);
    if let Some(leg) = course.and_then(|course| course.values) {
        // Positive right of the line, where the way back is to port; on the line there is no way.
        let off = leg.steer.map_or(0.0, |steer| match steer {
            engine_api::SteerTo::Port => leg.cross_track,
            engine_api::SteerTo::Starboard => -leg.cross_track,
        });
        tell(DISTANCE, Some(leg.distance), 1.0);
        tell(BEARING, Some(leg.bearing.radians()), 0.001);
        tell(CROSS_TRACK, Some(off), 1.0);
        tell(TIME_TO_GO, leg.time_to_go, 1.0);
        tell(END_DISTANCE, end.map(|(distance, _)| distance), 1.0);
        tell(END_TIME, end.map(|(_, seconds)| seconds), 1.0);
    }
    let mut messages = watch::values_messages(&values, replaying);
    messages.extend(course.and_then(|course| watch::name_message(&course.destination.name)));
    messages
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

/// Takes what is heard and passes on what is fed until `stop`. With no `session` nothing that is
/// written is kept. After a record could not be written nothing more is confirmed, so that the
/// watches keep what they have.
fn serve(
    mut session: Option<Session>,
    heard: &Receiver<Heard>,
    feed: &Receiver<Vec<Vec<u8>>>,
    mut notify: impl FnMut(u128, Vec<u8>),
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
            Ok(Heard::Written(bytes)) => {
                if let Some(session) = &mut session
                    && !failed
                {
                    match session.take(&bytes) {
                        Ok(Some(watch)) => say(Event::WatchReporting { watch }),
                        Ok(None) => {}
                        Err(error) => failed = fail(error, &mut say),
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Heard::Problem(why)) => say(Event::Problem(format!("watch link: {why}"))),
            Err(RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(messages) = feed.try_recv() {
            for message in messages {
                notify(watch::VALUES, message);
            }
        }
        if let Some(session) = &mut session
            && !failed
            && confirmed.elapsed() >= CONFIRM_EVERY
        {
            confirmed = Instant::now();
            match session.confirmations() {
                Ok(confirmations) => {
                    for confirmation in confirmations {
                        notify(watch::CONFIRMATION, confirmation.to_vec());
                    }
                }
                Err(error) => failed = fail(error, &mut say),
            }
        }
    }
}

/// The link with the watches, until it is dropped.
#[derive(Debug)]
pub struct Watches {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watches {
    /// Offers the service, keeps what is written to it in the data directory when `asked` to, and
    /// gives where the messages of [`feed`] go when the values are asked for.
    ///
    /// # Errors
    ///
    /// When this system cannot, or the thread cannot be started.
    pub fn start(
        data: &Path,
        asked: Asked,
        say: impl FnMut(Event) + Send + 'static,
    ) -> Result<(Self, Option<Feed>), String> {
        let peripheral = bluetooth::offer(Offer {
            name: "boat",
            service: watch::SERVICE,
            written: watch::RECORD,
            notified: &[watch::CONFIRMATION, watch::VALUES],
        })?;
        let started = second(crate::inputs::computer_clock());
        let session = asked.receive.then(|| Session::new(data, started));
        // One second's messages wait at most: a late value is worth nothing.
        let (give, fed) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("watches".to_owned())
            .spawn(move || {
                serve(
                    session,
                    peripheral.heard(),
                    &fed,
                    |characteristic, value| peripheral.notify(characteristic, value),
                    say,
                    &stopped,
                );
            })
            .map_err(|error| error.to_string())?;
        let watches = Self {
            stop,
            thread: Some(thread),
        };
        Ok((watches, asked.send.then_some(give)))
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
