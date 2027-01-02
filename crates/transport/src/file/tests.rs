//! Tests for SPEC-0021 criterion 9 (log file).

use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ingest::stream::frame::{LineFramer, MAX_LINE_LEN};
use ingest::stream::replay::{DEFAULT_GAP, Speed};

use super::*;
use crate::connection::{Config, Reason, State, spawn};
use crate::testkit::*;

/// A file in the temporary directory, removed when dropped.
struct TempLog(PathBuf);

impl TempLog {
    fn new(name: &str, content: &[u8]) -> Self {
        let path =
            std::env::temp_dir().join(format!("transport-test-{}-{name}", std::process::id()));
        std::fs::write(&path, content).unwrap();
        Self(path)
    }
}

impl Drop for TempLog {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A log with good lines, a bad checksum, noise and an overlong line.
fn bad_log() -> Vec<u8> {
    let mut log = Vec::new();
    for line in [
        sentence(1).into_bytes(),
        b"$GPXXX,2*00".to_vec(),
        b"\xFF\x00\xFEnoise".to_vec(),
        format!("${}", "L".repeat(MAX_LINE_LEN * 2)).into_bytes(),
        sentence(3).into_bytes(),
    ] {
        log.extend_from_slice(&line);
        log.extend_from_slice(b"\r\n");
    }
    log
}

fn config() -> Config {
    Config {
        poll: Duration::from_millis(5),
        ..Config::log()
    }
}

#[test]
fn an_unpaced_replay_gives_every_line_exactly_and_ends() {
    let log = bad_log();
    let file = TempLog::new("bad.log", &log);
    let (tx, rx) = channel(64);
    let endpoint = LogFile::new(&file.0, Speed::Unpaced, DEFAULT_GAP);
    let handle = spawn(9, endpoint, config(), Instant::now(), tx).unwrap();
    let events = collect_until(&rx, |e| states(e).contains(&State::Ended));
    // What a live port would have made of the same bytes.
    let mut expected = Vec::new();
    LineFramer::new().push(&log, |l| expected.push(l.to_vec()));
    assert_eq!(lines(&events), expected);
    assert_eq!(expected.len(), 3);
    assert_eq!(senders(&events), vec![None; 3]);
    assert_eq!(
        states(&events),
        vec![State::Connecting, State::Connected, State::Ended]
    );
    // The thread ends by itself.
    let deadline = Instant::now() + Duration::from_secs(1);
    while !handle.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(handle.is_finished());
    handle.stop();
}

#[test]
fn a_ratio_holds_lines_back_until_their_time() {
    // Three lines 400 ms apart at four times the speed: 100 ms apart.
    let log = format!("{}\r\n{}\r\n{}\r\n", sentence(1), sentence(2), sentence(3));
    let file = TempLog::new("paced.log", log.as_bytes());
    let (tx, rx) = channel(64);
    let endpoint = LogFile::new(&file.0, Speed::Ratio(4.0), Duration::from_millis(400));
    let handle = spawn(9, endpoint, config(), Instant::now(), tx).unwrap();
    let events = collect_until(&rx, |e| states(e).contains(&State::Ended));
    let at: Vec<Duration> = events
        .iter()
        .filter_map(|e| match e {
            crate::connection::Event::Line { at, .. } => Some(*at),
            _ => None,
        })
        .collect();
    assert_eq!(at.len(), 3);
    assert!(at[1] - at[0] >= Duration::from_millis(90), "{at:?}");
    // From the start, not from the line before: a late wake releases two lines close together.
    assert!(at[2] - at[0] >= Duration::from_millis(190), "{at:?}");
    assert!(at[2] - at[0] < Duration::from_secs(2), "{at:?}");
    handle.stop();
}

#[test]
fn a_missing_file_is_an_open_failure() {
    let (tx, rx) = channel(64);
    let endpoint = LogFile::new("/this/log/does/not/exist.nmea", Speed::Unpaced, DEFAULT_GAP);
    let handle = spawn(9, endpoint, quick_config(), Instant::now(), tx).unwrap();
    let events = collect_until(&rx, |e| {
        states(e)
            .iter()
            .any(|s| matches!(s, State::Disconnected(Reason::OpenFailed(_))))
    });
    assert!(
        states(&events).contains(&State::Disconnected(Reason::OpenFailed(
            std::io::ErrorKind::NotFound
        )))
    );
    handle.stop();
}

/// Opens `path` as a log and gives what the open said.
fn open_error(path: impl Into<PathBuf>) -> Option<std::io::ErrorKind> {
    let mut endpoint = LogFile::new(path, Speed::Unpaced, DEFAULT_GAP);
    endpoint.open(None).err().map(|e| e.kind())
}

#[test]
fn a_log_of_two_gibibytes_gives_its_first_lines_at_once() {
    // A sparse file: two good lines and then a hole that reads as zeros. Reading it whole would take
    // 2 GiB of memory and a long time; a stream gives the lines and is stopped.
    let head = format!("{}\r\n{}\r\n", sentence(1), sentence(2));
    let file = TempLog::new("huge.log", head.as_bytes());
    std::fs::File::options()
        .write(true)
        .open(&file.0)
        .unwrap()
        .set_len(2 * 1024 * 1024 * 1024)
        .unwrap();
    let (tx, rx) = channel(64);
    let endpoint = LogFile::new(&file.0, Speed::Unpaced, DEFAULT_GAP);
    let handle = spawn(9, endpoint, config(), Instant::now(), tx).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 2);
    assert_eq!(
        lines(&events),
        vec![sentence(1).into_bytes(), sentence(2).into_bytes()]
    );
    handle.stop();
}

