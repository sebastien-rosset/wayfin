//! SPEC-0271: tide downloads as jobs.

use engine_api::{Area, TideChange, TideError, TideRead, TideSource, TidesDownloaded};

use super::*;
use crate::forecast::testing::{Answer, serve_at};

/// Seattle and its waters.
const SEATTLE: Area = Area {
    south: 47.0,
    north: 48.0,
    west: -123.0,
    east: -122.0,
};

fn tides(area: Area) -> JobRequest {
    JobRequest::Tides {
        area,
        source: TideSource::Noaa,
    }
}

/// NOAA's own answers, as SPEC-0256 tests with them.
fn noaa(path: &str) -> Option<&'static str> {
    Some(match path {
        "/stations.json?type=harcon&units=metric" => {
            include_str!("../../tides/testdata/tide-stations.json")
        }
        "/stations.json?type=currentpredictions&units=metric" => {
            include_str!("../../tides/testdata/current-stations.json")
        }
        "/stations.json?type=tidepredictions&units=metric" => r#"{"stations":[]}"#,
        "/stations/9447130/harcon.json?units=metric" => {
            include_str!("../../tides/testdata/9447130-harcon.json")
        }
        "/stations/9447130/datums.json?units=metric" => {
            include_str!("../../tides/testdata/9447130-datums.json")
        }
        "/stations/PUG1515/harcon.json?units=metric&bin=15" => {
            include_str!("../../tides/testdata/PUG1515-harcon.json")
        }
        _ => return None,
    })
}

// SPEC-0271, criterion 1
#[test]
fn a_tide_job_is_kept_and_held_as_currents_and_tides() {
    let data = Directory::new();
    let mut queue = data.open();
    queue.add(&of(tides(SEATTLE))).expect("added");
    assert_eq!(only(&data.open()).request, tides(SEATTLE));
    policy(&mut queue, |p| {
        p.connection = ConnectionClass::Metered;
        p.metered = vec![Category::Weather, Category::Charts, Category::Reference];
    });
    assert!(only(&queue).held.is_some());
    let not_one = Area {
        south: 50.0,
        ..SEATTLE
    };
    assert!(queue.add(&of(tides(not_one))).is_err());
}

// SPEC-0271, criterion 2
#[test]
fn a_tide_job_keeps_the_stations() {
    let data = Directory::new();
    let mut queue = data.open();
    let (address, _asked) = serve_at(|path, _| match noaa(path) {
        Some(body) => Answer::Body(200, body.as_bytes().to_vec()),
        None => Answer::Body(404, Vec::new()),
    });
    queue.from = Some(address);
    queue.add(&of(tides(SEATTLE))).expect("added");
    assert_eq!(queue.run_due(&|| true).expect("run"), Some(1));
    assert_eq!(only(&queue).state, JobState::Done);
    let kept = crate::tides(&data.0).expect("tides").stations(SEATTLE);
    assert!(!kept.expect("stations").is_empty());
}

// SPEC-0271, criterion 3
#[test]
fn what_a_tide_download_came_to() {
    let done = |stations, failed: usize, stopped, unanswered| {
        super::super::tides_ended(&Ok(TidesDownloaded {
            current: false,
            stations,
            failed: vec![("1".to_owned(), "why".to_owned()); failed],
            stopped,
            unanswered,
        }))
    };
    assert!(matches!(done(0, 0, true, false), Outcome::Stopped));
    assert!(matches!(done(2, 3, false, true), Outcome::Short(_)));
    assert!(matches!(done(0, 1, false, false), Outcome::Short(_)));
    assert!(matches!(done(2, 1, false, false), Outcome::Complete));
    assert!(matches!(done(0, 0, false, false), Outcome::Complete));
    let failed = |error| super::super::tides_ended(&Err(error));
    assert!(matches!(
        failed(TideError::BadRequest("no".to_owned())),
        Outcome::Refused(_)
    ));
    assert!(matches!(
        failed(TideError::Unfetched("no link".to_owned())),
        Outcome::Short(_)
    ));
}

// SPEC-0271, criterion 4
#[test]
fn a_tide_download_by_hand_is_kept_while_it_runs() {
    let data = Directory::new();
    let mut by_hand = crate::tides::Tides::open(&data.0).expect("tides");
    let (address, _asked) = serve_at(|_, _| Answer::Body(503, Vec::new()));
    by_hand.fetching_from(address);
    let mut listed = Vec::new();
    let done = by_hand.download(SEATTLE, TideSource::Noaa, &mut |_, _| {
        listed = data.open().jobs().expect("jobs");
        true
    });
    assert!(done.is_err());
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].state, JobState::Running);
    let kept = only(&data.open());
    assert_eq!(kept.request, tides(SEATTLE));
    assert_eq!(kept.state, JobState::Waiting);
    assert!(kept.regardless && kept.problem.is_some());
}
