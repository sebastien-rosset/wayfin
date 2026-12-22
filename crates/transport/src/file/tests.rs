//! Tests for SPEC-0021 criterion 9 (log file).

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
    assert!(at[2] - at[1] >= Duration::from_millis(90), "{at:?}");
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
fn a_log_over_the_size_limit_or_not_a_file_is_not_opened() {
    // Sparse files: no disk is used.
    let at_limit = TempLog::new("at-limit", b"");
    std::fs::File::options()
        .write(true)
        .open(&at_limit.0)
        .unwrap()
        .set_len(MAX_LOG_LEN)
        .unwrap();
    assert_eq!(open_error(&at_limit.0), None);
    let over = TempLog::new("over-limit", b"");
    std::fs::File::options()
        .write(true)
        .open(&over.0)
        .unwrap()
        .set_len(MAX_LOG_LEN + 1)
        .unwrap();
    assert_eq!(open_error(&over.0), Some(std::io::ErrorKind::InvalidInput));
    // A directory and a device are not logs.
    assert_eq!(
        open_error(std::env::temp_dir()),
        Some(std::io::ErrorKind::InvalidInput)
    );
    #[cfg(unix)]
    assert_eq!(
        open_error("/dev/zero"),
        Some(std::io::ErrorKind::InvalidInput)
    );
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