#[test]
fn a_directory_is_not_a_log() {
    assert_eq!(
        open_error(std::env::temp_dir()),
        Some(std::io::ErrorKind::InvalidInput)
    );
}

/// A reader that gives a few bytes at a time and is interrupted between them, as a slow disk or a
/// signal would.
struct Chunky {
    data: Vec<u8>,
    at: usize,
    chunk: usize,
    interrupt: bool,
}

impl Read for Chunky {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.interrupt = !self.interrupt;
        if self.interrupt {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        let n = buf.len().min(self.chunk).min(self.data.len() - self.at);
        buf[..n].copy_from_slice(&self.data[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

fn unpaced<R: Read>(input: R) -> LogReader<R> {
    LogReader::new(input, DEFAULT_GAP, Speed::Unpaced)
}

/// Reads `reader` to its end, and fails the test instead of hanging when it does not end. Gives what it
/// read and the reader.
fn read_all_in_time<R: Read + Send + 'static>(mut reader: LogReader<R>) -> (Vec<u8>, LogReader<R>) {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let result = reader.read_to_end(&mut out).map(|_| (out, reader));
        let _ = tx.send(result);
    });
    rx.recv_timeout(Duration::from_secs(2))
        .expect("the reader did not end")
        .unwrap()
}

fn read_to_end_in_time<R: Read + Send + 'static>(reader: LogReader<R>) -> Vec<u8> {
    read_all_in_time(reader).0
}

/// Everything a reader gives, an unpaced log read to its end.
fn all_of(log: &[u8], name: &str) -> Vec<u8> {
    let file = TempLog::new(name, log);
    let mut endpoint = LogFile::new(&file.0, Speed::Unpaced, DEFAULT_GAP);
    read_to_end_in_time(endpoint.open(None).unwrap())
}

/// What the reader must give: each non-empty line, ended by `CR LF`.
fn expected(log: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for line in log.split(|b| matches!(b, b'\r' | b'\n')) {
        if !line.is_empty() {
            out.extend_from_slice(line);
            out.extend_from_slice(b"\r\n");
        }
    }
    out
}

