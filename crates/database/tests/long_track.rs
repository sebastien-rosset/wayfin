//! SPEC-0163, criteria 14 to 17: a long track is added and deleted without holding other writers out,
//! and is there whole or not at all.

#![allow(clippy::expect_used, clippy::panic)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use database::library::{FILE, Library};
use engine_api::{
    Area, Id, LibraryChange, LibraryError, LibraryRead, LoggedPoint, Times, Track, TrackSummary,
};
use geodesy::Position;

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("long-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    directory
}

const WORLD: Area = Area {
    south: -90.0,
    north: 90.0,
    west: -180.0,
    east: 180.0,
};

fn point(index: usize) -> LoggedPoint {
    let step = u32::try_from(index).expect("fits");
    LoggedPoint {
        position: Position::from_degrees(
            10.0 + f64::from(step) * 1e-5,
            -40.0 + f64::from(step % 7) * 1e-4,
        )
        .expect("a position"),
        time: Some(1_798_329_600_000 + i64::from(step) * 1000),
    }
}

/// A track of `count` points in two segments.
fn long(count: usize) -> Track {
    let half = count / 2;
    Track {
        name: "Long".to_owned(),
        segments: vec![
            (0..half).map(point).collect(),
            (half..count).map(point).collect(),
        ],
    }
}

/// The id of the track that is not whole.
fn hidden(data: &Path) -> Id {
    let connection = rusqlite::Connection::open(data.join(FILE)).expect("opens");
    let text: String = connection
        .query_row("SELECT id FROM track WHERE NOT whole", [], |row| row.get(0))
        .expect("one");
    Id::parse(&text).expect("an id")
}

fn rows(data: &Path) -> (i64, i64, i64) {
    let connection = rusqlite::Connection::open(data.join(FILE)).expect("opens");
    let count = |table: &str| {
        connection
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .expect("counted")
    };
    (count("track"), count("track_point"), count("extent"))
}

fn names(tracks: &[TrackSummary]) -> Vec<&str> {
    tracks.iter().map(|track| track.name.as_str()).collect()
}

