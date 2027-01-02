//! The voyage data recorder (SPEC-0095). The engine's loop hands it lines; its own
//! thread formats and writes, so that a slow disk never delays the input path.

pub mod compress;
pub mod documents;
pub mod redate;
pub mod writer;

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use engine_api::Monotonic;
use ingest::n2k::candump::MAX_INTERFACE_LEN;
use ingest::n2k::stream::GatewayFormat;
use ingest::record::{Candump, tagged};

use documents::{Format, Recording};
use writer::Writer;

/// Lines that may wait for the disk; more are dropped and counted.
const QUEUE: usize = 4096;

/// How often what is written is handed to the operating system.
const FLUSH_EVERY: Duration = Duration::from_secs(1);

/// How often the writer is looked at while files are corrected.
const CORRECTING: Duration = Duration::from_millis(20);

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
    /// Who sent it, on a connection that can have several senders (SPEC-0115).
    pub sender: Option<IpAddr>,
    /// Its bytes.
    pub bytes: &'a [u8],
    /// When it was received.
    pub read: Monotonic,
}

enum Message {
    Configure(Vec<Recording>),
    Line {
        connection: String,
        name: String,
        format: Option<GatewayFormat>,
        interface: Option<String>,
        sender: Option<IpAddr>,
        wall: Duration,
        at: Duration,
        bytes: Vec<u8>,
    },
    /// The date is `truth` since 1970 at `at` (SPEC-0156).
    Date {
        truth: Duration,
        at: Duration,
    },
    End,
}

