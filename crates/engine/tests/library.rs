//! SPEC-0103: the library through `engine-api`, beside a running engine, and its daily copy
//! (criteria 12 and 13).

#![allow(clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine_api::{Engine, Event, LibraryChange, LibraryError, LibraryRead, Waypoint};
use geodesy::Position;

const FILE: &str = "library.db";
const COPY: &str = "library.backup.db";

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("engine-library-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("directory");
    path
}

fn waypoint(name: &str) -> Waypoint {
    Waypoint {
        extras: Default::default(),
        name: name.to_owned(),
        position: Position::from_degrees(48.1, -4.5).expect("position"),
        note: String::new(),
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn add(data: &Path, name: &str) {
    let mut library = engine::library(data).expect("opens");
    library.add_waypoint(&waypoint(name)).expect("saved");
}

#[test]
fn a_client_saves_exports_and_imports_without_starting_a_connection() {
    let (from, to) = (directory("from"), directory("to"));
    add(&from, "Buoy");
    let file = engine::library(&from)
        .expect("opens")
        .export(&[], engine_api::Times::default())
        .expect("exported");
    let mut library = engine::library(&to).expect("opens");
    let report = library.import(file.as_bytes()).expect("imported");
    assert_eq!((report.waypoints, report.routes), (1, 0));
    assert_eq!(library.waypoints().expect("list")[0].data, waypoint("Buoy"));
}

#[test]
fn a_file_that_cannot_be_read_is_refused_with_the_reason() {
    let data = directory("refused");
    let mut library = engine::library(&data).expect("opens");
    let refused = library.import(b"<!DOCTYPE gpx><gpx/>");
    assert!(
        matches!(refused, Err(LibraryError::Refused(_))),
        "{refused:?}"
    );
    let large = vec![b' '; engine_api::MAX_GPX_BYTES + 1];
    let refused = library.import(&large);
    assert!(
        matches!(refused, Err(LibraryError::Refused(_))),
        "{refused:?}"
    );
}

#[test]
fn the_library_is_used_while_an_engine_runs_on_the_directory() {
    let data = directory("running");
    let engine = engine::start(&data).expect("starts");
    add(&data, "Buoy");
    let library = engine::library(&data).expect("opens");
    assert_eq!(library.waypoints().expect("list").len(), 1);
    assert!(!engine.has_failed());
}

#[test]
fn an_engine_copies_a_library_that_changed() {
    let data = directory("copy");
    add(&data, "Buoy");
    assert!(!data.join(COPY).exists());
    let _engine = engine::start(&data).expect("starts");
    until("a copy", || data.join(COPY).exists());
}

#[test]
fn a_copy_that_cannot_be_made_is_said() {
    let data = directory("no-copy");
    add(&data, "Buoy");
    // Nothing can be renamed over a directory.
    std::fs::create_dir(data.join(COPY)).expect("directory");
    let engine = engine::start(&data).expect("starts");
    until("a notice", || {
        engine
            .notices(0)
            .iter()
            .any(|notice| matches!(&notice.event, Event::Problem(text) if text.contains(COPY)))
    });
    assert!(!engine.has_failed());
}

#[test]
fn an_engine_makes_no_library_where_there_is_none() {
    let data = directory("none");
    drop(engine::start(&data).expect("starts"));
    assert!(!data.join(FILE).exists());
}

#[test]
fn an_unreadable_library_is_said_left_as_it_is_and_the_engine_runs() {
    let data = directory("unreadable");
    std::fs::write(data.join(FILE), b"not a database, not at all").expect("write");
    let engine = engine::start(&data).expect("starts");
    until("a notice", || {
        engine
            .notices(0)
            .iter()
            .any(|notice| matches!(&notice.event, Event::Problem(text) if text.contains("library")))
    });
    assert!(!engine.has_failed());
    assert!(matches!(
        engine::library(&data).map(|_| ()),
        Err(LibraryError::Unreadable(_))
    ));
    assert_eq!(
        std::fs::read(data.join(FILE)).expect("read"),
        b"not a database, not at all"
    );
    assert!(!data.join(COPY).exists());
}

#[test]
fn a_client_gets_a_saved_route_with_fewer_points_and_nothing_changes() {
    let data = directory("simplified");
    let mut library = engine::library(&data).expect("opens");
    let points = (0..5)
        .map(|i| engine_api::RoutePoint {
            extras: Default::default(),
            position: Position::from_degrees(48.0, -4.5 + f64::from(i) * 0.01).expect("position"),
            name: String::new(),
            waypoint: None,
            leg: engine_api::Leg::default(),
            margins: None,
        })
        .collect();
    let saved = library
        .add_route(&engine_api::Route {
            profile: None,
            extras: Default::default(),
            name: "Home".to_owned(),
            note: String::new(),
            points,
        })
        .expect("saved");
    let mut request = engine_api::Simplify {
        fit: engine_api::Fit::AtMost(2),
        keep_named: true,
        keep: Vec::new(),
        marks: Vec::new(),
    };
    let found = library
        .simplified_route(&saved.id, &request)
        .expect("simplified");
    assert_eq!((found.revision, found.kept), (saved.revision, vec![0, 4]));
    assert_eq!(library.route(&saved.id).expect("read"), saved);
    library
        .replace_route(&saved.id, found.revision, &found.route)
        .expect("it can be saved over the one it was made from");

    let unknown = engine_api::Id::parse(&"f".repeat(32)).expect("id");
    assert_eq!(
        library.simplified_route(&unknown, &request),
        Err(LibraryError::NotFound(unknown.clone()))
    );
    request.fit = engine_api::Fit::AtMost(1);
    assert_eq!(
        library.simplified_route(&saved.id, &request),
        Err(LibraryError::CannotFit { fewest: 2 })
    );
}
