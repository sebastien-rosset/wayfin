//! SPEC-0371: old saved tracks can be thinned.

#![allow(clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use database::library::Library;
use engine_api::{
    Area, LibraryChange, LibraryError, LibraryRead, LoggedPoint, Saved, Thinning, Track,
};
use geodesy::Position;

const NOW: i64 = 1_798_329_600_000;

fn library(name: &str) -> (Library, PathBuf) {
    let directory = std::env::temp_dir().join(format!("thin-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    (Library::open(&directory).expect("a library"), directory)
}

fn point(latitude: f64, longitude: f64, seconds: i64) -> LoggedPoint {
    LoggedPoint {
        position: Position::from_degrees(latitude, longitude).expect("a position"),
        time: Some(NOW + seconds * 1000),
    }
}

/// `count` points due north, 30 s and about 11 m apart.
fn straight(count: i64) -> Vec<LoggedPoint> {
    (0..count)
        .map(|n| point(48.0 + 0.0001 * n as f64, -4.0, 30 * n))
        .collect()
}

fn add(library: &mut Library, segments: Vec<Vec<LoggedPoint>>) -> Saved<Track> {
    let track = Track {
        name: "Sail".to_owned(),
        segments,
    };
    library.add_track(&track).expect("added")
}

fn rule() -> Thinning {
    Thinning {
        tolerance: 10.0,
        keep_every: 600,
        before: None,
    }
}

fn seconds(points: &[LoggedPoint]) -> Vec<i64> {
    points
        .iter()
        .map(|p| (p.time.expect("a time") - NOW) / 1000)
        .collect()
}

// Criteria 1, 3, 6 and 7: a point every ten minutes stays on a straight line.
#[test]
fn a_straight_line_keeps_its_ends_and_a_point_each_while() {
    let (mut library, data) = library("straight");
    let saved = add(&mut library, vec![straight(61), straight(3)]);
    let thinned = library.thin_track(&saved.id, 1, &rule()).expect("thinned");
    assert_eq!((thinned.removed, thinned.revision), (58, 2));
    let track = library.track(&saved.id).expect("the track").data;
    assert_eq!(seconds(&track.segments[0]), [0, 600, 1200, 1800]);
    assert_eq!(seconds(&track.segments[1]), [0, 60]);
    assert_eq!(library.tracks().expect("tracks")[0].points, 6);
    let area = Area {
        south: 48.0,
        north: 48.01,
        west: -4.01,
        east: -3.99,
    };
    assert_eq!(library.within(&area).expect("found").tracks.len(), 1);
    // A second time there is nothing left to take, and the revision stays.
    let again = library.thin_track(&saved.id, 2, &rule()).expect("thinned");
    assert_eq!((again.removed, again.revision), (0, 2));
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 2: a corner 111 m off the line stays.
#[test]
fn a_corner_stays() {
    let (mut library, data) = library("corner");
    let points = vec![
        point(48.0, -4.0, 0),
        point(48.001, -4.0015, 30),
        point(48.002, -4.0, 60),
    ];
    let saved = add(&mut library, vec![points.clone()]);
    let thinned = library.thin_track(&saved.id, 1, &rule()).expect("thinned");
    assert_eq!(thinned.removed, 0);
    assert_eq!(
        library.track(&saved.id).expect("the track").data.segments,
        [points]
    );
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 4.
#[test]
fn only_points_before_the_time_asked_go() {
    let (mut library, data) = library("before");
    let saved = add(&mut library, vec![straight(11)]);
    let rule = Thinning {
        before: Some(NOW + 150_000),
        ..rule()
    };
    let thinned = library.thin_track(&saved.id, 1, &rule).expect("thinned");
    assert_eq!(thinned.removed, 4);
    let track = library.track(&saved.id).expect("the track").data;
    assert_eq!(
        seconds(&track.segments[0]),
        [0, 150, 180, 210, 240, 270, 300]
    );
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 5: the current track has no tolerances until a chunk of it is complete.
#[test]
fn the_current_track_keeps_what_is_being_made_and_goes_on() {
    let (mut library, data) = library("current");
    for point in straight(20) {
        library.log_point(&point, false).expect("saved");
    }
    let id = library.tracks().expect("tracks")[0].id.clone();
    assert_eq!(
        library
            .thin_track(&id, 1, &rule())
            .expect("thinned")
            .removed,
        0
    );
    library
        .log_point(&point(48.01, -4.0, 900), false)
        .expect("saved");
    assert_eq!(library.tracks().expect("tracks")[0].points, 21);
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 6.
#[test]
fn a_wrong_revision_or_rule_is_refused() {
    let (mut library, data) = library("refused");
    let saved = add(&mut library, vec![straight(5)]);
    assert_eq!(
        library.thin_track(&saved.id, 7, &rule()),
        Err(LibraryError::Changed { revision: 1 })
    );
    for wrong in [
        Thinning {
            tolerance: 0.0,
            ..rule()
        },
        Thinning {
            tolerance: f64::NAN,
            ..rule()
        },
        Thinning {
            tolerance: 1001.0,
            ..rule()
        },
        Thinning {
            keep_every: 0,
            ..rule()
        },
    ] {
        assert!(matches!(
            library.thin_track(&saved.id, 1, &wrong),
            Err(LibraryError::Invalid(_))
        ));
    }
    assert_eq!(library.tracks().expect("tracks")[0].points, 5);
    let _ = std::fs::remove_dir_all(data);
}
