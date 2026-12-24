//! The voyage data recorder (SPEC-0095). The engine's loop hands it lines and samples the store; its
//! own thread formats and writes, so that a slow disk never delays the input path.

pub mod documents;
pub mod summary;
pub mod writer;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ingest::n2k::candump::MAX_INTERFACE_LEN;
use ingest::n2k::stream::GatewayFormat;
use ingest::record::{Candump, tagged};
use navcore::store::{Monotonic, Snapshot};

use documents::{Detail, Recording};
use writer::Writer;

/// Lines that may wait for the disk; more are dropped and counted.
const QUEUE: usize = 4096;

/// How often what is written is handed to the operating system.
const FLUSH_EVERY: Duration = Duration::from_secs(1);

/// How long an end waits for the disk.
const END_WITHIN: Duration = Duration::from_secs(2);

/// One received line, as the recorder takes it.
#[derive(Debug)]
pub struct Line<'a> {
    /// The id of its connection.
    pub connection: &'a str,
    /// The name its sources are called by; differs from the id for a place of a server.
    pub name: &'a str,
    /// The gateway whose lines it carries; `None` for NMEA 0183.
    pub format: Option<GatewayFormat>,
    /// The one interface of a `candump` input that the connection reads.
    pub interface: Option<&'a str>,
    /// Its bytes.
    pub bytes: &'a [u8],
}

enum Message {
    Configure(Vec<Recording>),
    Line {
        connection: String,
        name: String,
        format: Option<GatewayFormat>,
        interface: Option<String>,
        wall: Duration,
        at: Duration,
        bytes: Vec<u8>,
    },
    Row {
        id: String,
        wall: Duration,
        at: Duration,
        header: String,
        row: String,
    },
    End,
}

/// What the thread has to tell.
#[derive(Debug, Default)]
struct Told {
    lost: AtomicU64,
    problems: Mutex<Vec<String>>,
}

/// The engine's side of the recorder.
#[derive(Debug)]
pub struct Recorder {
    sender: SyncSender<Message>,
    thread: Option<JoinHandle<()>>,
    told: Arc<Told>,
    /// The recordings in force.
    recordings: Vec<Recording>,
    /// When the next row of each summary is due.
    due: BTreeMap<String, Monotonic>,
    /// The snapshot in which a due summary found nothing live: it is not looked at again.
    empty: BTreeMap<String, u64>,
    dropped: u64,
    said_lost: bool,
    origin: Instant,
}

