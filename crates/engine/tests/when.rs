//! SPEC-0293 criteria 2 to 9 and 15, through `engine` and `engine-api` alone.

#![allow(clippy::expect_used)]

use std::path::PathBuf;

use engine_api::{LocalTimes, Position, When, WhenError, Zone, ZoneReading, utc_millis};

fn data(name: &str, display: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("when-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("directory");
    std::fs::write(
        directory.join("display.toml"),
        format!("schema = 1\n{display}"),
    )
    .expect("settings");
    directory
}

fn utc(text: &str) -> i64 {
    utc_millis(text).expect("a date and time")
}

fn resolve(times: &impl LocalTimes, text: &str) -> Result<i64, WhenError> {
    times.instant(&text.parse().expect("a time"))
}

#[test]
fn a_time_resolves_by_the_zone_it_names() {
    let times = engine::local_times(&data("zones", "time_zone = \"utc\"\n")).expect("it opens");
    for (text, instant) in [
        ("2027-06-01T21:00Z", "2027-06-01T21:00:00Z"),
        ("2027-06-01T14:00-07:00", "2027-06-01T21:00:00Z"),
        (
            "2027-07-15T12:00[America/Los_Angeles]",
            "2027-07-15T19:00:00Z",
        ),
        (
            "2027-01-15T12:00[America/Los_Angeles]",
            "2027-01-15T20:00:00Z",
        ),
        (
            "2027-01-15T12:00:00.500[Asia/Kathmandu]",
            "2027-01-15T06:15:00.500Z",
        ),
        // Brest, mid-Atlantic and both sides of the antimeridian.
        ("2027-07-01T12:00[@48.383,-4.495]", "2027-07-01T10:00:00Z"),
        ("2027-07-01T12:00[@40,-40]", "2027-07-01T15:00:00Z"),
        ("2027-07-01T12:00[@30,179.9]", "2027-07-01T00:00:00Z"),
        ("2027-07-01T12:00[@30,-179.9]", "2027-07-02T00:00:00Z"),
        ("2027-07-01T12:00[display]", "2027-07-01T12:00:00Z"),
    ] {
        assert_eq!(resolve(&times, text), Ok(utc(instant)), "{text}");
    }
}

/// Criterion 6.
#[test]
fn the_display_zone_resolves_with_the_offset_of_the_date_asked() {
    let fixed = data("fixed", "time_zone = \"fixed\"\ntime_offset = -360\n");
    let times = engine::local_times(&fixed).expect("it opens");
    assert_eq!(
        resolve(&times, "2027-07-01T12:00[display]"),
        Ok(utc("2027-07-01T18:00:00Z"))
    );
    // With no position and no course, the fallback: the computer's zone, whatever it is.
    let fallback = data("fallback", "time_zone = \"position\"\n");
    let computer = engine::local_times(&data("computer", "")).expect("it opens");
    let times = engine::local_times(&fallback).expect("it opens");
    for text in ["2027-01-15T12:00[display]", "2027-07-15T12:00[display]"] {
        assert_eq!(resolve(&times, text), resolve(&computer, text), "{text}");
    }
}

/// Criteria 7 and 8.
#[test]
fn a_skipped_or_repeated_time_is_refused_unless_an_offset_says_which() {
    let times = engine::local_times(&data("change", "")).expect("it opens");
    let reading = |at: &str, hours: i32| ZoneReading {
        at: utc(at),
        offset: hours * 3600,
    };
    assert_eq!(
        resolve(&times, "2027-03-14T02:30[America/Los_Angeles]"),
        Err(WhenError::Skipped {
            before: reading("2027-03-14T09:30:00Z", -8),
            after: reading("2027-03-14T10:30:00Z", -7),
        })
    );
    assert_eq!(
        resolve(&times, "2027-11-07T01:30[America/Los_Angeles]"),
        Err(WhenError::Repeated {
            earlier: reading("2027-11-07T08:30:00Z", -7),
            later: reading("2027-11-07T09:30:00Z", -8),
        })
    );
    for (text, instant) in [
        (
            "2027-11-07T01:30-07:00[America/Los_Angeles]",
            "2027-11-07T08:30:00Z",
        ),
        (
            "2027-11-07T01:30-08:00[America/Los_Angeles]",
            "2027-11-07T09:30:00Z",
        ),
    ] {
        assert_eq!(resolve(&times, text), Ok(utc(instant)), "{text}");
    }
    for text in [
        "2027-07-15T12:00-08:00[America/Los_Angeles]",
        "2027-03-14T02:30-08:00[America/Los_Angeles]",
    ] {
        assert_eq!(resolve(&times, text), Err(WhenError::WrongOffset), "{text}");
    }
}

/// Criteria 2, 4 and 9, for times that were not read from text.
#[test]
fn now_is_the_engines_date_and_what_cannot_be_is_refused() {
    let times = engine::local_times(&data("now", "")).expect("it opens");
    let now = times.now().expect("a date");
    let found = times.instant(&When::Now).expect("now");
    assert!((found - now).abs() < 5_000);
    let local = |clock, zone| When::Local { clock, zone };
    assert_eq!(
        times.instant(&local(0, Zone::Named("Nowhere/Else".to_owned()))),
        Err(WhenError::UnknownZone("Nowhere/Else".to_owned()))
    );
    for offset in [14 * 3600 + 1, -12 * 3600 - 1] {
        assert_eq!(
            times.instant(&local(0, Zone::Offset(offset))),
            Err(WhenError::Offset)
        );
    }
    for when in [
        When::Utc(i64::MAX),
        local(i64::MAX, Zone::Offset(0)),
        local(i64::MIN, Zone::Display),
    ] {
        assert_eq!(times.instant(&when), Err(WhenError::OutOfRange), "{when:?}");
    }
}

/// Criterion 15.
#[test]
fn the_local_time_of_an_instant_is_answered_for_any_zone() {
    let times = engine::local_times(&data("back", "time_zone = \"fixed\"\ntime_offset = 120\n"))
        .expect("it opens");
    let instant = utc("2027-07-01T00:00:00Z");
    let brest = Position::from_degrees(48.383, -4.495).expect("position");
    let named = || "America/Los_Angeles".to_owned();
    for (zone, name, hours) in [
        (Zone::Named(named()), "America/Los_Angeles", -7),
        (
            Zone::NamedOffset {
                name: named(),
                offset: -7 * 3600,
            },
            "America/Los_Angeles",
            -7,
        ),
        (Zone::At(brest), "Europe/Paris", 2),
        (Zone::Offset(-3 * 3600), "UTC-3", -3),
        (Zone::Display, "UTC+2", 2),
    ] {
        let found = times.time_in(&zone, &When::Utc(instant)).expect("a time");
        assert_eq!(
            (found.zone.as_str(), found.offset),
            (name, hours * 3600),
            "{zone:?}"
        );
        assert_eq!(
            found.local_millis,
            instant + i64::from(hours) * 3_600_000,
            "{zone:?}"
        );
    }
    assert!(times.time_in(&Zone::Display, &When::Utc(i64::MAX)).is_err());
    let wrong = Zone::NamedOffset {
        name: named(),
        offset: -8 * 3600,
    };
    assert_eq!(
        times.time_in(&wrong, &When::Utc(instant)),
        Err(WhenError::WrongOffset)
    );
}
