//! Tests for SPEC-0095, criterion 6.

use std::time::Duration;

use engine_api::Monotonic;
use ingest::nmea0183::checksum;
use transport::Event;

use super::*;
use crate::inputs::Pipeline;

const WALL: Duration = Duration::from_secs(1_700_000_000);

fn pipeline(lines: &[(u16, &str)]) -> Pipeline {
    let mut pipeline = Pipeline::new(&["a".to_owned(), "b".to_owned()]);
    for &(connection, body) in lines {
        pipeline.handle(&Event::Line {
            connection,
            at: Duration::from_secs(1),
            sender: None,
            bytes: format!("${body}*{:02X}", checksum(body)).into_bytes(),
        });
    }
    pipeline.tick(Monotonic::from_millis(1000));
    pipeline
}

fn paths(names: &[&str]) -> Vec<String> {
    names.iter().map(|&n| n.to_owned()).collect()
}

fn at(pipeline: &Pipeline, seconds: u64, names: &[&str], from: Option<&[&str]>) -> Option<String> {
    let from = from.map(paths);
    let now = Monotonic::from_millis(seconds * 1000);
    row(
        &pipeline.cell().load(),
        now,
        WALL,
        &paths(names),
        from.as_deref(),
    )
}

const DEPTH: &str = "environment.depth.belowTransducer";
const GLL: &str = "GPGLL,4807.038,N,01131.000,E,123519,A";

#[test]
fn the_header_names_utc_time_and_each_path() {
    assert_eq!(
        header(&paths(&["navigation.position", DEPTH])),
        "time,navigation.position.latitude,navigation.position.longitude,\
         environment.depth.belowTransducer"
    );
}

#[test]
fn a_row_holds_live_values_in_si_units() {
    let pipeline = pipeline(&[(0, GLL), (0, "SDDPT,10.5,0.5")]);
    let row = at(&pipeline, 1, &["navigation.position", DEPTH], None).expect("a row");
    assert_eq!(row, "2023-11-14T22:13:20Z,48.117300,11.516667,10.5000");
}

#[test]
fn a_value_that_is_not_live_is_an_empty_cell() {
    let pipeline = pipeline(&[(0, GLL), (0, "SDDPT,10.5,0.5")]);
    // The position times out after 5 s; a path never heard is empty too.
    let row = at(&pipeline, 1, &[DEPTH, "navigation.headingTrue"], None).expect("a row");
    assert!(row.ends_with(",10.5000,"), "{row}");
    assert_eq!(
        at(&pipeline, 600, &["navigation.position", DEPTH], None),
        None
    );
}

#[test]
fn the_cross_track_error_comes_from_a_named_connection() {
    let xte = |metres: &str| format!("GPXTE,A,A,{metres},L,N,A");
    let (a, b) = (xte("1.0"), xte("2.0"));
    let pipeline = pipeline(&[(0, &a), (1, &b)]);
    let path = "navigation.courseRhumbline.crossTrackError";
    let only_b = at(&pipeline, 1, &[path], Some(&["b"])).expect("a row");
    // 2 nautical miles, steer left: the boat is to starboard of the track.
    assert!(only_b.ends_with(",3704.0000"), "{only_b}");
}

#[test]
fn only_the_named_connections_give_values() {
    let pipeline = pipeline(&[(0, "SDDPT,10.5,0.5"), (1, "SDDPT,20.0,0.5")]);
    let only_b = at(&pipeline, 1, &[DEPTH], Some(&["b"])).expect("a row");
    assert!(only_b.ends_with(",20.0000"), "{only_b}");
    let either = at(&pipeline, 1, &[DEPTH], None).expect("a row");
    assert!(either.ends_with(",10.5000"), "{either}");
    assert_eq!(at(&pipeline, 1, &[DEPTH], Some(&["c"])), None);
}

// SPEC-0156, criterion 11.
#[test]
fn a_row_moved_beyond_every_date_does_not_panic() {
    for shift in [i64::MIN, i64::MAX] {
        assert!(retimed("0000-01-01T00:00:00Z,x", shift).is_some());
    }
}
