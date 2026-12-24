//! SPEC-0103, criterion 13: the copy is made again and again while an engine runs.

#![allow(clippy::expect_used)]

use std::sync::mpsc;
use std::time::Instant;

use engine_api::{LibraryChange, LibraryRead, Waypoint};
use geodesy::Position;

use super::*;

fn waypoint(name: &str) -> Waypoint {
    Waypoint {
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