#[test]
fn lines_of_any_length_are_given_byte_for_byte() {
    // Around the start held to place a line (1 024) and the read buffer (8 192), with every kind of end
    // and none at the end of the file.
    for len in [
        1usize, 2, 1023, 1024, 1025, 2047, 2048, 8191, 8192, 8193, 20_000,
    ] {
        for end in ["\r\n", "\n", "\r", ""] {
            let log = format!("{}\n\n{}{end}", "a".repeat(len), "b".repeat(len));
            assert_eq!(
                all_of(log.as_bytes(), "lengths.log"),
                expected(log.as_bytes()),
                "{len} {end:?}"
            );
        }
    }
}

#[test]
fn a_log_with_nothing_but_line_ends_is_empty() {
    assert_eq!(all_of(b"\r\n\n\r\r\n", "ends.log"), b"");
    assert_eq!(all_of(b"", "nothing.log"), b"");
}

#[test]
fn any_bytes_are_given_as_their_lines() {
    // A fixed pseudo-random sequence (xorshift): runs of ordinary bytes, line ends and start characters,
    // with lengths that cross the start held to place a line and the read buffer.
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for round in 0..60 {
        let len = (next() % 20_000) as usize;
        let log: Vec<u8> = (0..len)
            .map(|_| match next() % 40 {
                0 => b'\r',
                1 => b'\n',
                2 => b'$',
                3 => (next() % 256) as u8,
                _ => b'a',
            })
            .collect();
        assert_eq!(all_of(&log, "any.log"), expected(&log), "round {round}");
    }
}

#[test]
fn an_empty_log_ends_at_once() {
    let file = TempLog::new("empty.log", b"");
    let (tx, rx) = channel(64);
    let endpoint = LogFile::new(&file.0, Speed::Unpaced, DEFAULT_GAP);
    let handle = spawn(9, endpoint, config(), Instant::now(), tx).unwrap();
    let events = collect_until(&rx, |e| states(e).contains(&State::Ended));
    assert_eq!(
        states(&events),
        vec![State::Connecting, State::Connected, State::Ended]
    );
    assert!(lines(&events).is_empty());
    handle.stop();
}

#[test]
fn a_log_is_replayed_with_its_tag_block_times() {
    use ingest::nmea0183::checksum;
    let tag = |ms: u64| {
        let entries = format!("c:{ms}");
        format!("\\{entries}*{:02X}\\", checksum(&entries))
    };
    let log = format!(
        "{}{}\r\n{}{}\r\n",
        tag(1_700_000_000_000),
        sentence(1),
        tag(1_700_000_000_200),
        sentence(2)
    );
    let file = TempLog::new("tagged.log", log.as_bytes());
    let (tx, rx) = channel(64);
    let endpoint = LogFile::new(&file.0, Speed::Ratio(2.0), DEFAULT_GAP);
    let handle = spawn(9, endpoint, config(), Instant::now(), tx).unwrap();
    let events = collect_until(&rx, |e| states(e).contains(&State::Ended));
    let at: Vec<Duration> = events
        .iter()
        .filter_map(|e| match e {
            crate::connection::Event::Line { at, .. } => Some(*at),
            _ => None,
        })
        .collect();
    assert_eq!(at.len(), 2);
    // 200 ms of log at twice the speed.
    assert!(at[1] - at[0] >= Duration::from_millis(90), "{at:?}");
    assert!(at[1] - at[0] < Duration::from_millis(800), "{at:?}");
    handle.stop();
}

#[test]
fn small_and_interrupted_reads_give_the_same_bytes() {
    let log = format!(
        "{}\r\n\n{}\r{}",
        "a".repeat(3000),
        sentence(1),
        "b".repeat(1500)
    );
    for chunk in [1usize, 7, 100, 1024, 8192] {
        let reader = unpaced(Chunky {
            data: log.clone().into_bytes(),
            at: 0,
            chunk,
            interrupt: false,
        });
        assert_eq!(
            read_to_end_in_time(reader),
            expected(log.as_bytes()),
            "{chunk}"
        );
    }
}

