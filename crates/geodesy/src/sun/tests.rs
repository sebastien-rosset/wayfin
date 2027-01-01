//! SPEC-0197, criterion 1.

#![allow(clippy::unwrap_used)]

use proptest::prelude::*;

use super::*;

/// The height of the sun at the place and time by the NOAA algorithm as the `astral` library
/// computes it, without refraction.
const ALMANAC: [(f64, f64, i64, f64); 6] = [
    (48.5, -122.6, 1_782_015_000_000, -0.064),
    (48.5, -122.6, 1_797_876_000_000, 12.523),
    (-33.85, 151.2, 1_805_095_800_000, 8.318),
    (69.6, 18.9, 1_782_082_800_000, 3.07),
    (0.0, 0.0, 1_916_373_600_000, 1.883),
    (51.5, 0.0, 946_728_000_000, 15.464),
];

#[test]
fn the_sun_is_where_an_almanac_has_it() {
    for (latitude, longitude, millis, expected) in ALMANAC {
        let at = Position::from_degrees(latitude, longitude).unwrap();
        let found = elevation(at, millis).degrees();
        assert!(
            (found - expected).abs() < 0.1,
            "{latitude} {longitude} {millis}: {found} for {expected}"
        );
    }
}

const HOUR: i64 = 3_600_000;

