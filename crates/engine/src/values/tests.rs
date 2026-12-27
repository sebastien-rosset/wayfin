//! SPEC-0167, criteria 1, 3, 8, 9 and 10, without an engine running.

use std::time::Duration;

use engine_api::{Monotonic, SourceId};

use database::values::ValuesStore;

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
    log.add(10_000, 0, value(1.0));
    log.add(20_000, 0, value(2.0));
    // The date is a million ahead of the monotonic clock.
    assert!(log.dated(1_000_000));
    log.add(1_030_000, 1_000_000, value(3.0));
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
    let (mut offset, mut spans) = (Offset::default(), Spans::default());
    spans.note(1, offset.of(1_000, 0));
    // A millisecond between the two clocks is the same offset.
    spans.note(2, offset.of(2_001, 1_000));
    // The computer's clock is set.
    spans.note(3, offset.of(50_000, 2_000));
    assert_eq!(spans.shifts(49_000), [(1, 2, 48_000)]);
    assert_eq!(spans.shifts(0), []);
}

// Criterion 7, at the next start.
#[test]
fn a_lower_limit_shrinks_the_files_when_writing_starts() {
    let data = directory("lower");
    let mut store = ValuesStore::open(&data).expect("opens");
    let many: Vec<Measured> = (0..200)
        .map(|n| Measured {
            path: Path::new(&format!("a.p{n}")).expect("a path"),
            ..value(1.0).remove(0)
        })
        .collect();
    for time in 0..1_500 {
        store.add(time, &many).expect("added");
    }
    drop(store);
    let size = || std::fs::metadata(data.join(FILE)).expect("there").len();
    assert!(size() > 3_000_000, "{}", size());
    let log = ValuesLog::start(&data, 2_000_000).expect("starts");
    // Not by dropping the log: that gives up on a slow disk, and a busy machine is one.
    let deadline = Instant::now() + Duration::from_secs(120);
    while size() > 2_000_000 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(size() <= 2_000_000, "{}", size());
    drop(log);
}

// Criterion 3.
#[test]
fn a_withdrawn_value_and_another_vessels_are_not_collected() {
    let mut pipeline = crate::inputs::Pipeline::new(&["a".to_owned()]);
    let hear = |pipeline: &mut crate::inputs::Pipeline, body: &str, at: u64| {
        let mark = if body.starts_with("AI") { '!' } else { '$' };
        pipeline.handle(&transport::Event::Line {
            connection: 0,
            at: Duration::from_secs(at),
            sender: None,
            bytes: format!("{mark}{body}*{:02X}", ingest::nmea0183::checksum(body)).into_bytes(),
        });
        pipeline.tick(Monotonic::from_millis(at * 1000));
        collect(&pipeline.cell().load(), Monotonic::from_millis(at * 1000))
    };
    // A class A position report of another vessel.
    hear(
        &mut pipeline,
        "AIVDM,1,1,,A,13aEOK?P00PD2wVMdLDRhgvL289?,0",
        1,
    );
    let live = hear(&mut pipeline, "SDDPT,10.5,0.5", 2);
    assert!(
        live.iter()
            .all(|v| !v.path.as_str().starts_with("navigation"))
    );
    assert!(!live.is_empty());
    // Heard no more, it is stale.
    pipeline.tick(Monotonic::from_millis(60_000));
    let stale = collect(&pipeline.cell().load(), Monotonic::from_millis(60_000));
    assert!(stale.is_empty(), "{stale:?}");
    // Its connection is gone, which withdraws it at once.
    hear(&mut pipeline, "SDDPT,10.5,0.5", 61);
    pipeline.remove(0);
    // A second on, so that a snapshot is published, and well before it would be stale.
    pipeline.tick(Monotonic::from_millis(62_000));
    let gone = collect(&pipeline.cell().load(), Monotonic::from_millis(62_000));
    assert!(gone.is_empty(), "{gone:?}");
}

// Criterion 13: what turns a moment into an orientation.
#[test]
fn an_orientation_needs_heading_roll_and_pitch() {
    let measured = |path: &str, number: f64, selected: bool| Measured {
        path: Path::new(path).expect("a path"),
        source: SourceId::new("s"),
        value: Value::Number(number),
        selected,
    };
    let of = |values: &[(&str, f64)]| {
        attitude(&Moment {
            time: 0,
            values: values
                .iter()
                .map(|&(path, number)| measured(path, number, true))
                .collect(),
        })
    };
    let turned = [
        ("navigation.attitude.roll", 0.2),
        ("navigation.attitude.pitch", 0.1),
    ];
    let with = |more: &[(&str, f64)]| of(&[&turned[..], more].concat());
    let expected = |heading| {
        Some(Attitude {
            heading,
            roll: 0.2,
            pitch: 0.1,
        })
    };
    assert_eq!(with(&[("navigation.headingMagnetic", 1.5)]), expected(1.5));
    let true_heading = ("navigation.headingTrue", 2.0);
    let variation = ("navigation.magneticVariation", 0.25);
    assert_eq!(with(&[true_heading, variation]), expected(1.75));
    assert_eq!(with(&[true_heading]), None);
    assert_eq!(with(&[]), None);
    assert_eq!(of(&[("navigation.headingMagnetic", 1.5), turned[0]]), None);
    // The source the boat's value came from, wherever it stands.
    let two = Moment {
        time: 0,
        values: vec![measured("a.b", 1.0, false), measured("a.b", 2.0, true)],
    };
    assert_eq!(number(&two, "a.b"), Some(2.0));
}