#[test]
fn a_line_is_placed_from_its_first_1024_bytes_however_it_is_read() {
    // A tag block with a time and a sentence (about 45 bytes), 1 000 good bytes and a byte that is not
    // text. Placing sees 1 024 bytes of it, which are text, so the line has a time; if it saw more it
    // would not.
    let entries = "c:1700000000000";
    let line = format!(
        "\\{entries}*{:02X}\\{}{}",
        ingest::nmea0183::checksum(entries),
        sentence(1),
        "a".repeat(1000)
    );
    let mut data = line.into_bytes();
    data.push(0xFF);
    data.extend_from_slice(b"\r\n");
    for chunk in [100usize, 1, 5000] {
        let reader = unpaced(Chunky {
            data: data.clone(),
            at: 0,
            chunk,
            interrupt: false,
        });
        let (out, reader) = read_all_in_time(reader);
        assert_eq!(out.len(), data.len(), "{chunk}");
        assert_eq!(reader.pacer.stats().timed, 1, "{chunk}");
    }
}

#[test]
fn a_read_error_that_is_not_an_interruption_is_given_not_retried() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::PermissionDenied.into())
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(unpaced(Broken).read(&mut [0u8; 16]));
    });
    let result = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("the reader retried an error that is not an interruption");
    assert_eq!(
        result.unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );
}

// SPEC-0102, criteria 9 and 10.

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut packer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut packer, bytes).unwrap();
    packer.finish().unwrap()
}

/// The events of an unpaced replay of this file, up to the first that says it is over.
fn replay(name: &str, content: &[u8]) -> Vec<crate::connection::Event> {
    let file = TempLog::new(name, content);
    let (tx, rx) = channel(4096);
    let endpoint = LogFile::new(&file.0, Speed::Unpaced, DEFAULT_GAP);
    let handle = spawn(9, endpoint, config(), Instant::now(), tx).unwrap();
    let events = collect_until(&rx, |e| {
        states(e)
            .iter()
            .any(|s| matches!(s, State::Ended | State::Disconnected(Reason::ReadFailed(_))))
    });
    handle.stop();
    events
}

#[test]
fn a_gzip_log_is_replayed_as_the_plain_one_whatever_its_name() {
    let log = bad_log();
    let events = replay("packed.log", &gzip(&log));
    assert_eq!(lines(&events), lines(&replay("plain.log", &log)));
    assert_eq!(states(&events).last(), Some(&State::Ended));
}

#[test]
fn several_gzip_members_are_one_log() {
    let one = format!("{}\r\n", sentence(1));
    let two = format!("{}\r\n", sentence(2));
    let mut packed = gzip(one.as_bytes());
    packed.extend(gzip(two.as_bytes()));
    let events = replay("members.gz", &packed);
    assert_eq!(
        lines(&events),
        [sentence(1).into_bytes(), sentence(2).into_bytes()]
    );
}

#[test]
fn a_gzip_log_cut_short_gives_what_is_whole_and_says_the_read_failed() {
    let log: String = (0..2000)
        .map(|n| format!("{}\r\n", sentence(n % 100)))
        .collect();
    let mut packed = gzip(log.as_bytes());
    packed.truncate(packed.len() / 2);
    let events = replay("cut.gz", &packed);
    let read = lines(&events);
    assert!(!read.is_empty());
    assert!(read.len() < 2000);
    assert_eq!(read[0], sentence(0).into_bytes());
    assert!(matches!(
        states(&events).last(),
        Some(State::Disconnected(Reason::ReadFailed(_)))
    ));
}

#[test]
fn a_gzip_log_keeps_its_timing() {
    let log = format!("{}\r\n{}\r\n{}\r\n", sentence(1), sentence(2), sentence(3));
    let file = TempLog::new("paced.gz", &gzip(log.as_bytes()));
    let (tx, rx) = channel(64);
    let endpoint = LogFile::new(&file.0, Speed::Ratio(4.0), Duration::from_millis(400));
    let started = Instant::now();
    let handle = spawn(9, endpoint, config(), started, tx).unwrap();
    let events = collect_until(&rx, |e| states(e).contains(&State::Ended));
    assert_eq!(lines(&events).len(), 3);
    assert!(started.elapsed() >= Duration::from_millis(200));
    handle.stop();
}

