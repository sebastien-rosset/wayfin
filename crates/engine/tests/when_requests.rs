//! SPEC-0293 criteria 1, 12, 13 and 16: the requests that take a time, through `engine` and
//! `engine-api` alone.

#![allow(clippy::expect_used)]

use std::path::PathBuf;

use engine_api::{
    AlertHistory, AlertHistoryError, AlertHistoryRequest, ArrivalTimes, ArrivalsRefused,
    ChartCurrents, ChartPictureError, ChartPictureRequest, ChartPictures, ChartQueryError,
    ChartRead, ForecastError, ForecastRead, Id, JobChange, JobError, JobRead, JobRequest,
    KeptValues, LibraryError, LibraryRead, Magnetic, MagneticError, NewJob, Position, RouteTiming,
    TideError, TideRead, TimeRefused, Times, ValuesError, ValuesRequest, When, WhenError,
    utc_millis,
};

/// Any well formed id: no route is saved.
const ROUTE: &str = "00000000000040008000000000000000";

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("requests-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("directory");
    directory
}

fn utc(text: &str) -> i64 {
    utc_millis(text).expect("a date and time")
}

fn when(text: &str) -> When {
    text.parse().expect("a time")
}

fn skipped() -> When {
    when("2027-03-14T02:30[America/Los_Angeles]")
}

/// Which time was refused, and that it was for being skipped.
fn named(refused: TimeRefused) -> String {
    assert!(
        matches!(refused.why, WhenError::Skipped { .. }),
        "{refused}"
    );
    refused.what
}

/// Criterion 12.
#[test]
fn one_time_that_cannot_be_resolved_refuses_the_request_and_is_named() {
    let data = data("refused");
    let fine = || when("2027-06-01T12:00[America/Los_Angeles]");
    let there = Position::from_degrees(47.6, -122.3).expect("position");

    let tides = engine::tides(&data).expect("tides");
    let Err(TideError::Time(refused)) = tides.predict("none", &[fine(), skipped()]) else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "time 2");
    assert_eq!(
        tides.predict("none", &[fine()]),
        Err(TideError::NotFound("none".to_owned()))
    );

    let Err(TideError::Time(refused)) = tides.events("none", &fine(), &skipped()) else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "to");

    let forecasts = engine::forecasts(&data).expect("forecasts");
    let Err(ForecastError::Time(refused)) = forecasts.sample(&[(there, skipped())]) else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "time 1");

    let times = Times {
        from: Some(fine()),
        to: Some(skipped()),
    };
    let request = ValuesRequest {
        times: times.clone(),
        ..ValuesRequest::default()
    };
    let Err(ValuesError::Time(refused)) = engine::values(&data).values(&request) else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "to");

    let request = AlertHistoryRequest {
        from: Some(skipped()),
        ..AlertHistoryRequest::default()
    };
    let Err(AlertHistoryError::Time(refused)) =
        engine::alert_history(&data).alert_history(&request)
    else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "from");

    let library = engine::library(&data).expect("library");
    let Err(LibraryError::Time(refused)) = library.export(&[], times) else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "to");
    assert!(
        library
            .export(
                &[],
                Times {
                    from: Some(fine()),
                    to: None
                }
            )
            .is_ok()
    );

    let magnetic = engine::magnetic(&data);
    let Err(MagneticError::Time(refused)) = magnetic.variation(there, &skipped()) else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "time");
}

/// Criterion 13.
#[test]
fn a_jobs_local_start_is_kept_as_the_instant_it_meant() {
    let data = data("job");
    std::fs::write(
        data.join("display.toml"),
        "schema = 1\ntime_zone = \"fixed\"\ntime_offset = -360\n",
    )
    .expect("settings");
    let mut jobs = engine::jobs(&data).expect("jobs");
    let job = |not_before| NewJob {
        request: JobRequest::TimeZones,
        priority: 0,
        not_before: Some(not_before),
        every: None,
        regardless: false,
    };
    jobs.add(&job(when("2027-06-01T12:00[display]")))
        .expect("added");
    let Err(JobError::Time(refused)) = jobs.add(&job(skipped())) else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "not before");

    std::fs::write(
        data.join("display.toml"),
        "schema = 1\ntime_zone = \"utc\"\n",
    )
    .expect("settings");
    let kept: Vec<_> = jobs
        .jobs()
        .expect("jobs")
        .iter()
        .map(|job| job.not_before)
        .collect();
    assert_eq!(kept, [Some(utc("2027-06-01T18:00:00Z"))]);
}

/// Criteria 1 and 16.
#[test]
fn the_variation_is_that_of_the_instant_however_it_is_given() {
    let data = data("variation");
    let magnetic = engine::magnetic(&data);
    let there = Position::from_degrees(47.6, -122.3).expect("position");
    let of = |when: &When| magnetic.variation(there, when).expect("a variation");
    let instant = utc("2026-12-31T23:30:00Z");
    assert_eq!(of(&when("2027-01-01T00:30+01:00")), of(&When::Utc(instant)));
    assert_ne!(
        of(&when("2027-01-01T00:30+01:00")),
        of(&when("2028-01-01T00:30+01:00"))
    );
}

/// Criterion 12, for the requests about routes and chart pictures.
#[test]
fn a_route_or_a_picture_with_such_a_time_is_refused_and_it_is_named() {
    let data = data("routes");
    let charts = engine::charts(&data).expect("charts");
    let departing = RouteTiming::Departing {
        at: skipped(),
        speed: 3.0,
    };
    let Err(ChartQueryError::Time(refused)) = charts.check_route(&[], None, None, &departing)
    else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "departure");

    let mut picture = ChartPictureRequest::new("none", "none");
    picture.currents = Some(ChartCurrents {
        catalogue: data.clone(),
        at: skipped(),
    });
    let Err(ChartPictureError::Time(refused)) = charts.draw_chart(&picture) else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "currents");

    picture.currents = None;
    picture.at = Some(skipped());
    let Err(ChartPictureError::Time(refused)) = charts.draw_chart(&picture) else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "at");

    let engine = engine::start(&data).expect("it starts");
    let route = Id::parse(ROUTE).expect("an id");
    let Err(ArrivalsRefused::Time(refused)) =
        engine.route_arrivals(&route, false, Some(&skipped()), 3.0)
    else {
        panic!("not refused");
    };
    assert_eq!(named(refused), "departure");
}