fn position(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

// SPEC-0304, criteria 1 and 2: each crossing is where the height is the one asked, rising or
// setting as it says.
#[test]
fn a_crossing_is_at_the_height_asked() {
    // 2027-01-01 00:00 UTC.
    let from = 1_798_761_600_000;
    for latitude in [-66.0, -33.0, 0.0, 48.5, 66.6, 89.0] {
        let at = position(latitude, -122.6);
        let height = Angle::from_radians((-0.833_f64).to_radians());
        for crossing in crossings(at, from, from + 366 * 24 * HOUR, height) {
            let before = elevation(at, crossing.millis - 60_000).degrees();
            let after = elevation(at, crossing.millis + 60_000).degrees();
            let there = elevation(at, crossing.millis).degrees();
            assert!((there + 0.833).abs() < 0.01, "{latitude}: {there}");
            assert_eq!(after > before, crossing.rising, "{latitude}: {crossing:?}");
        }
    }
}

// SPEC-0304, criteria 1 and 4: a sun that only just goes under a height, for minutes, is found.
#[test]
fn a_height_only_just_reached_is_not_missed() {
    let at = position(65.7, 0.0);
    // 2027-06-21 00:00 UTC, about the lowest of the sun that night.
    let midnight = 1_813_536_000_000;
    let lowest = (-60..=60)
        .map(|minute| elevation(at, midnight + minute * 60_000).degrees())
        .fold(90.0, f64::min);
    let height = Angle::from_radians((lowest + 0.001).to_radians());
    let found = crossings(at, midnight - 2 * HOUR, midnight + 2 * HOUR, height);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(!found[0].rising && found[1].rising);
    assert!(found[1].millis - found[0].millis < 20 * 60_000, "{found:?}");
}

// SPEC-0304, criterion 5.
#[test]
fn a_span_in_parts_has_the_crossings_of_the_whole() {
    let at = position(69.65, 18.96);
    let height = Angle::from_radians((-6.0_f64).to_radians());
    let from = 1_798_761_600_000;
    let end = from + 200 * 24 * HOUR;
    let whole = crossings(at, from, end, height);
    let mut parts = Vec::new();
    let mut start = from;
    while start <= end {
        let stop = (start + 7 * HOUR).min(end);
        parts.extend(crossings(at, start, stop, height));
        start = stop + 1;
    }
    assert_eq!(parts.len(), whole.len());
    for (part, whole) in parts.iter().zip(&whole) {
        assert!((part.millis - whole.millis).abs() <= 1_000 && part.rising == whole.rising);
    }
}

// SPEC-0304, criterion 1: a crossing at an end of the span is of it.
#[test]
fn a_crossing_at_an_end_is_found() {
    let at = position(48.5, -122.6);
    let height = Angle::from_radians(0.0);
    let from = 1_798_761_600_000;
    let whole = crossings(at, from, from + 48 * HOUR, height);
    let (first, last) = (whole[0], whole[3]);
    assert_eq!(crossings(at, first.millis, last.millis, height), whole[..4]);
    assert_eq!(crossings(at, first.millis, first.millis, height), [first]);
    assert_eq!(crossings(at, last.millis, last.millis, height), [last]);
}

// SPEC-0304, criterion 6: nothing from a span that is backwards.
#[test]
fn a_backwards_span_has_no_crossings() {
    let height = Angle::from_radians(0.0);
    assert!(crossings(position(0.0, 0.0), HOUR, 0, height).is_empty());
}

proptest! {
    // SPEC-0304, criterion 1: in order, inside the span, rising and setting in turn.
    #[test]
    fn crossings_are_in_order_within_the_span(
        latitude in -90.0..=90.0_f64,
        longitude in -180.0..=180.0_f64,
        from in 0..4_000_000_000_000_i64,
        span in 0..(40 * 24 * HOUR),
        degrees in -20.0..=20.0_f64,
    ) {
        let height = Angle::from_radians(degrees.to_radians());
        let found = crossings(position(latitude, longitude), from, from + span, height);
        prop_assert!(found.iter().all(|c| (from..=from + span).contains(&c.millis)));
        prop_assert!(found
            .windows(2)
            .all(|pair| pair[0].millis < pair[1].millis && pair[0].rising != pair[1].rising));
    }
}

/// The crossings found by looking every five seconds, as (time, rising).
fn looked_for(at: Position, from: i64, to: i64, height: Angle) -> Vec<(i64, bool)> {
    let above = |millis| elevation(at, millis).radians() >= height.radians();
    let mut found = Vec::new();
    let mut before = above(from - 1);
    let mut millis = from;
    while millis <= to {
        let now = above(millis);
        if now != before {
            found.push((millis, now));
        }
        before = now;
        millis += 5_000;
    }
    found
}

// SPEC-0304, criteria 1 and 4: a sun that only just passes a height, over the top of its day or
// under the bottom, wherever the turn lies between the hours looked at and the ends of the span.
#[test]
fn a_turn_is_found_wherever_it_lies() {
    for (latitude, longitude) in [(-70.0, 100.0), (-20.0, -35.0), (48.5, -122.6), (65.7, 0.0)] {
        let at = position(latitude, longitude);
        for day in [10, 100, 200, 300] {
            // 2027-01-01 00:00 UTC and `day` days.
            let start = 1_798_761_600_000 + day * 24 * HOUR;
            let samples = (0..24 * 360).map(|n| start + n * 10_000);
            let height_at = |millis: &i64| elevation(at, *millis).radians();
            let by_height = |a: &i64, b: &i64| height_at(a).total_cmp(&height_at(b));
            let highest = samples.clone().max_by(by_height).unwrap();
            let lowest = samples.min_by(by_height).unwrap();
            for (turn, inside) in [(highest, -0.002_f64), (lowest, 0.002)] {
                let height = Angle::from_radians(height_at(&turn) + inside.to_radians());
                for (before, after) in [
                    (3 * HOUR, 3 * HOUR),
                    (2 * HOUR + 1_020_000, 2 * HOUR),
                    (HOUR + 2_460_000, HOUR),
                    (1_200_000, 5 * HOUR),
                    (5 * HOUR, 1_200_000),
                    (900_000, 900_000),
                    (4 * HOUR, -600_000),
                    (-600_000, 4 * HOUR),
                ] {
                    let (from, to) = (turn - before, turn + after);
                    let found = crossings(at, from, to, height);
                    let expected = looked_for(at, from, to, height);
                    assert_eq!(
                        found.len(),
                        expected.len(),
                        "{latitude} {day} {inside} {before} {after}: {found:?} {expected:?}"
                    );
                    for (found, expected) in found.iter().zip(&expected) {
                        assert_eq!(found.rising, expected.1);
                        assert!(
                            (found.millis - expected.0).abs() <= 5_000,
                            "{latitude} {day}: {found:?} {expected:?}"
                        );
                    }
                }
            }
        }
    }
}