// Criteria 14 and 15: between the parts of an add, another writer logs the current track, and no
// client sees the track that is not whole yet.
#[test]
fn another_writer_logs_while_a_long_track_is_added() {
    let data = data("steps");
    let mut adding = Library::open(&data).expect("a library");
    let mut other = Library::open(&data).expect("another");
    let track = long(100_000);
    let mut steps = 0;
    let saved = adding
        .add_track_in_steps(&track, &mut |written| {
            // Parts of 20,000 points, each of whole chunks of at most 64.
            let parts = u64::try_from(steps + 1).expect("fits");
            assert!(
                (20_000 * parts..=20_064 * parts).contains(&written),
                "{written} points after {parts} parts"
            );
            other.log_point(&point(steps), false).expect("logged");
            steps += 1;
            assert_eq!(other.tracks().expect("tracks").len(), 1);
            assert_eq!(other.within(&WORLD).expect("within").tracks.len(), 1);
            let hidden = hidden(&data);
            assert_eq!(
                other.track_lines(&hidden, &WORLD, 0.0),
                Err(LibraryError::NotFound(hidden.clone()))
            );
        })
        .expect("added");
    assert!(steps >= 4, "{steps} steps");
    assert_eq!(other.track(&saved.id).expect("whole").data, track);
    let tracks = other.tracks().expect("tracks");
    assert_eq!(tracks.len(), 2);
    let added = tracks.iter().find(|t| t.id == saved.id).expect("listed");
    assert_eq!((added.points, added.current), (100_000, false));
    let lines = other.track_lines(&saved.id, &WORLD, 0.0).expect("lines");
    assert_eq!(lines.concat(), track.segments.concat());
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 14, with the writers running at once, as they do.
#[test]
fn a_writer_on_its_own_thread_is_never_refused() {
    let data = data("threads");
    let mut adding = Library::open(&data).expect("a library");
    let mut other = Library::open(&data).expect("another");
    let track = long(200_000);
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let logging = scope.spawn(|| {
            let mut logged = 0;
            while !done.load(Ordering::Acquire) {
                other.log_point(&point(logged), false).expect("logged");
                logged += 1;
                std::thread::sleep(Duration::from_millis(2));
            }
            logged
        });
        adding.add_track(&track).expect("added");
        done.store(true, Ordering::Release);
        // Held out for the whole add, it would get in a point or two.
        let logged = logging.join().expect("no panic");
        assert!(logged > 50, "{logged} points logged");
    });
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 16: an add that is cut short leaves nothing that a client sees, and what it wrote is
// taken away.
#[test]
fn an_add_that_is_cut_short_leaves_nothing() {
    let data = data("cut");
    let mut library = Library::open(&data).expect("a library");
    let mut steps = 0;
    let cut = catch_unwind(AssertUnwindSafe(|| {
        library.add_track_in_steps(&long(100_000), &mut |_| {
            steps += 1;
            assert!(steps < 3, "cut here");
        })
    }));
    assert!(cut.is_err());
    drop(library);

    let mut library = Library::open(&data).expect("a library");
    assert!(library.tracks().expect("tracks").is_empty());
    assert!(library.within(&WORLD).expect("within").tracks.is_empty());
    assert!(rows(&data).1 > 0, "it was written in parts");
    library.tidy().expect("tidied");
    assert_eq!(rows(&data), (0, 0, 0));
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 16: tidying leaves alone what another is still adding.
#[test]
fn tidying_leaves_a_track_that_is_being_added() {
    let data = data("tidy");
    let mut adding = Library::open(&data).expect("a library");
    let mut other = Library::open(&data).expect("another");
    let track = long(50_000);
    let saved = adding
        .add_track_in_steps(&track, &mut |_| other.tidy().expect("tidied"))
        .expect("added");
    assert_eq!(other.track(&saved.id).expect("whole").data, track);
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 17: a long track is taken away in parts too, and is gone from the first one.
#[test]
fn a_long_track_is_deleted_in_parts() {
    let data = data("delete");
    let mut library = Library::open(&data).expect("a library");
    let mut other = Library::open(&data).expect("another");
    let saved = library.add_track(&long(100_000)).expect("added");
    library.log_point(&point(0), false).expect("logged");
    let mut steps = 0;
    library
        .delete_in_steps(&saved.id, &mut |removed| {
            let parts = u64::try_from(steps + 1).expect("fits");
            assert_eq!(removed, 20_000 * parts);
            other.log_point(&point(steps), false).expect("logged");
            steps += 1;
            assert_eq!(names(&other.tracks().expect("tracks")).len(), 1);
            assert_eq!(other.within(&WORLD).expect("within").tracks.len(), 1);
            assert_eq!(
                other.track_lines(&saved.id, &WORLD, 0.0),
                Err(LibraryError::NotFound(saved.id.clone()))
            );
            assert_eq!(
                other.track(&saved.id),
                Err(LibraryError::NotFound(saved.id.clone()))
            );
            assert_eq!(
                other.export(std::slice::from_ref(&saved.id), Times::default()),
                Err(LibraryError::NotFound(saved.id.clone()))
            );
            assert_eq!(
                other.rename_track(&saved.id, 1, "Again"),
                Err(LibraryError::NotFound(saved.id.clone()))
            );
            assert_eq!(
                other.delete(&saved.id),
                Err(LibraryError::NotFound(saved.id.clone()))
            );
        })
        .expect("deleted");
    assert!(steps >= 4, "{steps} steps");
    let (tracks, points, _) = rows(&data);
    assert_eq!(
        (tracks, points),
        (1, i64::try_from(steps + 1).expect("fits"))
    );
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 16: the same of a delete.
#[test]
fn a_delete_that_is_cut_short_is_finished_later() {
    let data = data("cut-delete");
    let mut library = Library::open(&data).expect("a library");
    let saved = library.add_track(&long(100_000)).expect("added");
    let cut = catch_unwind(AssertUnwindSafe(|| {
        library.delete_in_steps(&saved.id, &mut |_| panic!("cut here"))
    }));
    assert!(cut.is_err());
    drop(library);

    let mut library = Library::open(&data).expect("a library");
    assert!(library.tracks().expect("tracks").is_empty());
    assert!(rows(&data).1 > 0, "some is left");
    // Told to stop, it leaves the rest for another time.
    let mut asked = 0;
    library
        .tidy_while(&mut || {
            asked += 1;
            asked < 2
        })
        .expect("tidied");
    assert!(rows(&data).1 > 0, "some is left");
    library.tidy().expect("tidied");
    assert_eq!(rows(&data), (0, 0, 0));
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 15: a delete that cannot go on has still deleted the track.
#[test]
fn a_track_is_deleted_once_it_is_hidden() {
    let data = data("busy");
    let mut library = Library::open(&data).expect("a library");
    let saved = library.add_track(&long(100_000)).expect("added");
    let holder = rusqlite::Connection::open(data.join(FILE)).expect("opens");
    library
        .delete_in_steps(&saved.id, &mut |_| {
            holder.execute_batch("BEGIN IMMEDIATE").expect("held");
        })
        .expect("deleted");
    holder.execute_batch("ROLLBACK").expect("let go");
    assert!(library.tracks().expect("tracks").is_empty());
    assert!(rows(&data).1 > 0, "some is left");
    library.tidy().expect("tidied");
    assert_eq!(rows(&data), (0, 0, 0));
    let _ = std::fs::remove_dir_all(data);
}

// Criteria 14 and 17: many short segments, each with a box of its own, take no more parts than
// their points do.
#[test]
fn a_track_of_short_segments_is_deleted_in_few_parts() {
    let data = data("short");
    let mut library = Library::open(&data).expect("a library");
    let track = Track {
        name: "Gaps".to_owned(),
        segments: (0..50_000).map(|i| vec![point(i)]).collect(),
    };
    let saved = library.add_track(&track).expect("added");
    let mut steps = 0;
    library
        .delete_in_steps(&saved.id, &mut |_| steps += 1)
        .expect("deleted");
    assert_eq!(steps, 2);
    assert_eq!(rows(&data), (0, 0, 0));
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 18: what a point takes on the disk.
#[test]
fn a_saved_point_takes_little_room() {
    let data = data("size");
    let mut library = Library::open(&data).expect("a library");
    library.add_track(&long(200_000)).expect("added");
    drop(library);
    let bytes = std::fs::metadata(data.join(FILE)).expect("a file").len();
    assert!(bytes < 200_000 * 60, "{bytes} bytes for 200000 points");
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 14 at the limit of SPEC-0163. Too slow for a build without optimisation: run it with
// `cargo test --release -p database --test long_track -- --ignored`.
#[test]
#[ignore = "5,000,000 points; run in release"]
fn a_track_of_the_largest_size_is_added_while_the_current_one_is_logged() {
    let data = data("largest");
    let mut adding = Library::open(&data).expect("a library");
    let mut other = Library::open(&data).expect("another");
    let track = long(route::library::MAX_TRACK_POINTS);
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let logging = scope.spawn(|| {
            let (mut logged, mut longest) = (0, Duration::ZERO);
            while !done.load(Ordering::Acquire) {
                let started = std::time::Instant::now();
                other.log_point(&point(logged), false).expect("logged");
                longest = longest.max(started.elapsed());
                logged += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            (logged, longest)
        });
        let started = std::time::Instant::now();
        let saved = adding.add_track(&track).expect("added");
        println!("added in {:?}", started.elapsed());
        done.store(true, Ordering::Release);
        let (logged, longest) = logging.join().expect("no panic");
        println!("{logged} points logged, the longest wait {longest:?}");
        let started = std::time::Instant::now();
        adding.delete(&saved.id).expect("deleted");
        println!("deleted in {:?}", started.elapsed());
    });
    let _ = std::fs::remove_dir_all(data);
}
