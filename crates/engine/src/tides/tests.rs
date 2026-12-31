//! SPEC-0256: stations fetched from a local server with NOAA's own answers.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use engine_api::{Area, TideChange, TideError, TideKind, TideRead, utc_millis};

use super::{Source, Tides};
use crate::forecast::testing::{Answer, Asked, serve_at};

fn directory() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "tides-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a directory");
    path
}

fn noaa(path: &str) -> Option<&'static str> {
    Some(match path {
        "/stations.json?type=harcon&units=metric" => include_str!("testdata/tide-stations.json"),
        "/stations.json?type=currentpredictions&units=metric" => {
            include_str!("testdata/current-stations.json")
        }
        "/stations/9447130/harcon.json?units=metric" => {
            include_str!("testdata/9447130-harcon.json")
        }
        "/stations/9447130/datums.json?units=metric" => {
            include_str!("testdata/9447130-datums.json")
        }
        "/stations/PUG1515/harcon.json?units=metric&bin=15" => {
            include_str!("testdata/PUG1515-harcon.json")
        }
        _ => return None,
    })
}

/// The store of a new directory, fetching from a server that answers as `answer` says.
fn served(
    answer: impl Fn(&str) -> Option<&'static str> + Send + 'static,
) -> (Tides, Asked, PathBuf) {
    let (address, asked) = serve_at(move |path, _| match answer(path) {
        Some(body) => Answer::Body(200, body.as_bytes().to_vec()),
        None => Answer::Body(404, Vec::new()),
    });
    let data = directory();
    let mut tides = Tides::open(&data).expect("a store");
    tides.source = Source {
        address,
        https_only: false,
        pause: Duration::ZERO,
    };
    (tides, asked, data)
}

/// Seattle and its waters.
const SEATTLE: Area = Area {
    south: 47.0,
    north: 48.0,
    west: -123.0,
    east: -122.0,
};

// SPEC-0256, criteria 1, 2 and 3
#[test]
fn stations_of_an_area_are_fetched_and_predicted() {
    let (mut tides, asked, data) = served(noaa);
    let mut told = Vec::new();
    let done = tides
        .download(SEATTLE, &mut |done, total| {
            told.push((done, total));
            true
        })
        .expect("fetched");
    assert_eq!((done.stations, done.stopped), (2, false), "{done:?}");
    assert!(done.failed.is_empty(), "{done:?}");
    assert_eq!(told.last(), Some(&(2, 2)));
    // Two lists, then the two stations inside: the current once, at its shallowest depth.
    assert_eq!(asked.lock().expect("log").len(), 5);
    drop(tides);

    let tides = Tides::open(&data).expect("opened again");
    let stations = tides.stations(SEATTLE).expect("read");
    let ids: Vec<_> = stations.iter().map(|station| station.id.as_str()).collect();
    assert_eq!(ids, ["9447130", "PUG1515"]);
    assert_eq!(stations[0].kind, TideKind::Height);
    let TideKind::Stream { flood, depth } = stations[1].kind else {
        panic!("a current station");
    };
    assert!((flood.to_degrees() - 211.1).abs() < 1e-9, "{flood}");
    assert_eq!(depth, Some(4.88));
    // Across the 180° meridian, the long way round, both are still inside.
    let around = Area {
        west: -122.2,
        east: -122.3,
        ..SEATTLE
    };
    assert_eq!(tides.stations(around).expect("read").len(), 2);

    // NOAA's own predictions for this hour: 2.412 m.
    let time = utc_millis("2026-03-01T00:00:00Z").expect("a time");
    let height = tides.predict("9447130", &[time]).expect("predicted");
    assert!((height.values[0] - 2.412).abs() < 0.03, "{height:?}");
    let stream = tides.predict("PUG1515", &[time]).expect("predicted");
    assert!(stream.values[0].abs() < 2.0, "{stream:?}");
}

// SPEC-0256, criterion 4
#[test]
fn a_station_that_cannot_be_used_is_named_and_the_others_are_kept() {
    let (mut tides, _, _) = served(|path| {
        if path.ends_with("datums.json?units=metric") {
            Some(r#"{"units":"feet","datums":[]}"#)
        } else {
            noaa(path)
        }
    });
    let done = tides.download(SEATTLE, &mut |_, _| true).expect("fetched");
    assert_eq!(done.stations, 1);
    assert_eq!(done.failed.len(), 1, "{done:?}");
    assert_eq!(done.failed[0].0, "9447130");
    assert!(done.failed[0].1.contains("feet"), "{done:?}");
    assert_eq!(tides.stations(SEATTLE).expect("read").len(), 1);
}

// SPEC-0256, criteria 3 and 5
#[test]
fn what_cannot_be_asked_is_refused() {
    let (mut tides, asked, _) = served(noaa);
    for area in [
        Area {
            south: 48.0,
            north: 47.0,
            ..SEATTLE
        },
        Area {
            west: f64::NAN,
            ..SEATTLE
        },
    ] {
        let refused = tides.download(area, &mut |_, _| true);
        assert!(
            matches!(refused, Err(TideError::BadRequest(_))),
            "{refused:?}"
        );
    }
    assert!(asked.lock().expect("log").is_empty());
    assert_eq!(
        tides.predict("9447130", &[0]),
        Err(TideError::NotFound("9447130".to_owned()))
    );
    let many = vec![0; 100_001];
    assert!(matches!(
        tides.predict("9447130", &many),
        Err(TideError::BadRequest(_))
    ));
}

// SPEC-0256, criterion 6
#[test]
fn a_download_can_be_stopped() {
    let (mut tides, _, _) = served(noaa);
    let done = tides
        .download(SEATTLE, &mut |done, _| done < 1)
        .expect("fetched");
    assert_eq!((done.stations, done.stopped), (1, true), "{done:?}");
    assert_eq!(tides.stations(SEATTLE).expect("read").len(), 1);
}