// SPEC-0116 criterion 4.
#[test]
fn a_binary_log_is_replayed_unchanged_at_the_times_of_its_frames() {
    // Two `0x93` frames 400 ms apart, at four times the speed.
    let frame = |millis: u32| {
        let mut body = vec![0x93, 11, 2, 1, 0xF8, 1, 255, 5];
        body.extend(millis.to_le_bytes());
        body.push(0);
        let sum = body.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
        body.push(sum.wrapping_neg());
        [&[0x10, 0x02][..], &body, &[0x10, 0x03]].concat()
    };
    let log = [frame(1_000), frame(1_400)].concat();
    let file = TempLog::new("binary.ebl", &log);
    let (tx, rx) = channel(64);
    let endpoint = LogFile::new(&file.0, Speed::Ratio(4.0), DEFAULT_GAP).binary();
    let framing = config().with_framing(ingest::stream::frame::Framing::ActisenseLog);
    let handle = spawn(9, endpoint, framing, Instant::now(), tx).unwrap();
    let events = collect_until(&rx, |e| states(e).contains(&State::Ended));
    let at: Vec<Duration> = events
        .iter()
        .filter_map(|e| match e {
            crate::connection::Event::Line { at, .. } => Some(*at),
            _ => None,
        })
        .collect();
    assert_eq!(at.len(), 2);
    assert!(at[1] - at[0] >= Duration::from_millis(90), "{at:?}");
    handle.stop();
}

/// A file that fails after its first bytes, once or for good, and then gives the rest.
struct Failing {
    bytes: std::io::Cursor<Vec<u8>>,
    error: Option<std::io::ErrorKind>,
}

impl Read for Failing {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.bytes.position() >= 2
            && let Some(kind) = self.error.take()
        {
            return Err(kind.into());
        }
        self.bytes.read(buf)
    }
}

// SPEC-0116 criterion 4: an interrupted read is tried again and another error is passed on.
#[test]
fn a_binary_log_survives_an_interrupted_read() {
    let bytes = vec![0x10, 0x02, 0xA0, 0x00, 0x60, 0x10, 0x03];
    let replay = LogFile::new("unused", Speed::Unpaced, DEFAULT_GAP).binary();
    let read = |error| {
        let mut reader = replay
            .reader(Failing {
                bytes: std::io::Cursor::new(bytes.clone()),
                error: Some(error),
            })
            .unwrap();
        let mut out = Vec::new();
        let mut buffer = [0; 64];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => return Ok(out),
                Ok(n) => out.extend_from_slice(&buffer[..n]),
                Err(error) => return Err(error.kind()),
            }
        }
    };
    assert_eq!(read(std::io::ErrorKind::Interrupted), Ok(bytes.clone()));
    assert_eq!(
        read(std::io::ErrorKind::BrokenPipe),
        Err(std::io::ErrorKind::BrokenPipe)
    );
}

// SPEC-0238, criteria 6 and 7.
#[test]
fn the_wait_for_a_line_follows_the_speed_of_the_clock() {
    let ms = Duration::from_millis;
    assert_eq!(wait_for(ms(40), 1.0, false), ms(40));
    assert_eq!(wait_for(ms(40), 4.0, false), ms(10));
    assert_eq!(wait_for(ms(40), 0.5, false), ms(80));
    assert_eq!(wait_for(ms(5000), 1.0, false), READ_TIMEOUT);
    assert_eq!(wait_for(ms(40), 4.0, true), READ_TIMEOUT);
}

// SPEC-0238, criterion 7.
#[test]
fn a_reader_stands_only_on_a_paused_clock() {
    let mut reader = unpaced(&b""[..]);
    assert!(!reader.stands());
    let clock = std::sync::Arc::new(crate::clock::RunClock::new());
    reader.time = Time::Run(clock.clone());
    assert!(!reader.stands());
    clock.set_paused(true);
    assert!(reader.stands());
}