/// A monotonic time as the writer takes it.
fn elapsed(at: Monotonic) -> Duration {
    Duration::from_nanos(at.as_nanos())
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
    dropped: u64,
    said_lost: bool,
    /// Whether the writer was told the date.
    dated: bool,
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
            dropped: 0,
            said_lost: false,
            dated: false,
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
    }

    /// Takes one received line, read at `wall` since 1970. Never waits.
    pub fn line(&mut self, line: &Line<'_>, wall: Duration) {
        let wanted = self.recordings.iter().any(|r| {
            takes(r, line.connection)
                && matches!(
                    (r.format, line.format),
                    (Format::Candump, Some(_)) | (Format::Nmea0183, None)
                )
        });
        if wanted {
            self.send(Message::Line {
                connection: line.connection.to_owned(),
                name: line.name.to_owned(),
                format: line.format,
                interface: line.interface.map(str::to_owned),
                wall,
                at: elapsed(line.read),
                sender: line.sender,
                bytes: line.bytes.to_vec(),
            });
        }
    }

    /// Takes that satellite time was accepted: the date is `truth`, since 1970, at `now`. What was
    /// written before with another time is corrected (SPEC-0156). Told once; while the disk holds
    /// the thread up it is left for the next call.
    pub fn dated(&mut self, truth: Duration, now: Monotonic) {
        if !self.dated {
            let at = elapsed(now);
            self.dated = self.sender.try_send(Message::Date { truth, at }).is_ok();
        }
    }

    fn send(&mut self, message: Message) {
        if let Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) =
            self.sender.try_send(message)
        {
            self.dropped += 1;
        }
    }

    /// Lines that were not recorded.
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
    // The first sender of each connection: its frames are written under the connection's name.
    let mut firsts: BTreeMap<String, IpAddr> = BTreeMap::new();
    let mut unrecorded = 0u64;
    let mut flushed = Instant::now();
    loop {
        let wait = if writer.redating() {
            CORRECTING
        } else {
            FLUSH_EVERY
        };
        match receiver.recv_timeout(wait) {
            Ok(Message::Configure(new)) => {
                writer.configure(&new);
                writer.tend();
                recordings = new;
            }
            Ok(Message::Line {
                connection,
                name,
                format,
                interface,
                sender,
                wall,
                at,
                bytes,
            }) => {
                let takers = recordings.iter().filter(|r| takes(r, &connection));
                match format {
                    None => {
                        let line = tagged(wall, &name, sender, &bytes);
                        for r in takers.filter(|r| r.format == Format::Nmea0183) {
                            // It has a tag block of its own, which was kept.
                            if bytes.starts_with(b"\\") {
                                writer.write_theirs(&r.id, wall, at, &line);
                            } else {
                                writer.write(&r.id, wall, at, &line);
                            }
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
                        // A further sender's frames are written under its address, so that a
                        // replay keeps them apart. An IPv6 address does not fit.
                        let written_as = match sender.map(|from| from.to_canonical()) {
                            Some(IpAddr::V4(from))
                                if *firsts.entry(name.clone()).or_insert(IpAddr::V4(from))
                                    != from =>
                            {
                                from.to_string()
                            }
                            _ => interface_name(&name),
                        };
                        match entry.2.lines(wall, &written_as, &bytes) {
                            Ok(lines) => {
                                for r in takers.filter(|r| r.format == Format::Candump) {
                                    for line in &lines {
                                        writer.write(&r.id, wall, at, line.as_bytes());
                                    }
                                }
                            }
                            Err(_) => unrecorded += 1,
                        }
                    }
                }
            }
            Ok(Message::Date { truth, at }) => writer.redate(truth, at),
            Ok(Message::End) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if writer.redating() {
            writer.tend();
        }
        if flushed.elapsed() >= FLUSH_EVERY {
            writer.flush();
            writer.tend();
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
    // What can be corrected in the time an end has.
    let deadline = Instant::now() + END_WITHIN;
    while writer.redating() && Instant::now() < deadline {
        writer.tend();
        std::thread::sleep(Duration::from_millis(5));
    }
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
            dropped: 0,
            said_lost: false,
            dated: false,
        };
        (recorder, receiver)
    }

    #[test]
    fn a_hung_disk_never_holds_up_a_line_and_the_loss_is_said_once() {
        let (mut recorder, _receiver) = hung();
        recorder.recordings = vec![full(Format::Nmea0183)];
        let line = Line {
            connection: "gps",
            name: "gps",
            format: None,
            interface: None,
            sender: None,
            bytes: b"$GPGLL",
            read: Monotonic::from_millis(0),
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

    /// A recording with the id `default`, which nothing limits the connections of.
    fn full(format: Format) -> Recording {
        Recording {
            id: "default".to_owned(),
            label: "default".to_owned(),
            enabled: true,
            connections: None,
            segment: Duration::from_secs(3600),
            limit: 1_000_000_000,
            compress: false,
            format,
        }
    }

    fn directory(name: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("recorder-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("directory");
        path
    }

    fn recorded(data: &Path) -> String {
        std::fs::read_dir(data.join("recorded/default"))
            .map(|entries| {
                entries
                    .map(|e| std::fs::read_to_string(e.expect("entry").path()).expect("text"))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn line<'a>(format: Option<GatewayFormat>, bytes: &'a [u8]) -> Line<'a> {
        Line {
            connection: "gps",
            name: "gps",
            format,
            interface: None,
            sender: None,
            bytes,
            read: Monotonic::from_millis(0),
        }
    }

    /// Waits for the thread, which has 5 s.
    fn until(mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "not in time");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_recording_takes_its_connections_while_it_is_enabled() {
        let mut recording = full(Format::Nmea0183);
        assert!(takes(&recording, "gps"));
        recording.connections = Some(vec!["gps".to_owned()]);
        assert!(takes(&recording, "gps"));
        assert!(!takes(&recording, "ais"));
        recording.enabled = false;
        assert!(!takes(&recording, "gps"));
    }

    #[test]
    fn only_a_line_that_a_recording_keeps_is_queued() {
        let (mut recorder, receiver) = hung();
        recorder.recordings = vec![full(Format::Candump)];
        recorder.line(&line(None, b"$GPGLL"), Duration::ZERO);
        assert!(receiver.try_recv().is_err());
        recorder.line(&line(Some(GatewayFormat::Candump), b"x"), Duration::ZERO);
        assert!(receiver.try_recv().is_ok());
        assert_eq!(recorder.lost(), 0);
    }

    #[test]
    fn unchanged_recordings_are_not_sent_again_and_a_change_is() {
        let (mut recorder, receiver) = hung();
        let first = [full(Format::Nmea0183)];
        recorder.configure(&first);
        assert!(receiver.try_recv().is_ok());
        recorder.configure(&first);
        assert!(receiver.try_recv().is_err());
        recorder.configure(&[full(Format::Candump)]);
        assert!(receiver.try_recv().is_ok());
        let off = Recording {
            enabled: false,
            ..full(Format::Candump)
        };
        recorder.configure(&[off]);
        assert!(receiver.try_recv().is_ok());
    }

    #[test]
    fn what_the_queue_and_the_thread_lose_is_added_up() {
        let (mut recorder, _receiver) = hung();
        recorder.recordings = vec![full(Format::Nmea0183)];
        for _ in 0..3 {
            recorder.line(&line(None, b"$GPGLL"), Duration::ZERO);
        }
        recorder.told.lost.store(3, Ordering::Relaxed);
        assert_eq!(recorder.lost(), 5);
    }

    #[test]
    fn an_end_waits_two_seconds_for_a_hung_disk() {
        let (mut recorder, _receiver) = hung();
        recorder.recordings = vec![full(Format::Nmea0183)];
        recorder.line(&line(None, b"$GPGLL"), Duration::ZERO);
        let started = Instant::now();
        drop(recorder);
        let waited = started.elapsed();
        assert!(waited >= Duration::from_millis(1900), "{waited:?}");
        assert!(waited < Duration::from_secs(10), "{waited:?}");
    }

    #[test]
    fn what_waits_is_written_at_the_end() {
        let data = directory("end");
        let mut recorder = Recorder::start(&data).expect("a recorder");
        recorder.configure(&[full(Format::Nmea0183)]);
        for _ in 0..1000 {
            recorder.line(&line(None, b"$GPGLL"), Duration::ZERO);
        }
        drop(recorder);
        assert_eq!(recorded(&data).lines().count(), 1000);
    }

    #[test]
    fn what_is_written_reaches_the_file_while_it_runs() {
        let data = directory("flush");
        let mut recorder = Recorder::start(&data).expect("a recorder");
        recorder.configure(&[full(Format::Nmea0183)]);
        recorder.line(&line(None, b"$GPGLL"), Duration::ZERO);
        until(|| recorded(&data).contains("$GPGLL"));
    }

    // SPEC-0102, criteria 2 and 4.
    #[test]
    fn what_was_left_is_compressed_while_it_runs() {
        let data = directory("pack");
        let folder = data.join("recorded/default");
        std::fs::create_dir_all(&folder).expect("folder");
        std::fs::write(folder.join("20231114T221320Z.nmea"), "one\n").expect("left");
        let mut recorder = Recorder::start(&data).expect("a recorder");
        recorder.configure(&[Recording {
            compress: true,
            ..full(Format::Nmea0183)
        }]);
        until(|| {
            folder.join("20231114T221320Z.nmea.gz").exists()
                && !folder.join("20231114T221320Z.nmea").exists()
        });
    }

    #[test]
    fn a_connection_that_changes_its_format_is_read_anew() {
        let data = directory("format");
        let mut recorder = Recorder::start(&data).expect("a recorder");
        recorder.configure(&[full(Format::Candump)]);
        let raw = line(
            Some(GatewayFormat::YachtDevicesRaw),
            b"00:00:01.000 R 09F80102 01",
        );
        recorder.line(&raw, Duration::ZERO);
        let ascii = line(
            Some(GatewayFormat::ActisenseAscii),
            b"A000001.000 02FF2 1F801 0102",
        );
        recorder.line(&ascii, Duration::ZERO);
        drop(recorder);
        assert_eq!(recorded(&data).lines().count(), 2);
    }

    #[test]
    fn a_message_that_cannot_be_written_and_a_disk_that_fails_are_told() {
        let data = directory("told");
        let mut recorder = Recorder::start(&data).expect("a recorder");
        recorder.configure(&[full(Format::Candump)]);
        // Twelve bytes in a group of one frame.
        let long = line(
            Some(GatewayFormat::ActisenseAscii),
            b"A000001.000 02FF2 1F801 000102030405060708090A0B",
        );
        recorder.line(&long, Duration::ZERO);
        recorder.line(&long, Duration::ZERO);
        until(|| recorder.lost() == 2);
        drop(recorder);

        std::fs::write(data.join("recorded"), "").expect("in the way");
        let mut recorder = Recorder::start(&data).expect("a recorder");
        recorder.configure(&[full(Format::Nmea0183)]);
        recorder.line(&line(None, b"$GPGLL"), Duration::ZERO);
        let mut problems = Vec::new();
        until(|| {
            problems.extend(recorder.take_problems());
            problems.len() == 2
        });
        assert_eq!(recorder.lost(), 1);
    }

    #[test]
    fn a_long_name_keeps_its_end_so_that_places_of_a_server_stay_apart() {
        assert_eq!(interface_name("gps"), "gps");
        assert_eq!(interface_name("fifteen-letters"), "fifteen-letters");
        assert_eq!(interface_name("masthead-instruments-1"), "masthead~ents-1");
        assert_eq!(interface_name("masthead-instruments-2"), "masthead~ents-2");
    }

    // SPEC-0095, criterion 14.
    #[test]
    fn the_frames_of_a_further_sender_are_written_under_its_address() {
        let data = directory("senders");
        let mut recorder = Recorder::start(&data).expect("a recorder");
        recorder.configure(&[full(Format::Candump)]);
        for from in ["10.0.0.5", "10.0.0.7", "10.0.0.5"] {
            recorder.line(
                &Line {
                    sender: Some(from.parse().expect("an address")),
                    ..line(
                        Some(GatewayFormat::YachtDevicesRaw),
                        b"00:00:01.000 R 09F80102 01",
                    )
                },
                Duration::ZERO,
            );
        }
        drop(recorder);
        let written = recorded(&data);
        let named: Vec<&str> = written
            .lines()
            .filter_map(|line| line.split(' ').nth(1))
            .collect();
        assert_eq!(named, ["gps", "10.0.0.7", "gps"]);
    }
}
