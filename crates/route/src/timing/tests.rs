//! SPEC-0197, criteria 3 to 6 and 9.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use engine_api::{CheckPoint, LegMethod, NightBegins, Position, RouteTiming, utc_millis};

use super::*;

const HOUR: i64 = 3_600_000;

fn point(latitude: f64, longitude: f64) -> CheckPoint {
    CheckPoint {
        position: Position::from_degrees(latitude, longitude).unwrap(),
        method: LegMethod::Rhumb,
        set: None,
    }
}

/// Three legs north along 122.6° W at 48.5° N, each a little under an hour at 5 m/s.
fn line() -> Vec<CheckPoint> {
    [48.0, 48.16, 48.32, 48.48]
        .iter()
        .map(|latitude| point(*latitude, -122.6))
        .collect()
}

fn time(text: &str) -> i64 {
    utc_millis(text).unwrap()
}

fn night(found: &[CheckedLeg]) -> Vec<bool> {
    found.iter().map(|leg| leg.night).collect()
}

fn departing(at: &str) -> RouteTiming {
    RouteTiming::Departing {
        at: time(at),
        speed: 5.0,
    }
}

// Criterion 3.
#[test]
fn legs_follow_one_another_from_the_departure_or_to_the_arrival() {
    let at = time("2026-12-21T18:00:00Z");
    let found = legs(
        &line(),
        &RouteTiming::Departing { at, speed: 5.0 },
        NightBegins::Sunset,
    )
    .unwrap();
    assert_eq!(found.len(), 3);
    assert_eq!(found[0].departs, Some(at));
    // 0.16° of latitude is 17.8 km: 3,559 s at 5 m/s.
    let first = found[0].arrives.unwrap() - at;
    assert!((first - 3_559_000).abs() < 5_000, "{first}");
    assert_eq!(found[1].departs, found[0].arrives);
    assert_eq!(found[2].departs, found[1].arrives);

    let back = legs(
        &line(),
        &RouteTiming::Arriving { at, speed: 5.0 },
        NightBegins::Sunset,
    )
    .unwrap();
    assert_eq!(back[2].arrives, Some(at));
    assert_eq!(back[1].arrives, back[2].departs);
    let whole = at - back[0].departs.unwrap();
    assert_eq!(whole, found[2].arrives.unwrap() - at);
}

// Criterion 4. On 2026-12-21 the sun sets at this place near 00:18 UTC of the 22nd and rises near
// 16:00.
#[test]
fn a_leg_with_a_moment_of_darkness_is_a_night_leg() {
    let day = legs(
        &line(),
        &departing("2026-12-21T18:00:00Z"),
        NightBegins::Sunset,
    )
    .unwrap();
    assert_eq!(night(&day), [false, false, false]);
    let dark = legs(
        &line(),
        &departing("2026-12-22T06:00:00Z"),
        NightBegins::Sunset,
    )
    .unwrap();
    assert_eq!(night(&dark), [true, true, true]);
    // The second leg sails into the dusk.
    let dusk = legs(
        &line(),
        &departing("2026-12-21T22:45:00Z"),
        NightBegins::Sunset,
    )
    .unwrap();
    assert_eq!(night(&dusk), [false, true, true]);
    // The second leg begins in the dark and ends in the light.
    let dawn = legs(
        &line(),
        &departing("2026-12-21T14:30:00Z"),
        NightBegins::Sunset,
    )
    .unwrap();
    assert_eq!(night(&dawn), [true, true, false]);
}

// Criterion 4: a night that falls within one long leg, both ends of which are by day.
#[test]
fn a_leg_over_a_whole_night_is_a_night_leg() {
    let long = [point(48.0, -122.6), point(48.0, -119.0)];
    let timing = RouteTiming::Departing {
        at: time("2026-12-21T23:00:00Z"),
        speed: 3.5,
    };
    let found = legs(&long, &timing, NightBegins::Sunset).unwrap();
    assert!(found[0].arrives.unwrap() - found[0].departs.unwrap() > 20 * HOUR);
    assert_eq!(night(&found), [true]);
}

// Criterion 5.
#[test]
fn with_no_timing_every_leg_is_a_night_leg_without_times() {
    let found = legs(&line(), &RouteTiming::Any, NightBegins::Sunset).unwrap();
    let none = CheckedLeg {
        departs: None,
        arrives: None,
        night: true,
        set: None,
    };
    assert_eq!(found, [none; 3]);
}

// Criterion 6.
#[test]
fn a_speed_or_a_time_that_is_not_allowed_is_refused() {
    let at = time("2026-12-21T18:00:00Z");
    for speed in [0.24, 50.1, f64::NAN, f64::INFINITY, -5.0, 0.0] {
        assert!(
            legs(
                &line(),
                &RouteTiming::Departing { at, speed },
                NightBegins::Sunset
            )
            .is_none()
        );
        assert!(
            legs(
                &line(),
                &RouteTiming::Arriving { at, speed },
                NightBegins::Sunset
            )
            .is_none()
        );
    }
    for speed in [0.25, 50.0] {
        assert!(
            legs(
                &line(),
                &RouteTiming::Departing { at, speed },
                NightBegins::Sunset
            )
            .is_some()
        );
    }
    for at in [-1, END, i64::MIN, i64::MAX] {
        assert!(
            legs(
                &line(),
                &RouteTiming::Departing { at, speed: 5.0 },
                NightBegins::Sunset
            )
            .is_none()
        );
        assert!(
            legs(
                &line(),
                &RouteTiming::Arriving { at, speed: 5.0 },
                NightBegins::Sunset
            )
            .is_none()
        );
    }
    // The end of the route would be outside the years.
    let late = RouteTiming::Departing {
        at: END - HOUR,
        speed: 5.0,
    };
    assert!(legs(&line(), &late, NightBegins::Sunset).is_none());
    let early = RouteTiming::Arriving {
        at: HOUR,
        speed: 5.0,
    };
    assert!(legs(&line(), &early, NightBegins::Sunset).is_none());
    // A line that the check refuses is not walked.
    let short = [point(48.0, -122.6)];
    assert!(legs(&short, &RouteTiming::Any, NightBegins::Sunset).is_none());
}

// Criterion 9. The sun sets near 00:18 UTC; civil twilight ends near 00:55.
#[test]
fn a_twilight_begins_the_night_later() {
    let nights = |at: &str, begins| night(&legs(&line(), &departing(at), begins).unwrap());
    let evening = "2026-12-21T21:40:00Z";
    assert_eq!(nights(evening, NightBegins::Sunset), [false, false, true]);
    for later in [
        NightBegins::CivilTwilight,
        NightBegins::NauticalTwilight,
        NightBegins::AstronomicalTwilight,
    ] {
        assert_eq!(nights(evening, later), [false, false, false], "{later:?}");
    }
    // Half an hour after sunset is in civil twilight; well after it, only the later two are light.
    let dusk = "2026-12-22T00:30:00Z";
    assert_eq!(nights(dusk, NightBegins::Sunset), [true, true, true]);
    assert_eq!(nights(dusk, NightBegins::NauticalTwilight)[0], false);
}
