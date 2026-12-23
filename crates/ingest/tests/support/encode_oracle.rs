//! What must hold when a decoded output sentence is written again (SPEC-0022 criterion 10). Shared by the
//! fuzz target `encode_roundtrip` and `tests/encode_roundtrip.rs`.

use geodesy::{Angle, Position};
use ingest::nmea0183::parse::{
    Bearing, CrossTrack, Sentence, Talker, UtcTime, Validity, WaypointBearingData, parse,
};
use ingest::nmea0183::{encode, validate};

const MILE: f64 = 1852.0;
const KNOT: f64 = MILE / 3600.0;

/// Writes `sentence` as a plotter would, if it is one of the outputs and may be written, and checks what
/// was written: valid, short enough, the same values to the precision of the sentence, and the same text
/// when it is written once more. Gives the text; panics where a rule does not hold.
pub fn check(sentence: &Sentence) -> Option<String> {
    let written = write(sentence)?;
    assert!(written.len() <= encode::MAX_OUTPUT_LEN, "{written}");
    assert!(validate(&written).is_ok(), "{written}");
    let again = parse(&written).unwrap_or_else(|e| panic!("{written}: {e:?}"));
    assert!(same(sentence, &again), "{sentence:?} became {written}");
    assert_eq!(write(&again).as_deref(), Some(written.as_str()));
    Some(written)
}

fn write(sentence: &Sentence) -> Option<String> {
    let talker = Talker::ECDIS;
    match sentence {
        Sentence::Apb(s) => encode::apb(talker, s),
        Sentence::Rmb(s) => encode::rmb(talker, s),
        Sentence::Xte(s) => encode::xte(talker, s),
        Sentence::Bwc(s) => encode::bwc(talker, s),
        Sentence::Bwr(s) => encode::bwr(talker, s),
        Sentence::Bod(s) => encode::bod(talker, s),
        Sentence::Wpl(s) => encode::wpl(talker, s),
        _ => return None,
    }
    .ok()
}

/// Whether two sentences have the same type and values, apart from the talker and the rounding.
pub fn same(a: &Sentence, b: &Sentence) -> bool {
    match (a, b) {
        (Sentence::Apb(a), Sentence::Apb(b)) => both(&a.status, &b.status, |a, b| {
            optional(a.cross_track, b.cross_track, cross_track)
                && a.arrival_circle_entered == b.arrival_circle_entered
                && a.perpendicular_passed == b.perpendicular_passed
                && optional(
                    a.bearing_origin_to_destination,
                    b.bearing_origin_to_destination,
                    bearing,
                )
                && a.destination == b.destination
                && optional(a.bearing_to_destination, b.bearing_to_destination, bearing)
                && optional(a.heading_to_steer, b.heading_to_steer, bearing)
                && a.mode == b.mode
        }),
        (Sentence::Rmb(a), Sentence::Rmb(b)) => both(&a.status, &b.status, |a, b| {
            optional(a.cross_track, b.cross_track, cross_track)
                && a.origin == b.origin
                && a.destination == b.destination
                && optional(a.destination_position, b.destination_position, position)
                && optional(a.range, b.range, distance)
                && optional(a.bearing, b.bearing, angle)
                && optional(a.closing_velocity, b.closing_velocity, speed)
                && a.arrival == b.arrival
                && a.mode == b.mode
        }),
        (Sentence::Xte(a), Sentence::Xte(b)) => both(&a.status, &b.status, |a, b| {
            optional(a.cross_track, b.cross_track, cross_track) && a.mode == b.mode
        }),
        (Sentence::Bwc(a), Sentence::Bwc(b)) => both(&a.status, &b.status, waypoint),
        (Sentence::Bwr(a), Sentence::Bwr(b)) => both(&a.status, &b.status, waypoint),
        (Sentence::Bod(a), Sentence::Bod(b)) => {
            optional(a.bearing_true, b.bearing_true, angle)
                && optional(a.bearing_magnetic, b.bearing_magnetic, angle)
                && a.destination == b.destination
                && a.origin == b.origin
        }
        (Sentence::Wpl(a), Sentence::Wpl(b)) => {
            optional(a.position, b.position, position) && a.name == b.name
        }
        _ => false,
    }
}

fn both<T>(a: &Validity<T>, b: &Validity<T>, same: impl Fn(&T, &T) -> bool) -> bool {
    matches!((a, b), (Validity::Valid(a), Validity::Valid(b)) if same(a, b))
}

fn optional<T>(a: Option<T>, b: Option<T>, same: impl Fn(T, T) -> bool) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => same(a, b),
        _ => false,
    }
}

/// Within half of the last digit written, with room for the arithmetic on a large number.
fn near(a: f64, b: f64, half_step: f64) -> bool {
    (a - b).abs() <= half_step * 1.001 + a.abs() * 1e-12
}

/// Thousandths of a nautical mile.
fn distance(a: f64, b: f64) -> bool {
    near(a, b, 0.0005 * MILE)
}

/// Tenths of a knot.
fn speed(a: f64, b: f64) -> bool {
    near(a, b, 0.05 * KNOT)
}

/// Tenths of a degree, across north.
fn angle(a: Angle, b: Angle) -> bool {
    let turn = (a.degrees() - b.degrees()).rem_euclid(360.0);
    near(turn.min(360.0 - turn), 0.0, 0.05)
}

fn bearing(a: Bearing, b: Bearing) -> bool {
    a.reference == b.reference && angle(a.angle, b.angle)
}

fn cross_track(a: CrossTrack, b: CrossTrack) -> bool {
    distance(a.distance, b.distance) && a.steer == b.steer
}

/// Ten-thousandths of a minute; 180 degrees east is 180 degrees west.
fn position(a: Position, b: Position) -> bool {
    let step = 0.00005 / 60.0;
    let turn = (a.longitude_degrees() - b.longitude_degrees()).rem_euclid(360.0);
    near(a.latitude_degrees(), b.latitude_degrees(), step) && turn.min(360.0 - turn) <= step * 1.001
}

/// Hundredths of a second, across midnight.
fn time(a: UtcTime, b: UtcTime) -> bool {
    let seconds = |t: UtcTime| f64::from(t.hour) * 3600.0 + f64::from(t.minute) * 60.0 + t.second;
    let turn = (seconds(a) - seconds(b)).rem_euclid(86_400.0);
    turn.min(86_400.0 - turn) <= 0.005 * 1.001
}

fn waypoint(a: &WaypointBearingData, b: &WaypointBearingData) -> bool {
    optional(a.time, b.time, time)
        && optional(a.position, b.position, position)
        && optional(a.bearing_true, b.bearing_true, angle)
        && optional(a.bearing_magnetic, b.bearing_magnetic, angle)
        && optional(a.distance, b.distance, distance)
        && a.waypoint == b.waypoint
        && a.mode == b.mode
}
