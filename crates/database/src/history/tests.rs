#![allow(clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use super::*;

fn directory(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("history-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    directory
}

fn point(of: Tracked, at: i64) -> Record {
    Record::Point {
        of,
        at,
        until: at + 10_000,
        point: TrackPoint {
            at: Monotonic::ZERO,
            position: Position::from_degrees(50.0, -4.0).expect("a position"),
            speed: Some(5.0),
            course: Some(Angle::from_radians(1.0)),
            turn: None,
            source: SourceId::new("ais"),
            quality: Quality::Good,
            basis: Basis::Measured,
            fix: Some(Fix::DeadReckoning),
        },
    }
}

fn sample(at: i64, value: Value) -> Record {
    Record::Sample {
        path: ValuePath::new("navigation.speedOverGround").expect("a path"),
        at,
        sample: Sample {
            at: Monotonic::ZERO,
            value,
            source: SourceId::new("gps"),
            quality: Quality::Suspect,
            basis: Basis::Computed,
            spread: Some(Spread {
                min: 1.0,
                max: 3.0,
                mean: 2.0,
            }),
        },
    }
}

#[test]
fn what_is_saved_is_read_back_and_what_is_old_goes() {
    let directory = directory("round");
    let records = vec![
        point(Tracked::OwnVessel, 1_000),
        sample(2_000, Value::Number(2.5)),
        sample(
            3_000,
            Value::Position(Position::from_degrees(1.0, 2.0).expect("a position")),
        ),
        sample(4_000, Value::Code("Safe".into())),
        sample(5_000, Value::Time(123)),
        point(Tracked::Target(211_000_001), 6_000),
    ];
    let mut history = History::open(&directory).expect("opens");
    history.save(&records, 0).expect("saves");
    drop(history);
    let mut history = History::open(&directory).expect("opens again");
    assert_eq!(history.load().expect("loads"), records);
    history.save(&[], 4_500).expect("prunes");
    assert_eq!(
        history.load().expect("loads"),
        records.get(4..).expect("two")
    );
}

#[test]
fn a_row_that_makes_no_sense_is_passed_over() {
    let directory = directory("rows");
    let mut history = History::open(&directory).expect("opens");
    history
        .save(&[point(Tracked::OwnVessel, 1)], 0)
        .expect("saves");
    history
        .connection
        .execute_batch(
            "INSERT INTO point VALUES (-1, 'x', 0, 900.0, 0, NULL, NULL, NULL, 's', 0, 0, 99);
             INSERT INTO point VALUES (NULL, 2, 2, 900.0, 0, NULL, NULL, NULL, 's', 0, 0, NULL);
             INSERT INTO sample VALUES ('..', 1, 0, 1.0, NULL, 's', 0, 0, NULL, NULL, NULL);
             INSERT INTO sample VALUES ('a', 1, 9, x'00', NULL, 's', 0, 0, NULL, NULL, NULL);",
        )
        .expect("inserts");
    assert_eq!(history.load().expect("loads").len(), 1);
}

#[test]
fn a_file_that_is_none_is_refused_and_left_as_it_is() {
    let directory = directory("garbage");
    let file = directory.join(FILE);
    std::fs::write(
        &file,
        b"not a database, but long enough to be read as one........",
    )
    .expect("written");
    let before = std::fs::read(&file).expect("read");
    assert!(History::open(&directory).is_err());
    assert_eq!(std::fs::read(&file).expect("read"), before);
}
