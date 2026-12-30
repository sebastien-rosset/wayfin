//! SPEC-0103, criterion 13: the copy is made again and again while an engine runs.

#![allow(clippy::expect_used)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::Instant;

use engine_api::{LibraryChange, LibraryRead, LoggedPoint, Track, Waypoint};
use geodesy::Position;

use super::*;

fn waypoint(name: &str) -> Waypoint {
    Waypoint {
        extras: Default::default(),
        name: name.to_owned(),
        position: Position::from_degrees(1.0, 2.0).expect("position"),
        note: String::new(),
    }
}

/// The waypoints in the copy, read as a library of its own.
fn copied(data: &Path) -> usize {
    let aside = data.join("aside");
    let _ = std::fs::remove_dir_all(&aside);
    std::fs::create_dir_all(&aside).expect("directory");
    if std::fs::copy(data.join(BACKUP), aside.join(FILE)).is_err() {
        return 0;
    }
    Library::open(&aside)
        .expect("a whole copy")
        .waypoints()
        .expect("list")
        .len()
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn each_time_that_is_due_copies_what_changed_since() {
    let data = std::env::temp_dir().join(format!("engine-copies-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    let mut library = Library::open(&data).expect("opens");
    library.add_waypoint(&waypoint("one")).expect("saved");
    let (said, problems) = mpsc::channel();
    let copies = Copies::start(data.clone(), Duration::from_millis(20), move |problem| {
        let _ = said.send(problem);
    })
    .expect("starts");
    until("the first copy", || copied(&data) == 1);
    library.add_waypoint(&waypoint("two")).expect("saved");
    until("the next copy", || copied(&data) == 2);
    drop(copies);
    assert_eq!(problems.try_iter().count(), 0);
}

#[test]
fn the_copies_are_a_day_apart() {
    assert_eq!(EVERY, Duration::from_secs(24 * 60 * 60));
}

// SPEC-0163, criterion 16: what a process that ended left of a long track is taken away.
#[test]
fn what_is_left_of_a_long_track_is_tidied() {
    let data = std::env::temp_dir().join(format!("engine-tidy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    let mut library = Library::open(&data).expect("opens");
    let point = LoggedPoint {
        position: Position::from_degrees(1.0, 2.0).expect("position"),
        time: None,
    };
    let track = Track {
        name: "cut-short-track".to_owned(),
        segments: vec![vec![point; 50_000]],
    };
    let cut = catch_unwind(AssertUnwindSafe(|| {
        library.add_track_in_steps(&track, &mut |_| panic!("cut here"))
    }));
    assert!(cut.is_err());
    drop(library);
    let named = |file: &str| {
        std::fs::read(data.join(file)).is_ok_and(|bytes| {
            bytes
                .windows(track.name.len())
                .any(|found| found == track.name.as_bytes())
        })
    };

    let (said, problems) = mpsc::channel();
    let copies = Copies::start(data.clone(), EVERY, move |problem| {
        let _ = said.send(problem);
    })
    .expect("starts");
    // Opening the library copies it as it is; the copy after tidying has no trace of the track.
    until("a copy without it", || {
        data.join(BACKUP).exists() && !named(BACKUP)
    });
    drop(copies);
    assert_eq!(problems.try_iter().count(), 0);
}
