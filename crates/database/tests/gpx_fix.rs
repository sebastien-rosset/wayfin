//! SPEC-0179, criteria 4, 5, 7, 8, 10 and 11: an exported track says how good its positions were.

#![allow(clippy::expect_used)]

use std::path::PathBuf;

use database::library::Library;
use database::values::{FILE, ValuesStore};
use engine_api::{
    Id, LibraryChange, LibraryRead, LoggedPoint, Measured, Path, SourceId, Times, Track, Value,
    When,
};
use geodesy::Position;

/// 2026-12-27 00:00:00 UTC.
const NOW: i64 = 1_798_329_600_000;

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("gpx-fix-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    directory
}

fn point(seconds: i64) -> LoggedPoint {
    LoggedPoint {
        position: Position::from_degrees(48.0, -4.0).expect("a position"),
        time: Some(NOW + seconds * 1000),
    }
}

fn satellites(count: f64, selected: bool, source: &str) -> Measured {
    Measured {
        path: Path::new("navigation.gnss.satellites").expect("a path"),
        source: SourceId::new(source),
        value: Value::Number(count),
        selected,
    }
}

/// A boat's track of points at 0, 30 and 60 s, with values at 0 and 60 s only and between them.
fn recorded(data: &std::path::Path) -> Id {
    let mut library = Library::open(data).expect("a library");
    library.log_point(&point(0), true).expect("saved");
    library.log_point(&point(30), false).expect("saved");
    library.log_point(&point(60), false).expect("saved");
    let mut values = ValuesStore::open(data).expect("values");
    values
        .add(
            NOW,
            &[
                satellites(5.0, false, "gps2"),
                satellites(9.0, true, "gps1"),
            ],
        )
        .expect("added");
    values
        .add(NOW + 45_000, &[satellites(4.0, true, "gps1")])
        .expect("added");
    values
        .add(NOW + 60_000, &[satellites(11.0, true, "gps1")])
        .expect("added");
    library.tracks().expect("tracks")[0].id.clone()
}

fn export(data: &std::path::Path, id: &Id, times: Times) -> String {
    let library = Library::open(data).expect("a library");
    library
        .export(
            std::slice::from_ref(id),
            times
                .try_map(|_, at| Ok::<_, ()>(When::Utc(at)))
                .expect("times"),
        )
        .expect("exported")
}

/// The satellites of each track point, in order.
fn counts(text: &str) -> Vec<Option<String>> {
    text.split("<trkpt ")
        .skip(1)
        .map(|part| {
            let part = part.split("</trkpt>").next().unwrap_or_default();
            let after = part.split_once("<sat>")?.1;
            Some(after.split_once("</sat>")?.0.to_owned())
        })
        .collect()
}

#[test]
fn each_point_has_the_values_of_its_own_moment() {
    let data = data("own");
    let id = recorded(&data);
    let text = export(&data, &id, Times::default());
    assert_eq!(
        counts(&text),
        [Some("9".to_owned()), None, Some("11".to_owned())]
    );
    let part = Times {
        from: Some(NOW + 30_000),
        to: None,
    };
    let text = export(&data, &id, part);
    assert_eq!(counts(&text), [None, Some("11".to_owned())]);
    let _ = std::fs::remove_dir_all(data);
}

#[test]
fn a_track_that_the_boat_did_not_make_gets_nothing() {
    let data = data("added");
    let _ = recorded(&data);
    let mut library = Library::open(&data).expect("a library");
    let added = library
        .add_track(&Track {
            name: "another's".to_owned(),
            segments: vec![vec![point(0), point(60)]],
        })
        .expect("added");
    let text = export(&data, &added.id, Times::default());
    assert_eq!(counts(&text), [None, None]);
    let _ = std::fs::remove_dir_all(data);
}

#[test]
fn without_values_or_with_a_broken_file_the_track_is_still_exported() {
    let data = data("broken");
    let id = recorded(&data);
    for name in [
        FILE.to_owned(),
        format!("{FILE}-wal"),
        format!("{FILE}-shm"),
    ] {
        let _ = std::fs::remove_file(data.join(name));
    }
    let text = export(&data, &id, Times::default());
    assert_eq!(counts(&text), [None, None, None]);
    assert!(!data.join(FILE).exists(), "an export makes no values file");
    std::fs::write(
        data.join(FILE),
        b"not a database, and long enough to be read as one",
    )
    .expect("written");
    let text = export(&data, &id, Times::default());
    assert_eq!(counts(&text), [None, None, None]);
    assert!(
        text.contains("<time>2026-12-27T00:01:00.000Z</time>"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(data);
}

// Criterion 10: whatever keeps the file from being read, here a directory in its place.
#[test]
fn a_values_file_that_cannot_be_opened_does_not_stop_the_export() {
    let data = data("unopened");
    let id = recorded(&data);
    for name in [
        FILE.to_owned(),
        format!("{FILE}-wal"),
        format!("{FILE}-shm"),
    ] {
        let _ = std::fs::remove_file(data.join(name));
    }
    std::fs::create_dir(data.join(FILE)).expect("a directory");
    let text = export(&data, &id, Times::default());
    assert_eq!(counts(&text), [None, None, None]);
    let _ = std::fs::remove_dir_all(data);
}

// Criteria 4 and 5: every element from the values file, and nothing for a point with no time.
#[test]
fn every_element_comes_from_the_values_file() {
    let data = data("every");
    let mut library = Library::open(&data).expect("a library");
    library.log_point(&point(0), true).expect("saved");
    let mut untimed = point(30);
    untimed.time = None;
    library.log_point(&untimed, false).expect("saved");
    let measured = |path: &str, value: Value| Measured {
        path: Path::new(path).expect("a path"),
        source: SourceId::new("gps1"),
        value,
        selected: true,
    };
    let number = |path, value| measured(path, Value::Number(value));
    let code = |path, word: &'static str| measured(path, Value::Code(word.into()));
    ValuesStore::open(&data)
        .expect("values")
        .add(
            NOW,
            &[
                number("navigation.gnss.antennaAltitude", 12.5),
                number("navigation.magneticVariation", 0.1),
                number("navigation.gnss.geoidalSeparation", -20.0),
                code("navigation.gnss.methodQuality", "GNSS Fix"),
                code("navigation.gnss.fixDimension", "3D"),
                number("navigation.gnss.satellites", 9.0),
                number("navigation.gnss.horizontalDilution", 0.8),
                number("navigation.gnss.verticalDilution", 1.1),
                number("navigation.gnss.positionDilution", 1.4),
                number("navigation.gnss.differentialAge", 2.5),
                number("navigation.gnss.differentialReference", 120.0),
            ],
        )
        .expect("added");
    let id = library.tracks().expect("tracks")[0].id.clone();
    let text = export(&data, &id, Times::default());
    let points: Vec<&str> = text.split("<trkpt ").skip(1).collect();
    for name in [
        "ele",
        "magvar",
        "geoidheight",
        "fix",
        "sat",
        "hdop",
        "vdop",
        "pdop",
        "ageofdgpsdata",
        "dgpsid",
    ] {
        assert!(points[0].contains(&format!("<{name}>")), "{name}: {text}");
        assert!(!points[1].contains(&format!("<{name}>")), "{name}: {text}");
    }
    let _ = std::fs::remove_dir_all(data);
}