impl Recorder {
    /// A recorder that writes into the data directory.
    ///
    /// # Errors
    ///
    /// When the thread cannot be started.
    pub fn start(data: &Path) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel(QUEUE);
        let told = Arc::new(Told::default());
        let writer = Writer::new(data);
        let shared = Arc::clone(&told);
        let thread = std::thread::Builder::new()
            .name("recorder".to_owned())
            .spawn(move || run(writer, &receiver, &shared))?;
        Ok(Self {
            sender,
            thread: Some(thread),
            told,
            recordings: Vec::new(),
            due: BTreeMap::new(),
            empty: BTreeMap::new(),
            dropped: 0,
            said_lost: false,
            origin: Instant::now(),
        })
    }

    /// Makes these the recordings. While the disk holds the thread up this is left for the next call.
    pub fn configure(&mut self, recordings: &[Recording]) {
        if self.recordings == recordings
            || self
                .sender
                .try_send(Message::Configure(recordings.to_vec()))
                .is_err()
        {
            return;
        }
        self.recordings = recordings.to_vec();
        self.due
            .retain(|id, _| recordings.iter().any(|r| &r.id == id && r.enabled));
        self.empty.clear();
    }

    /// Whether any recordings are in force.
    pub fn is_configured(&self) -> bool {
        !self.recordings.is_empty()
    }

    /// Takes one received line, read at `wall` since 1970. Never waits.
    pub fn line(&mut self, line: &Line<'_>, wall: Duration) {
        let wanted = self.recordings.iter().any(|r| {
            takes(r, line.connection)
                && matches!(
                    (&r.detail, line.format),
                    (Detail::Candump, Some(_)) | (Detail::Nmea0183, None)
                )
        });
        if wanted {
            self.send(Message::Line {
                connection: line.connection.to_owned(),
                name: line.name.to_owned(),
                format: line.format,
                interface: line.interface.map(str::to_owned),
                wall,
                at: self.origin.elapsed(),
                bytes: line.bytes.to_vec(),
            });
        }
    }

    /// Writes the row of each summary that is due. An interval with nothing live stays due, so that
    /// the first value is written when it comes. `names` are what the sources of a connection are
    /// called by.
    pub fn sample(
        &mut self,
        snapshot: &Snapshot,
        now: Monotonic,
        wall: Duration,
        names: &dyn Fn(&str) -> Vec<String>,
    ) {
        let mut rows = Vec::new();
        for recording in self.recordings.iter().filter(|r| r.enabled) {
            let Detail::Summary { interval, paths } = &recording.detail else {
                continue;
            };
            if self.due.get(&recording.id).is_some_and(|&due| now < due)
                || self.empty.get(&recording.id) == Some(&snapshot.sequence())
            {
                continue;
            }
            let from: Option<Vec<String>> = recording
                .connections
                .as_ref()
                .map(|ids| ids.iter().flat_map(|id| names(id)).collect());
            let Some(row) = summary::row(snapshot, now, wall, paths, from.as_deref()) else {
                self.empty.insert(recording.id.clone(), snapshot.sequence());
                continue;
            };
            self.due.insert(recording.id.clone(), now.plus(*interval));
            rows.push(Message::Row {
                id: recording.id.clone(),
                wall,
                at: self.origin.elapsed(),
                header: summary::header(paths),
                row,
            });
        }
        for row in rows {
            self.send(row);
        }
    }

    fn send(&mut self, message: Message) {
        if let Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) =
            self.sender.try_send(message)
        {
            self.dropped += 1;
        }
    }

    /// Lines and rows that were not recorded.
    pub fn lost(&self) -> u64 {
        self.dropped + self.told.lost.load(Ordering::Relaxed)
    }

    /// What the crew is to be told since the last call: each failure once.
    pub fn take_problems(&mut self) -> Vec<String> {
        let mut problems = self
            .told
            .problems
            .lock()
            .map(|mut p| std::mem::take(&mut *p))
            .unwrap_or_default();
        if self.lost() > 0 && !self.said_lost {
            problems.push("recording: not everything received is recorded".to_owned());
            self.said_lost = true;
        }
        problems
    }
}

