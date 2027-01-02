//! SPEC-0304: dawn, sunrise, sunset and dusk, through `engine` and `engine-api` alone. The published
//! times are those of the US Naval Observatory's `rstt/oneday` service.

#![allow(clippy::expect_used)]

use std::path::PathBuf;

use SunEventKind::{
    AstronomicalDawn, AstronomicalDusk, CivilDawn as Dawn, CivilDusk as Dusk, NauticalDawn,
    NauticalDusk, Sunrise, Sunset,
};
use engine_api::{
    Daylight, Position, SunError, SunEventKind, SunEvents, SunTimes, When, WhenError, utc_millis,
    utc_text,
};

fn data(name: &str) -> PathBuf {
    // A time of day is part of some names, and Windows takes no colon in a file name.
    let name = name.replace(':', "-");
    let directory = std::env::temp_dir().join(format!("sun-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("directory");
    directory
}

fn utc(text: &str) -> i64 {
    utc_millis(text).expect("a date and time")
}

fn asked(latitude: f64, longitude: f64, from: &str, to: &str) -> SunEvents {
    let position = Position::from_degrees(latitude, longitude).expect("a position");
    engine::sun_times(&data(&format!("{latitude}-{from}")))
        .sun_events(position, &When::Utc(utc(from)), &When::Utc(utc(to)))
        .expect("events")
}

/// What `rstt/oneday` lists, and what the yearly tables of the two darker twilights list.
const ONE_DAY: [SunEventKind; 4] = [Dawn, Sunrise, Sunset, Dusk];
const DARKER: [SunEventKind; 4] = [
    AstronomicalDawn,
    NauticalDawn,
    NauticalDusk,
    AstronomicalDusk,
];

/// The sun and civil events of a UTC day are these, at these times of day.
fn published(latitude: f64, longitude: f64, day: &str, expected: &[(SunEventKind, &str)]) {
    published_of(&ONE_DAY, latitude, longitude, day, expected);
}

/// The events of these kinds of a UTC day are these.
fn published_of(
    kinds: &[SunEventKind],
    latitude: f64,
    longitude: f64,
    day: &str,
    expected: &[(SunEventKind, &str)],
) {
    let mut found = asked(
        latitude,
        longitude,
        &format!("{day}T00:00:00Z"),
        &format!("{day}T23:59:59Z"),
    );
    found.events.retain(|event| kinds.contains(&event.kind));
    let listed = || {
        found
            .events
            .iter()
            .map(|event| format!("{:?} {}", event.kind, utc_text(event.time)))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        found.events.iter().map(|e| e.kind).collect::<Vec<_>>(),
        expected.iter().map(|e| e.0).collect::<Vec<_>>(),
        "{latitude} {day}: {:?}",
        listed()
    );
    for (event, (_, time)) in found.events.iter().zip(expected) {
        let off = event.time - utc(&format!("{day}T{time}:00Z"));
        assert!(off.abs() <= 120_000, "{latitude} {day}: {:?}", listed());
    }
}

// SPEC-0304, criteria 1, 2 and 7.
#[test]
fn the_times_are_those_published() {
    // Seattle: the evening of the day before comes first in UTC.
    published(
        47.6,
        -122.33,
        "2027-06-21",
        &[
            (Sunset, "04:10"),
            (Dusk, "04:51"),
            (Dawn, "11:31"),
            (Sunrise, "12:12"),
        ],
    );
    published(
        -33.85,
        151.2,
        "2027-09-23",
        &[
            (Sunset, "07:52"),
            (Dusk, "08:17"),
            (Dawn, "19:18"),
            (Sunrise, "19:43"),
        ],
    );
    published(
        0.0,
        0.0,
        "2027-03-20",
        &[
            (Dawn, "05:44"),
            (Sunrise, "06:04"),
            (Sunset, "18:11"),
            (Dusk, "18:31"),
        ],
    );
    published(
        60.0,
        10.0,
        "2027-06-21",
        &[
            (Dawn, "00:09"),
            (Sunrise, "01:56"),
            (Sunset, "20:48"),
            (Dusk, "22:34"),
        ],
    );
}

// SPEC-0304, criteria 1 and 2: the yearly tables of nautical and astronomical twilight, Seattle.
#[test]
fn the_darker_twilights_are_those_published() {
    for (day, times) in [
        ("2027-03-20", ["03:27", "04:05", "12:28", "13:06"]),
        ("2027-06-20", ["05:47", "07:18", "09:03", "10:34"]),
        ("2027-09-20", ["03:20", "03:58", "12:08", "12:46"]),
    ] {
        let expected: Vec<(SunEventKind, &str)> = [
            NauticalDusk,
            AstronomicalDusk,
            AstronomicalDawn,
            NauticalDawn,
        ]
        .into_iter()
        .zip(times)
        .collect();
        published_of(&DARKER, 47.6, -122.33, day, &expected);
    }
    // At 60° north in June it never gets as dark as nautical twilight's end.
    published_of(&DARKER, 60.0, 10.0, "2027-06-21", &[]);
}

// SPEC-0304, criteria 2 and 4: Tromsø and Longyearbyen.
#[test]
fn at_high_latitudes_events_do_not_happen() {
    published(
        69.65,
        18.96,
        "2027-12-21",
        &[(Dawn, "08:31"), (Dusk, "12:53")],
    );
    for (latitude, longitude, day, light) in [
        (69.65, 18.96, "2027-06-21", Daylight::Day),
        (78.22, 15.65, "2027-12-21", Daylight::Night),
    ] {
        published(latitude, longitude, day, &[]);
        let found = asked(
            latitude,
            longitude,
            &format!("{day}T00:00:00Z"),
            &format!("{day}T23:59:59Z"),
        );
        assert_eq!(found.at_start, light, "{latitude} {day}");
    }
    // Near the pole in autumn the sun stays between the horizon and 6° below it all day.
    let found = asked(88.0, 0.0, "2027-10-01T00:00:00Z", "2027-10-01T23:59:59Z");
    assert_eq!(found.at_start, Daylight::CivilTwilight);
    assert!(
        !found.events.iter().any(|e| ONE_DAY.contains(&e.kind)),
        "{:?}",
        found.events
    );
}

// SPEC-0304, criterion 3.
#[test]
fn the_light_at_the_start_is_said() {
    // Seattle on 21 June, UTC, from day through each twilight to night.
    for (from, light) in [
        ("2027-06-21T20:00:00Z", Daylight::Day),
        ("2027-06-21T04:30:00Z", Daylight::CivilTwilight),
        ("2027-06-21T05:20:00Z", Daylight::NauticalTwilight),
        ("2027-06-21T06:30:00Z", Daylight::AstronomicalTwilight),
        ("2027-06-21T08:00:00Z", Daylight::Night),
    ] {
        let found = asked(47.6, -122.33, from, from);
        assert_eq!(found.at_start, light, "{from}");
        assert!(found.events.is_empty());
    }
}

// SPEC-0304, criteria 1 and 5.
#[test]
fn a_span_includes_its_ends_and_its_parts_make_the_whole() {
    let whole = asked(
        47.6,
        -122.33,
        "2027-06-01T00:00:00Z",
        "2027-06-08T00:00:00Z",
    );
    assert_eq!(whole.events.len(), 56);
    assert!(
        whole
            .events
            .windows(2)
            .all(|pair| pair[0].time < pair[1].time)
    );
    let (first, last) = (whole.events[0], whole.events[55]);
    let ends = engine::sun_times(&data("ends"))
        .sun_events(
            Position::from_degrees(47.6, -122.33).expect("a position"),
            &When::Utc(first.time),
            &When::Utc(last.time),
        )
        .expect("events");
    assert_eq!(ends.events, whole.events, "the ends are included");
    let mut parts = Vec::new();
    for day in 1..8 {
        parts.extend(
            asked(
                47.6,
                -122.33,
                &format!("2027-06-0{day}T00:00:00Z"),
                &format!("2027-06-0{}T00:00:00Z", day + 1),
            )
            .events,
        );
    }
    assert_eq!(parts.len(), 56);
    for (part, whole) in parts.iter().zip(&whole.events) {
        assert!(part.kind == whole.kind && (part.time - whole.time).abs() <= 1_000);
    }
}

// SPEC-0304, criteria 6 and 7.
#[test]
fn a_time_is_given_as_when_and_a_wrong_one_is_refused() {
    let sun = engine::sun_times(&data("when"));
    let position = Position::from_degrees(47.6, -122.33).expect("a position");
    let when = |text: &str| -> When { text.parse().expect("a time") };
    let local = sun
        .sun_events(
            position,
            &when("2027-06-21T00:00[America/Los_Angeles]"),
            &when("2027-06-21T23:59[America/Los_Angeles]"),
        )
        .expect("events");
    assert_eq!(
        local.events.iter().map(|e| e.kind).collect::<Vec<_>>(),
        // In June the evening before only gets astronomically dark after midnight, summer time.
        [
            AstronomicalDusk,
            AstronomicalDawn,
            NauticalDawn,
            Dawn,
            Sunrise,
            Sunset,
            Dusk,
            NauticalDusk
        ]
    );

    let start = When::Utc(utc("2027-01-01T00:00:00Z"));
    let year = When::Utc(utc("2027-01-01T00:00:00Z") + 366 * 86_400_000);
    assert!(sun.sun_events(position, &start, &year).is_ok());
    for (from, to) in [
        (year.clone(), start.clone()),
        (start.clone(), When::Utc(utc("2028-01-02T00:00:00.001Z"))),
    ] {
        let refused = sun.sun_events(position, &from, &to);
        assert!(
            matches!(refused, Err(SunError::BadRequest(_))),
            "{refused:?}"
        );
    }
    let skipped = when("2027-03-14T02:30[America/Los_Angeles]");
    let refused = sun.sun_events(position, &start, &skipped);
    assert!(
        matches!(&refused, Err(SunError::Time(why))
            if why.what == "to" && matches!(why.why, WhenError::Skipped { .. })),
        "{refused:?}"
    );
}
