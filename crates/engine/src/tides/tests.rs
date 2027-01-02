//! SPEC-0256: stations fetched from a local server with NOAA's own answers.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use engine_api::{
    Area, TideChange, TideError, TideEventKind, TideKind, TideRead, TideRemoval, TideSource, When,
    utc_millis,
};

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

fn noaa(path: &str) -> Option<String> {
    let body = match path {
        "/stations.json?type=harcon&units=metric" => include_str!("testdata/tide-stations.json"),
        "/stations.json?type=currentpredictions&units=metric" => {
            include_str!("testdata/current-stations.json")
        }
        "/stations.json?type=tidepredictions&units=metric" => r#"{"stations":[]}"#,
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
    };
    Some(body.to_owned())
}

/// The store of a new directory, fetching from a server that answers as `answer` says.
fn served(answer: impl Fn(&str) -> Option<String> + Send + 'static) -> (Tides, Asked, PathBuf) {
    serving(move |path| match answer(path) {
        Some(body) => Answer::Body(200, body.into_bytes()),
        None => Answer::Body(404, Vec::new()),
    })
}

fn serving(answer: impl Fn(&str) -> Answer + Send + 'static) -> (Tides, Asked, PathBuf) {
    let (address, asked) = serve_at(move |path, _| answer(path));
    let data = directory();
    let mut tides = Tides::open(&data).expect("a store");
    tides.source = Source {
        address: address.clone(),
        registry: address,
        https_only: false,
        pause: Duration::ZERO,
        retry: Duration::ZERO,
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

// SPEC-0256, criteria 1, 2 and 3; SPEC-0283, criterion 8
#[test]
fn stations_of_an_area_are_fetched_and_predicted() {
    let (mut tides, asked, data) = served(noaa);
    let mut told = Vec::new();
    let done = tides
        .download(SEATTLE, TideSource::Noaa, &mut |done, total| {
            told.push((done, total));
            true
        })
        .expect("fetched");
    assert_eq!((done.stations, done.stopped), (2, false), "{done:?}");
    assert!(done.failed.is_empty(), "{done:?}");
    assert_eq!(told.last(), Some(&(2, 2)));
    // Three lists, then the two stations inside: the current once, at its shallowest depth.
    assert_eq!(asked.lock().expect("log").len(), 6);
    drop(tides);

    let tides = Tides::open(&data).expect("opened again");
    let stations = tides.stations(SEATTLE).expect("read");
    let ids: Vec<_> = stations.iter().map(|station| station.id.as_str()).collect();
    assert_eq!(ids, ["9447130", "PUG1515"]);
    assert_eq!(stations[0].kind, TideKind::Height);
    // Seattle's mean high water above MLLW, and none for a current.
    let heights = database::tides::Tides::open(&data)
        .expect("the store")
        .heights()
        .expect("read");
    assert_eq!(heights.len(), 1);
    assert!(
        heights[0]
            .high_water
            .is_some_and(|high| (2.8..3.5).contains(&high))
    );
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
    let height = tides
        .predict("9447130", &[When::Utc(time)])
        .expect("predicted");
    assert!((height.values[0] - 2.412).abs() < 0.03, "{height:?}");
    // And for the current: 14.5 cm/s of ebb.
    let stream = tides
        .predict("PUG1515", &[When::Utc(time)])
        .expect("predicted");
    assert!((stream.values[0] + 0.145).abs() < 0.05, "{stream:?}");
    assert_eq!(height.station.name, "Seattle");
    assert!((height.station.position.latitude_degrees() - 47.602_639).abs() < 1e-3);
}

// SPEC-0256, criterion 4
#[test]
fn a_station_that_cannot_be_used_is_named_and_the_others_are_kept() {
    let (mut tides, _, _) = served(|path| {
        if path.ends_with("datums.json?units=metric") {
            Some(r#"{"units":"feet","datums":[]}"#.to_owned())
        } else {
            noaa(path)
        }
    });
    let done = tides
        .download(SEATTLE, TideSource::Noaa, &mut |_, _| true)
        .expect("fetched");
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
        let refused = tides.download(area, TideSource::Noaa, &mut |_, _| true);
        assert!(
            matches!(refused, Err(TideError::BadRequest(_))),
            "{refused:?}"
        );
    }
    assert!(asked.lock().expect("log").is_empty());
    assert_eq!(
        tides.predict("9447130", &[When::Utc(0)]),
        Err(TideError::NotFound("9447130".to_owned()))
    );
    let many = vec![When::Utc(0); 100_001];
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
        .download(SEATTLE, TideSource::Noaa, &mut |done, _| done < 1)
        .expect("fetched");
    assert_eq!((done.stations, done.stopped), (1, true), "{done:?}");
    assert_eq!(tides.stations(SEATTLE).expect("read").len(), 1);
}

// SPEC-0256, criteria 1 and 4
#[test]
fn a_second_download_replaces_what_it_can_and_keeps_the_rest() {
    let asked_again = std::sync::Arc::new(AtomicUsize::new(0));
    let round = std::sync::Arc::clone(&asked_again);
    let (mut tides, _, _) = served(move |path| {
        let second = round.load(Ordering::Relaxed) > 0;
        let answer = noaa(path)?;
        Some(match path {
            "/stations/9447130/harcon.json?units=metric" if second => {
                answer.replace("\"M2\"", "\"M7\"")
            }
            "/stations.json?type=currentpredictions&units=metric" if second => {
                answer.replace("West Point", "Point West")
            }
            _ => answer,
        })
    });
    tides
        .download(SEATTLE, TideSource::Noaa, &mut |_, _| true)
        .expect("fetched");
    let before = tides
        .predict("9447130", &[When::Utc(0)])
        .expect("predicted");
    asked_again.store(1, Ordering::Relaxed);
    let done = tides
        .download(SEATTLE, TideSource::Noaa, &mut |_, _| true)
        .expect("fetched");
    assert_eq!(done.stations, 1);
    assert!(done.failed[0].1.contains("M7"), "{done:?}");
    assert_eq!(
        tides.predict("9447130", &[When::Utc(0)]).expect("kept"),
        before
    );
    let current = tides
        .predict("PUG1515", &[When::Utc(0)])
        .expect("predicted");
    assert!(current.station.name.starts_with("Point West"));
}

// SPEC-0256, criteria 4 and 6
#[test]
fn a_busy_server_is_asked_again_and_a_silent_one_is_given_up() {
    let tries = AtomicUsize::new(0);
    let (mut tides, asked, _) = serving(move |path| {
        if tries.fetch_add(1, Ordering::Relaxed) == 0 {
            return Answer::Body(503, Vec::new());
        }
        match noaa(path) {
            Some(body) => Answer::Body(200, body.into_bytes()),
            None => Answer::Nothing,
        }
    });
    let done = tides
        .download(SEATTLE, TideSource::Noaa, &mut |_, _| true)
        .expect("fetched");
    assert_eq!((done.stations, done.unanswered), (2, false), "{done:?}");
    assert_eq!(asked.lock().expect("log").len(), 7);

    // Five stations, and nothing answers about any of them.
    let (mut tides, asked, _) = serving(|path| {
        if path.contains("type=harcon") {
            let station = |n: u8| {
                format!(r#"{{"id":"{n}","name":"a","lat":47.5,"lng":-122.5,"tidal":true}}"#)
            };
            let all: Vec<_> = (1..=5).map(station).collect();
            Answer::Body(
                200,
                format!(r#"{{"stations":[{}]}}"#, all.join(",")).into_bytes(),
            )
        } else if path.contains("stations.json") {
            Answer::Body(200, br#"{"stations":[]}"#.to_vec())
        } else {
            Answer::Nothing
        }
    });
    let done = tides
        .download(SEATTLE, TideSource::Noaa, &mut |_, _| true)
        .expect("fetched");
    assert!(done.unanswered && done.failed.len() == 3, "{done:?}");
    // Three lists, and three tries for each of three stations.
    assert_eq!(asked.lock().expect("log").len(), 12);
}

// SPEC-0256, criteria 5 and 6
#[test]
fn too_many_stations_are_refused_and_the_lists_can_be_stopped() {
    let (mut tides, asked, _) = served(|path| {
        let station =
            |n: u16| format!(r#"{{"id":"{n}","name":"a","lat":47.5,"lng":-122.5,"tidal":true}}"#);
        let all: Vec<_> = (0..501).map(station).collect();
        Some(if path.contains("type=harcon") {
            format!(r#"{{"stations":[{}]}}"#, all.join(","))
        } else {
            r#"{"stations":[]}"#.to_owned()
        })
    });
    let refused = tides.download(SEATTLE, TideSource::Noaa, &mut |_, _| true);
    assert!(
        matches!(refused, Err(TideError::BadRequest(_))),
        "{refused:?}"
    );
    assert_eq!(asked.lock().expect("log").len(), 3);
    let done = tides
        .download(SEATTLE, TideSource::Noaa, &mut |_, _| false)
        .expect("stopped");
    assert!(done.stopped, "{done:?}");
    assert_eq!(asked.lock().expect("log").len(), 3);
}

const DATABASE: &[u8] = include_bytes!("testdata/stations.tcdb");

/// Seattle and Newlyn.
const NORTH: Area = Area {
    south: 40.0,
    north: 60.0,
    west: -130.0,
    east: 0.0,
};

// SPEC-0257, criteria 1, 2 and 3; SPEC-0283, criterion 8
#[test]
fn stations_of_an_open_waters_file_are_kept_and_predicted() {
    let (mut tides, asked, data) = served(noaa);
    let done = tides.import(DATABASE, NORTH).expect("read");
    assert_eq!((done.stations, done.failed.len()), (2, 1), "{done:?}");
    assert_eq!(done.failed[0].0, "ticon/uncredited");
    // Every constituent of the two is kept, those beyond the 37 with their lines.
    let read = super::openwaters::stations(DATABASE, |_| true).expect("read");
    let seattle = read
        .iter()
        .flatten()
        .find(|kept| kept.station.id == "ticon/seattle")
        .expect("Seattle");
    assert_eq!(seattle.constituents.len(), 50);
    let lined = |name: &str| {
        let term = seattle.constituents.iter().find(|term| term.name == name);
        term.expect(name).line.clone()
    };
    assert_eq!(lined("M2"), None);
    assert_eq!(lined("LAM2"), None);
    assert_eq!(
        lined("MA2").expect("a line").doodson,
        [2, 0, -1, 0, 0, 0, 0]
    );
    assert_eq!(
        lined("MSQM").expect("a line").members,
        [("M2".to_owned(), -1.0)]
    );
    assert!(asked.lock().expect("log").is_empty());
    drop(tides);

    let tides = Tides::open(&data).expect("opened again");
    let stations = tides.stations(NORTH).expect("read");
    let ids: Vec<_> = stations.iter().map(|station| station.id.as_str()).collect();
    assert_eq!(ids, ["ticon/newlyn", "ticon/seattle"]);
    assert_eq!(stations[0].datum.as_deref(), Some("LAT"));
    assert_eq!(
        stations[0].attribution.as_deref(),
        Some("TICON-4, CC BY 4.0, modified")
    );
    let heights = database::tides::Tides::open(&data)
        .expect("the store")
        .heights()
        .expect("read");
    assert!(
        heights
            .iter()
            .all(|kept| kept.high_water.is_some_and(|high| high > 2.0))
    );
    let seattle = heights
        .iter()
        .find(|kept| kept.station.id == "ticon/seattle");
    let high = seattle.and_then(|kept| kept.high_water).expect("Seattle's");
    assert!((2.8..3.5).contains(&high), "{high}");
    // Newlyn's range is large: heights above LAT stay between it and HAT.
    let day: Vec<_> = (0..48)
        .map(|hour| utc_millis("2026-03-20T00:00:00Z").expect("a time") + hour * 3_600_000)
        .collect();
    let newlyn = tides
        .predict("ticon/newlyn", &whens(&day))
        .expect("predicted");
    assert!(newlyn.values.iter().all(|&v| (-0.2..6.4).contains(&v)));
    assert!(newlyn.values.iter().any(|&v| v > 5.0), "{newlyn:?}");
    // NOAA's prediction for Seattle: 2.412 m above MLLW.
    let time = utc_millis("2026-03-01T00:00:00Z").expect("a time");
    let seattle = tides
        .predict("ticon/seattle", &[When::Utc(time)])
        .expect("predicted");
    assert!((seattle.values[0] - 2.412).abs() < 0.1, "{seattle:?}");
    // Only what is inside.
    let mut only = Tides::open(&directory()).expect("a store");
    assert_eq!(only.import(DATABASE, SEATTLE).expect("read").stations, 1);
}

// SPEC-0257, criterion 4
#[test]
fn a_file_that_is_not_the_database_is_refused() {
    let (mut tides, _, _) = served(noaa);
    let cut = &DATABASE[..DATABASE.len() / 2];
    for bytes in [
        &b""[..],
        b"TCDB",
        cut,
        include_bytes!("testdata/newer.tcdb"),
    ] {
        let refused = tides.import(bytes, NORTH);
        assert!(
            matches!(refused, Err(TideError::BadRequest(_))),
            "{refused:?}"
        );
    }
    assert!(tides.stations(NORTH).expect("read").is_empty());
    // Cut anywhere before its last few bytes, it is refused whole.
    for end in 0..DATABASE.len() - 8 {
        assert!(tides.import(&DATABASE[..end], NORTH).is_err(), "{end}");
    }
    assert!(tides.stations(NORTH).expect("read").is_empty());
}

/// The package the registry gives: a gzipped tar with the database in it.
fn package() -> Vec<u8> {
    let mut tar = Vec::new();
    for (name, body) in [
        ("package/NOTICE", &b"x"[..]),
        ("package/dist/generated/slackwater.tcdb", DATABASE),
    ] {
        let mut header = [0; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[124..135].copy_from_slice(format!("{:011o}", body.len()).as_bytes());
        tar.extend_from_slice(&header);
        tar.extend_from_slice(body);
        tar.resize(tar.len().next_multiple_of(512), 0);
    }
    tar.resize(tar.len() + 1024, 0);
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    std::io::Write::write_all(&mut gzip, &tar).expect("written");
    gzip.finish().expect("finished")
}

// SPEC-0257, criteria 5 and 7
#[test]
fn the_database_is_downloaded_from_the_registry() {
    let address = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let base = std::sync::Arc::clone(&address);
    let (mut tides, asked, _) = serving(move |path| match path {
        "/@slackwater/database" => {
            let base = base.lock().expect("address").clone();
            Answer::Body(
                200,
                format!(
                    r#"{{"dist-tags":{{"latest":"1","beta":"2"}},"versions":{{"2":{{"dist":{{"tarball":"{base}/database-2.tgz"}}}}}}}}"#
                )
                .into_bytes(),
            )
        }
        "/database-2.tgz" => Answer::Body(200, package()),
        _ => Answer::Body(404, Vec::new()),
    });
    address
        .lock()
        .expect("address")
        .clone_from(&tides.source.registry);
    let mut told = Vec::new();
    let done = tides
        .download(NORTH, TideSource::OpenWaters, &mut |done, total| {
            told.push((done, total));
            true
        })
        .expect("fetched");
    assert_eq!(done.stations, 2);
    assert_eq!(told.last(), Some(&(2, 2)));
    assert_eq!(asked.lock().expect("log").len(), 2);
    // Fetched again, there is nothing new: only the list. Removed, it is fetched anew.
    let again = |tides: &mut Tides| {
        tides
            .download(NORTH, TideSource::OpenWaters, &mut |_, _| true)
            .expect("fetched")
    };
    let done = again(&mut tides);
    assert!(done.current && done.stations == 0, "{done:?}");
    assert_eq!(asked.lock().expect("log").len(), 3);
    assert_eq!(tides.stations(NORTH).expect("read").len(), 2);
    assert_eq!(tides.remove(&TideRemoval::Area(NORTH)).expect("removed"), 2);
    let done = again(&mut tides);
    assert!(!done.current && done.stations == 2, "{done:?}");
    assert_eq!(asked.lock().expect("log").len(), 5);
    // Stopped while the package comes, for an area that has not been fetched.
    let other = Area {
        south: NORTH.south - 1.0,
        ..NORTH
    };
    let mut asked_to_go_on = 0;
    let done = tides
        .download(other, TideSource::OpenWaters, &mut |done, _| {
            asked_to_go_on += usize::from(done == 1);
            asked_to_go_on < 2
        })
        .expect("stopped");
    assert!(done.stopped && done.stations == 0, "{done:?}");
    assert_eq!(asked.lock().expect("log").len(), 7);
    let done = tides
        .download(other, TideSource::OpenWaters, &mut |_, _| false)
        .expect("stopped");
    assert!(done.stopped, "{done:?}");
    assert_eq!(asked.lock().expect("log").len(), 7);
}

// SPEC-0256, criterion 9
#[test]
fn stations_are_removed_by_area_or_id() {
    let (mut tides, _, _) = served(noaa);
    tides
        .download(NORTH, TideSource::Noaa, &mut |_, _| true)
        .expect("fetched");
    let kept = tides.stations(NORTH).expect("read");
    assert!(kept.len() > 1);
    let first = TideRemoval::Id(kept[0].id.clone());
    assert_eq!(tides.remove(&first).expect("removed"), 1);
    assert_eq!(
        tides.remove(&first),
        Err(TideError::NotFound(kept[0].id.clone()))
    );
    assert_eq!(tides.stations(NORTH).expect("read").len(), kept.len() - 1);
    let bad = Area {
        south: 1.0,
        north: 0.0,
        west: 0.0,
        east: 1.0,
    };
    assert!(matches!(
        tides.remove(&TideRemoval::Area(bad)),
        Err(TideError::BadRequest(_))
    ));
    assert_eq!(
        tides.remove(&TideRemoval::Area(NORTH)).expect("removed"),
        kept.len() - 1
    );
    assert!(tides.stations(NORTH).expect("read").is_empty());
    assert_eq!(tides.remove(&TideRemoval::Area(NORTH)).expect("none"), 0);
}

/// `count` tide stations at one place, as NOAA lists them.
fn listed(count: u16) -> String {
    let station =
        |n: u16| format!(r#"{{"id":"{n}","name":"a","lat":47.5,"lng":-122.5,"tidal":true}}"#);
    let all: Vec<_> = (0..count).map(station).collect();
    format!(r#"{{"stations":[{}]}}"#, all.join(","))
}

// SPEC-0256, criteria 1, 3 and 5
#[test]
fn the_limits_and_the_edges_of_an_area_are_kept() {
    let (mut tides, _, _) = served(noaa);
    tides
        .download(SEATTLE, TideSource::Noaa, &mut |_, _| true)
        .expect("fetched");
    // Inside by latitude and west of it, or east of it.
    for (west, east) in [(-122.0, -121.0), (-124.0, -123.0)] {
        let beside = Area {
            west,
            east,
            ..SEATTLE
        };
        assert!(
            tides.stations(beside).expect("read").is_empty(),
            "{beside:?}"
        );
    }
    let most = tides
        .predict("9447130", &vec![When::Utc(0); 100_000])
        .expect("as many as that");
    assert_eq!(most.values.len(), 100_000);

    // 500 stations are asked about; one is stopped at once.
    let (mut tides, _, _) = served(|path| {
        Some(if path.contains("type=harcon") {
            listed(500)
        } else {
            r#"{"stations":[]}"#.to_owned()
        })
    });
    let done = tides
        .download(SEATTLE, TideSource::Noaa, &mut |_, total| total == 0)
        .expect("not too many");
    assert!(done.stopped, "{done:?}");
}

// SPEC-0256, criterion 6
#[test]
fn a_stop_between_a_stations_requests_is_no_failure() {
    let (mut tides, asked, _) = served(noaa);
    let mut told = 0;
    let done = tides
        .download(SEATTLE, TideSource::Noaa, &mut |_, total| {
            told += usize::from(total > 0);
            told < 2
        })
        .expect("fetched");
    assert!(done.stopped && done.failed.is_empty(), "{done:?}");
    // The three lists and the constants; not the datums.
    assert_eq!(asked.lock().expect("log").len(), 4);
}

fn whens(times: &[i64]) -> Vec<When> {
    times.iter().map(|&at| When::Utc(at)).collect()
}

// SPEC-0300, criteria 4 and 5
#[test]
fn the_events_of_a_kept_station_are_read() {
    let (mut tides, _, _) = served(noaa);
    tides
        .download(SEATTLE, TideSource::Noaa, &mut |_, _| true)
        .expect("fetched");
    let from = utc_millis("2026-03-01T00:00:00Z").expect("a time");
    let to = from + 48 * 3_600_000;
    let water = tides
        .events("9447130", &When::Utc(from), &When::Utc(to))
        .expect("a tide station");
    assert_eq!(water.station.name, "Seattle");
    assert!(water.events.len() >= 6, "{water:?}");
    assert!(
        water
            .events
            .iter()
            .all(|e| matches!(e.kind, TideEventKind::High | TideEventKind::Low))
    );
    let stream = tides
        .events("PUG1515", &When::Utc(from), &When::Utc(to))
        .expect("a current station");
    for kind in [
        TideEventKind::Slack,
        TideEventKind::MaxFlood,
        TideEventKind::MaxEbb,
    ] {
        assert!(stream.events.iter().any(|e| e.kind == kind), "{kind:?}");
    }
    // The value of each is the prediction at its instant.
    for event in &stream.events {
        let at = tides
            .predict("PUG1515", &[When::Utc(event.time)])
            .expect("predicted");
        assert!((at.values[0] - event.value).abs() < 1e-6, "{event:?}");
    }
    assert_eq!(
        tides.events("nowhere", &When::Utc(from), &When::Utc(to)),
        Err(TideError::NotFound("nowhere".to_owned()))
    );
    assert!(matches!(
        tides.events("9447130", &When::Utc(to), &When::Utc(from)),
        Err(TideError::BadRequest(_))
    ));
}

// SPEC-0257, criterion 8
#[test]
fn with_no_source_named_noaa_is_used_where_it_has_stations_and_the_database_elsewhere() {
    let address = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let base = std::sync::Arc::clone(&address);
    let noaa_has = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let listed = std::sync::Arc::clone(&noaa_has);
    let noaa_tides = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let with_tides = std::sync::Arc::clone(&noaa_tides);
    let (mut tides, asked, _) = serving(move |path| {
        // NOAA has no station anywhere until `noaa_has` is set, and no tide station where
        // `noaa_tides` is not.
        let none = !listed.load(Ordering::Relaxed)
            || (!with_tides.load(Ordering::Relaxed) && !path.contains("currentpredictions"));
        if path.contains("stations.json") && none {
            return Answer::Body(200, br#"{"stations":[]}"#.to_vec());
        }
        if let Some(body) = noaa(path) {
            return Answer::Body(200, body.into_bytes());
        }
        match path {
            "/@slackwater/database" => {
                let base = base.lock().expect("address").clone();
                Answer::Body(
                    200,
                    format!(
                        r#"{{"dist-tags":{{"beta":"2"}},"versions":{{"2":{{"dist":{{"tarball":"{base}/database-2.tgz"}}}}}}}}"#
                    )
                    .into_bytes(),
                )
            }
            "/database-2.tgz" => Answer::Body(200, package()),
            _ => Answer::Body(404, Vec::new()),
        }
    });
    address
        .lock()
        .expect("address")
        .clone_from(&tides.source.registry);
    assert_eq!(TideSource::default(), TideSource::Automatic);

    let done = tides
        .download(NORTH, TideSource::Automatic, &mut |_, _| true)
        .expect("fetched");
    assert_eq!(done.stations, 2, "{done:?}");

    noaa_has.store(true, Ordering::Relaxed);
    let before = asked.lock().expect("log").len();
    let done = tides
        .download(SEATTLE, TideSource::Automatic, &mut |_, _| true)
        .expect("fetched");
    // Seattle's tide and current stations.
    assert_eq!(done.stations, 2, "{done:?}");
    assert!(
        !asked.lock().expect("log")[before..]
            .iter()
            .any(|(_, path, _)| path.contains("database")),
        "NOAA has tide stations there"
    );

    // NOAA has current stations in Canadian waters and no tide station: both are asked.
    noaa_tides.store(false, Ordering::Relaxed);
    let mut told = Vec::new();
    let done = tides
        .download(SEATTLE, TideSource::Automatic, &mut |done, total| {
            told.push((done, total));
            true
        })
        .expect("fetched");
    assert_eq!(
        done.stations, 2,
        "NOAA's current and the database's: {done:?}"
    );
    assert!(!done.current);
    assert!(
        told.windows(2).all(|two| two[0].0 <= two[1].0),
        "progress does not go back: {told:?}"
    );
}

fn subordinates(path: &str) -> Option<String> {
    let body = match path {
        "/stations.json?type=harcon&units=metric" => r#"{"stations":[]}"#,
        "/stations.json?type=tidepredictions&units=metric" => {
            include_str!("testdata/tide-prediction-stations.json")
        }
        "/stations.json?type=currentpredictions&units=metric" => {
            include_str!("testdata/current-subordinate-stations.json")
        }
        "/stations/9440563/tidepredoffsets.json" => {
            include_str!("testdata/9440563-tidepredoffsets.json")
        }
        "/stations/9440573/tidepredoffsets.json" => {
            include_str!("testdata/9440573-tidepredoffsets.json")
        }
        "/stations/9439040/harcon.json?units=metric" => {
            include_str!("testdata/9439040-harcon.json")
        }
        "/stations/9439040/datums.json?units=metric" => {
            include_str!("testdata/9439040-datums.json")
        }
        "/stations/PCT1321_1/currentpredictionoffsets.json" => {
            include_str!("testdata/PCT1321-offsets.json")
        }
        "/stations/PCT1321/harcon.json?units=metric&bin=1" => {
            include_str!("testdata/PCT1321-harcon.json")
        }
        "/stations/PUG1716/harcon.json?units=metric&bin=23" => {
            include_str!("testdata/PUG1716-harcon.json")
        }
        "/stations/SFB1201/harcon.json?units=metric&bin=26" => {
            include_str!("testdata/SFB1201-harcon.json")
        }
        _ => return None,
    };
    Some(body.to_owned())
}

/// NOAA's published turns: time, height or speed.
fn published(file: &str) -> Vec<(i64, f64)> {
    let value: serde_json::Value = serde_json::from_str(file).expect("an answer");
    let list = value["predictions"]
        .as_array()
        .or_else(|| value["current_predictions"]["cp"].as_array())
        .expect("a list");
    list.iter()
        .map(|one| {
            let time = one["t"]
                .as_str()
                .or_else(|| one["Time"].as_str())
                .expect("a time");
            let time = utc_millis(&format!("{}:00Z", time.replace(' ', "T"))).expect("a time");
            let value = one["v"].as_str().map_or_else(
                || one["Velocity_Major"].as_f64().expect("a speed") / 100.0,
                |v| v.parse().expect("a height"),
            );
            (time, value)
        })
        .collect()
}

// SPEC-0342, criteria 1 to 4 and 6
#[test]
fn subordinate_stations_give_the_published_turns() {
    let (mut tides, asked, data) = served(subordinates);
    let world = Area {
        south: 36.0,
        north: 49.0,
        west: -125.0,
        east: -122.0,
    };
    let done = tides
        .download(world, TideSource::Noaa, &mut |_, _| true)
        .expect("fetched");
    assert_eq!(done.stations, 4, "{done:?}");
    assert!(done.failed.is_empty(), "{done:?}");
    let fetched = asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(_, path, _)| path.contains("9439040/harcon"))
        .count();
    assert_eq!(fetched, 1, "the reference of two stations");

    let stations = tides.stations(world).expect("read");
    let references: Vec<_> = stations
        .iter()
        .map(|s| (s.id.as_str(), s.reference.as_deref()))
        .collect();
    assert_eq!(
        references,
        [
            ("9440563", Some("9439040")),
            ("9440573", Some("9439040")),
            ("PCT1321", Some("SFB1201")),
            // Subordinate in NOAA's list, but with constants of its own.
            ("PUG1716", None)
        ]
    );

    let cases = [
        (
            "9440563",
            include_str!("testdata/9440563-published.json"),
            0.03,
        ),
        (
            "9440573",
            include_str!("testdata/9440573-published.json"),
            0.03,
        ),
        (
            "PCT1321",
            include_str!("testdata/PCT1321-published.json"),
            0.05,
        ),
    ];
    for (id, file, within) in cases {
        let expected = published(file);
        let (from, to) = (expected[0].0, expected[expected.len() - 1].0);
        let margin = 15 * 60_000;
        let events = tides
            .events(id, &When::Utc(from - margin), &When::Utc(to + margin))
            .expect("events")
            .events;
        assert_eq!(events.len(), expected.len(), "{id} {events:?}");
        for (event, (time, value)) in events.iter().zip(&expected) {
            assert!((event.time - time).abs() <= margin, "{id} {event:?} {time}");
            assert!(
                (event.value - value).abs() <= within,
                "{id} {event:?} {value}"
            );
        }
        let refused = tides.predict(id, &[When::Utc(from)]);
        assert!(
            matches!(&refused, Err(TideError::BadRequest(why)) if why.contains("highs and lows")),
            "{refused:?}"
        );
    }
    // Its own constants predict it, as NOAA predicts it, at any time.
    let expected = published(include_str!("testdata/PUG1716-published.json"));
    let (from, to) = (expected[0].0, expected[expected.len() - 1].0);
    let margin = 15 * 60_000;
    let events = tides
        .events(
            "PUG1716",
            &When::Utc(from - margin),
            &When::Utc(to + margin),
        )
        .expect("events")
        .events;
    assert_eq!(events.len(), expected.len(), "{events:?}");
    for (event, (time, value)) in events.iter().zip(&expected) {
        assert!((event.time - time).abs() <= margin, "{event:?} {time}");
        assert!((event.value - value).abs() <= 0.05, "{event:?} {value}");
    }
    assert!(tides.predict("PUG1716", &[When::Utc(from)]).is_ok());

    let heights = database::tides::Tides::open(&data)
        .expect("the store")
        .heights()
        .expect("read");
    assert_eq!(heights, []);
}
