//! SPEC-0166: tracks in the library.

#![allow(clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use database::library::Library;
use engine_api::{
    Id, LibraryChange, LibraryError, LibraryRead, LoggedPoint, Times, Track, Waypoint, When,
};
use geodesy::Position;

/// 2026-12-27 00:00:00 UTC.
const NOW: i64 = 1_798_329_600_000;

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("track-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    directory
}

fn point(latitude: f64, seconds: i64) -> LoggedPoint {
    LoggedPoint {
        position: Position::from_degrees(latitude, -4.0).expect("a position"),
        time: Some(NOW + seconds * 1000),
    }
}

// Criteria 3, 5, 6 and 7.
#[test]
fn the_current_track_grows_is_finished_and_is_there_again() {
    let data = data("grows");
    let mut library = Library::open(&data).expect("a library");
    assert!(library.tracks().expect("tracks").is_empty());
    library.log_point(&point(48.0, 0), true).expect("saved");
    library.log_point(&point(48.1, 30), false).expect("saved");
    library.log_point(&point(48.2, 600), true).expect("saved");
    drop(library);

    let mut library = Library::open(&data).expect("a library");
    let [first] = &library.tracks().expect("tracks")[..] else {
        panic!("one track");
    };
    assert_eq!(first.name, "Track 2026-12-27");
    assert_eq!((first.points, first.current), (3, true));
    assert_eq!((first.from, first.to), (Some(NOW), Some(NOW + 600_000)));
    let id = first.id.clone();
    let saved = library.track(&id).expect("the track");
    assert_eq!(
        saved.data.segments,
        [
            vec![point(48.0, 0), point(48.1, 30)],
            vec![point(48.2, 600)]
        ]
    );

    library.finish_track().expect("finished");
    library.log_point(&point(48.3, 700), false).expect("saved");
    let tracks = library.tracks().expect("tracks");
    assert_eq!(
        tracks
            .iter()
            .map(|t| (t.points, t.current))
            .collect::<Vec<_>>(),
        [(3, false), (1, true)]
    );
    library.delete(&tracks[1].id).expect("deleted");
    library.log_point(&point(48.4, 800), false).expect("saved");
    let tracks = library.tracks().expect("tracks");
    assert_eq!(tracks.len(), 2);
    assert_eq!((tracks[1].points, tracks[1].current), (1, true));
    let _ = std::fs::remove_dir_all(data);
}

// Criteria 8 and 9.
#[test]
fn a_track_is_added_renamed_exported_and_deleted() {
    let data = data("changes");
    let mut library = Library::open(&data).expect("a library");
    let mut untimed = point(49.0, 0);
    untimed.time = None;
    let track = Track {
        name: "To the island".to_owned(),
        segments: vec![vec![point(48.0, 0), point(48.1, 30)], vec![untimed]],
    };
    let saved = library.add_track(&track).expect("added");
    assert_eq!(library.track(&saved.id).expect("the track").data, track);
    assert!(!library.tracks().expect("tracks")[0].current);

    assert_eq!(library.rename_track(&saved.id, 1, "Home"), Ok(2));
    assert_eq!(
        library.rename_track(&saved.id, 1, "Away"),
        Err(LibraryError::Changed { revision: 2 })
    );
    for name in [String::new(), "x".repeat(201)] {
        assert!(matches!(
            library.rename_track(&saved.id, 2, &name),
            Err(LibraryError::Invalid(_))
        ));
        let bad = Track {
            name,
            ..track.clone()
        };
        assert!(matches!(
            library.add_track(&bad),
            Err(LibraryError::Invalid(_))
        ));
    }
    for segments in [Vec::new(), vec![Vec::new()]] {
        let empty = Track {
            segments,
            ..track.clone()
        };
        assert!(matches!(
            library.add_track(&empty),
            Err(LibraryError::Invalid(_))
        ));
    }

    let gpx = library
        .export(
            std::slice::from_ref(&saved.id),
            engine_api::Times::default(),
        )
        .expect("GPX");
    assert!(gpx.contains("<trk><name>Home</name>"), "{gpx}");
    assert_eq!(gpx.matches("<trkseg>").count(), 2, "{gpx}");
    assert_eq!(gpx.matches("<trkpt").count(), 3, "{gpx}");
    assert_eq!(gpx.matches("<time>2026-12-27T00:00:30").count(), 1, "{gpx}");
    // Everything is waypoints and routes; a track is asked for.
    library
        .add_waypoint(&Waypoint {
            extras: Default::default(),
            name: "Buoy".to_owned(),
            position: point(48.0, 0).position,
            note: String::new(),
        })
        .expect("a waypoint");
    let all = library
        .export(&[], engine_api::Times::default())
        .expect("GPX");
    assert!(all.contains("<wpt") && !all.contains("<trk"), "{all}");

    library.delete(&saved.id).expect("deleted");
    assert!(library.tracks().expect("tracks").is_empty());
    let gone = Id::parse(saved.id.as_str()).expect("an id");
    assert_eq!(
        library.track(&gone),
        Err(LibraryError::NotFound(gone.clone()))
    );
    let _ = std::fs::remove_dir_all(data);
}

