//! SPEC-0167, criteria 1, 3, 8, 9 and 10, without an engine running.

use std::time::Duration;

use engine_api::{Monotonic, SourceId};

use super::*;

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("values-log-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("directory");
    path
}

fn value(number: f64) -> Vec<Measured> {
    vec![Measured {
        path: Path::new("a.b").expect("a path"),
        source: SourceId::new("s"),
        value: Value::Number(number),
        selected: true,
    }]
}

fn times(data: &File) -> Vec<i64> {
    let page = Kept::new(data).values(&ValuesRequest::default());
    page.expect("values")
        .moments
        .iter()
        .map(|m| m.time)
        .collect()
}

#[test]
fn a_stale_value_is_not_collected() {
    let mut pipeline = crate::inputs::Pipeline::new(&["a".to_owned()]);
    let body = "SDDPT,10.5,0.5";
    pipeline.handle(&transport::Event::Line {
        connection: 0,
        at: Duration::from_secs(1),
        sender: None,
        bytes: format!("${body}*{:02X}", ingest::nmea0183::checksum(body)).into_bytes(),
    });
    pipeline.tick(Monotonic::from_millis(1000));
    let snapshot = pipeline.cell().load();
    let at = |millis| collect(&snapshot, Monotonic::from_millis(millis));
    assert!(
        at(1000)
            .iter()
            .any(|v| v.path.as_str() == "environment.depth.belowTransducer" && v.selected)
    );
    assert_eq!(at(3_600_000), []);
}

#[test]
fn what_waits_is_written_at_the_end_and_dated_once() {
    let data = directory("dated");
    let mut log = ValuesLog::start(&data, 1_000_000_000).expect("starts");
    log.add(10_000, 10_000, value(1.0));
    log.add(20_000, 20_000, value(2.0));
    // The date is a million ahead of the monotonic clock.
    assert!(log.dated(1_000_000));
    log.add(1_030_000, 30_000, value(3.0));
    assert!(log.dated(9_000_000));
    drop(log);
    assert_eq!(times(&data), [1_010_000, 1_020_000, 1_030_000]);
}

#[test]
fn a_file_that_cannot_be_read_is_said_once_and_left() {
    let data = directory("damaged");
    std::fs::write(data.join(FILE), b"not a database").expect("write");
    let mut log = ValuesLog::start(&data, 1_000_000_000).expect("starts");
    log.add(1, 1, value(1.0));
    log.add(2, 2, value(1.0));
    let mut problems = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while problems.is_empty() {
        assert!(Instant::now() < deadline, "not said");
        problems.extend(log.take_problems());
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(100));
    problems.extend(log.take_problems());
    assert_eq!(problems.len(), 1, "{problems:?}");
    drop(log);
    assert_eq!(
        std::fs::read(data.join(FILE)).expect("there"),
        b"not a database"
    );
}

#[test]
fn a_hung_disk_holds_up_nothing_and_is_said_once() {
    let (sender, _receiver) = mpsc::sync_channel(1);
    let mut log = ValuesLog {
        sender,
        thread: None,
        problems: Arc::default(),
        dropped: false,
        said_dropped: false,
    };
    for time in 0..3 {
        log.add(time, time, value(1.0));
    }
    assert!(!log.dated(0));
    assert_eq!(log.take_problems().len(), 1);
    assert!(log.take_problems().is_empty());
}

#[test]
fn only_times_that_are_off_are_moved() {
    let mut spans = Spans::default();
    spans.note(1, 1_000, 0);
    spans.note(2, 2_000, 1_000);
    // The computer's clock is set.
    spans.note(3, 50_000, 2_000);
    assert_eq!(spans.shifts(49_000), [(1, 2, 48_000)]);
    assert_eq!(spans.shifts(0), []);
}