impl Drop for Recorder {
    /// Writes what waits, unless the disk does not let it within [`END_WITHIN`].
    fn drop(&mut self) {
        let deadline = Instant::now() + END_WITHIN;
        let mut end = Message::End;
        while let Err(TrySendError::Full(back)) = self.sender.try_send(end) {
            if Instant::now() >= deadline {
                return;
            }
            end = back;
            std::thread::sleep(Duration::from_millis(10));
        }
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

/// Whether a recording takes what this connection gives.
fn takes(recording: &Recording, connection: &str) -> bool {
    recording.enabled
        && recording
            .connections
            .as_ref()
            .is_none_or(|ids| ids.iter().any(|id| id == connection))
}

/// The name of a connection as an interface of a log, which holds 15 bytes: a longer one keeps its
/// start and its end.
fn interface_name(name: &str) -> String {
    const TAIL: usize = 6;
    let (head, tail) = (
        name.get(..MAX_INTERFACE_LEN - TAIL - 1),
        name.get(name.len().saturating_sub(TAIL)..),
    );
    match (name.len() > MAX_INTERFACE_LEN, head, tail) {
        (true, Some(head), Some(tail)) => format!("{head}~{tail}"),
        _ => name.to_owned(),
    }
}

fn run(mut writer: Writer, receiver: &Receiver<Message>, told: &Told) {
    let mut recordings: Vec<Recording> = Vec::new();
    // One for each connection, for its fast-packet sequences.
    let mut converters: BTreeMap<String, (GatewayFormat, Option<String>, Candump)> =
        BTreeMap::new();
    let mut unrecorded = 0u64;
    let mut flushed = Instant::now();
    loop {
        match receiver.recv_timeout(FLUSH_EVERY) {
            Ok(Message::Configure(new)) => {
                writer.configure(&new);
                recordings = new;
            }
            Ok(Message::Line {
                connection,
                name,
                format,
                interface,
                wall,
                at,
                bytes,
            }) => {
                let takers = recordings.iter().filter(|r| takes(r, &connection));
                match format {
                    None => {
                        let line = tagged(wall, &name, &bytes);
                        for r in takers.filter(|r| r.detail == Detail::Nmea0183) {
                            writer.write(&r.id, wall, at, &line, None);
                        }
                    }
                    Some(format) => {
                        let entry = converters.entry(name.clone()).or_insert_with(|| {
                            (
                                format,
                                interface.clone(),
                                Candump::new(format, interface.clone()),
                            )
                        });
                        if (entry.0, &entry.1) != (format, &interface) {
                            *entry = (format, interface.clone(), Candump::new(format, interface));
                        }
                        match entry.2.lines(wall, &interface_name(&name), &bytes) {
                            Ok(lines) => {
                                for r in takers.filter(|r| r.detail == Detail::Candump) {
                                    for line in &lines {
                                        writer.write(&r.id, wall, at, line.as_bytes(), None);
                                    }
                                }
                            }
                            Err(_) => unrecorded += 1,
                        }
                    }
                }
            }
            Ok(Message::Row {
                id,
                wall,
                at,
                header,
                row,
            }) => writer.write(&id, wall, at, row.as_bytes(), Some(&header)),
            Ok(Message::End) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if flushed.elapsed() >= FLUSH_EVERY {
            writer.flush();
            flushed = Instant::now();
        }
        told.lost
            .store(writer.lost() + unrecorded, Ordering::Relaxed);
        let problems = writer.take_problems();
        if !problems.is_empty()
            && let Ok(mut held) = told.problems.lock()
        {
            held.extend(problems);
        }
    }
    writer.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recorder whose thread is not reading: the disk hangs.
    fn hung() -> (Recorder, Receiver<Message>) {
        let (sender, receiver) = mpsc::sync_channel(1);
        let recorder = Recorder {
            sender,
            thread: None,
            told: Arc::default(),
            recordings: Vec::new(),
            due: BTreeMap::new(),
            empty: BTreeMap::new(),
            dropped: 0,
            said_lost: false,
            origin: Instant::now(),
        };
        (recorder, receiver)
    }

    #[test]
    fn a_hung_disk_never_holds_up_a_line_and_the_loss_is_said_once() {
        let (mut recorder, _receiver) = hung();
        recorder.recordings = vec![Recording {
            detail: Detail::Nmea0183,
            ..documents::default_recording()
        }];
        let line = Line {
            connection: "gps",
            name: "gps",
            format: None,
            interface: None,
            bytes: b"$GPGLL",
        };
        // The first fills the queue; the others cannot wait.
        for _ in 0..3 {
            recorder.line(&line, Duration::ZERO);
        }
        assert_eq!(recorder.lost(), 2);
        assert_eq!(recorder.take_problems().len(), 1);
        recorder.line(&line, Duration::ZERO);
        assert!(recorder.take_problems().is_empty());
    }

    #[test]
    fn a_long_name_keeps_its_end_so_that_places_of_a_server_stay_apart() {
        assert_eq!(interface_name("gps"), "gps");
        assert_eq!(interface_name("fifteen-letters"), "fifteen-letters");
        assert_eq!(interface_name("masthead-instruments-1"), "masthead~ents-1");
        assert_eq!(interface_name("masthead-instruments-2"), "masthead~ents-2");
    }
}