// SPEC-0167, criterion 10: only the points the boat added, and only those of the rows given.
#[test]
fn re_dating_moves_the_rows_given_of_what_the_boat_made() {
    let data = data("retime");
    let mut library = Library::open(&data).expect("a library");
    let added = library
        .add_track(&Track {
            name: "Imported".to_owned(),
            segments: vec![vec![point(48.0, 0)]],
        })
        .expect("added");
    let first = library.log_point(&point(48.0, 0), true).expect("saved");
    let last = library.log_point(&point(48.1, 30), false).expect("saved");
    library.log_point(&point(48.2, 60), false).expect("saved");
    library.retime_points(1, last, 1000).expect("moved");
    assert!(first > 1, "the added point has a row before these");
    assert_eq!(
        library.track(&added.id).expect("kept").data.segments,
        [vec![point(48.0, 0)]]
    );
    let made = library.tracks().expect("tracks");
    let made = made.iter().find(|t| t.current).expect("the current one");
    assert_eq!(
        library.track(&made.id).expect("made").data.segments,
        [vec![point(48.0, 1), point(48.1, 31), point(48.2, 60)]]
    );
    let _ = std::fs::remove_dir_all(data);
}

// SPEC-0167, criterion 14: only the points in the times, and no segment without one.
#[test]
fn a_part_of_a_track_is_exported() {
    let data = data("part");
    let mut library = Library::open(&data).expect("a library");
    let saved = library
        .add_track(&Track {
            name: "Home".to_owned(),
            segments: vec![vec![point(48.0, 0)], vec![point(48.1, 30), point(48.2, 60)]],
        })
        .expect("added");
    let times = engine_api::Times {
        from: Some(When::Utc(NOW + 30_000)),
        to: Some(When::Utc(NOW + 30_000)),
    };
    let gpx = library
        .export(std::slice::from_ref(&saved.id), times)
        .expect("GPX");
    assert_eq!(gpx.matches("<trkseg>").count(), 1, "{gpx}");
    assert_eq!(gpx.matches("<trkpt").count(), 1, "{gpx}");
    assert!(gpx.contains("lat=\"48.1"), "{gpx}");
    let _ = std::fs::remove_dir_all(data);
}

#[test]
fn the_tracks_of_a_file_are_imported_once() {
    // SPEC-0103, criteria 18 to 20.
    let mut from = Library::open(&data("tracks-from")).expect("open");
    let long = Track {
        name: "Passage".to_owned(),
        segments: vec![
            (0..25_000)
                .map(|i| LoggedPoint {
                    position: geodesy::Position::from_degrees(1.0, f64::from(i) * 1e-4)
                        .expect("position"),
                    time: Some(i64::from(i) * 1000),
                })
                .collect(),
        ],
    };
    let saved = from.add_track(&long).expect("track");
    let file = from
        .export(std::slice::from_ref(&saved.id), Times::default())
        .expect("export");

    let mut to = Library::open(&data("tracks-to")).expect("open");
    let report = to.import(file.as_bytes()).expect("import");
    assert_eq!((report.tracks, report.present), (1, 0));
    assert_eq!(to.track(&saved.id).expect("same id").data, long);
    assert!(!to.tracks().expect("tracks")[0].current);
    let again = to.import(file.as_bytes()).expect("import");
    assert_eq!((again.tracks, again.present), (0, 1));

    // Another content under the same id is added beside it.
    let mut other = Library::open(&data("tracks-other")).expect("open");
    other.import(file.as_bytes()).expect("import");
    let text = other
        .export(std::slice::from_ref(&saved.id), Times::default())
        .expect("export");
    let shorter = text
        .replacen("<trkpt", "<skipped", 1)
        .replacen("</trkpt>", "</skipped>", 1);
    let report = to.import(shorter.as_bytes()).expect("import");
    assert_eq!((report.tracks, report.renumbered.len()), (1, 1));
    assert_eq!(to.tracks().expect("tracks").len(), 2);

    // Without an id, the same name and points are the same track.
    let plain = r#"<gpx><trk><name>n</name><trkseg><trkpt lat="1" lon="2"/></trkseg></trk></gpx>"#;
    assert_eq!(to.import(plain.as_bytes()).expect("import").tracks, 1);
    assert_eq!(to.import(plain.as_bytes()).expect("import").present, 1);
    let renamed = plain.replace("<name>n</name>", "<name>m</name>");
    assert_eq!(to.import(renamed.as_bytes()).expect("import").tracks, 1);
}
