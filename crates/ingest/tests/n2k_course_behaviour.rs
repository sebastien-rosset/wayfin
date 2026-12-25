//! SPEC-0085, held at the store while the mappings move (SPEC-0137): what one message cannot say alone.
//! A destination's name and time to go come from messages heard before, so they are replayed here in
//! sequence, at the edge of each rule.

use std::time::Duration;

use engine_api::{Monotonic, ReceivedCourse};
use ingest::mapping::Origin;
use ingest::mapping::n2k::Mapper;
use ingest::n2k::Message;
use ingest::n2k::pgn::definitions;
use navcore::store::{Config, Store};

#[path = "n2k_payloads/mod.rs"]
#[expect(dead_code, reason = "only its field setter is used here")]
mod n2k_payloads;
use n2k_payloads::set;

const GNSS_POSITION: u32 = 129_029;
const NAVIGATION_DATA: u32 = 129_284;
const ROUTE: u32 = 129_285;

/// Noon on day 20 000, and an arrival 100 s later.
const DAY: u64 = 20_000;
const NOON: u64 = 43_200;
const LATITUDE: f64 = 48.0;
const LONGITUDE: f64 = -122.0;
/// The length of a degree of latitude there.
const METRES_PER_DEGREE: f64 = 111_180.0;

/// Puts the raw value into a field of the number's layout, everything else staying "not available".
fn field(payload: &mut [u8], pgn: u32, id: &str, raw: u64) {
    let found = definitions(pgn)
        .iter()
        .flat_map(|definition| definition.fields)
        .find(|field| field.id == id);
    assert!(found.is_some(), "{pgn} has no field {id}");
    if let Some(found) = found {
        set(
            payload,
            usize::from(found.bit_offset),
            usize::from(found.bit_length),
            raw,
        );
    }
}

fn raw(value: f64, resolution: f64) -> u64 {
    ((value / resolution).round() as i64).cast_unsigned()
}

fn message(pgn: u32, source: u8, data: Vec<u8>) -> Message {
    Message {
        priority: 3,
        pgn,
        source,
        destination: None,
        time: None,
        data,
    }
}

/// A fix at noon. `method` 1 is a GNSS fix, 0 is none.
fn fix(source: u8, method: u64) -> Message {
    let mut p = vec![0xff; 43];
    field(&mut p, GNSS_POSITION, "date", DAY);
    field(&mut p, GNSS_POSITION, "time", NOON * 10_000);
    field(&mut p, GNSS_POSITION, "latitude", raw(LATITUDE, 1e-16));
    field(&mut p, GNSS_POSITION, "longitude", raw(LONGITUDE, 1e-16));
    field(&mut p, GNSS_POSITION, "method", method);
    message(GNSS_POSITION, source, p)
}

/// The leg to waypoint 2, arriving 100 s after noon.
fn navigation(source: u8) -> Message {
    let mut p = vec![0xff; 34];
    field(&mut p, NAVIGATION_DATA, "courseBearingReference", 0);
    field(&mut p, NAVIGATION_DATA, "etaDate", DAY);
    field(&mut p, NAVIGATION_DATA, "etaTime", (NOON + 100) * 10_000);
    field(&mut p, NAVIGATION_DATA, "destinationWaypointNumber", 2);
    field(
        &mut p,
        NAVIGATION_DATA,
        "destinationLatitude",
        raw(LATITUDE, 1e-7),
    );
    field(
        &mut p,
        NAVIGATION_DATA,
        "destinationLongitude",
        raw(LONGITUDE, 1e-7),
    );
    message(NAVIGATION_DATA, source, p)
}

/// A string with its length and its encoding (SPEC-0042).
fn string(text: &str) -> Vec<u8> {
    let mut v = vec![u8::try_from(text.len() + 2).unwrap_or(u8::MAX), 1];
    v.extend_from_slice(text.as_bytes());
    v
}

/// A route list of one waypoint, `north` metres north of the destination.
fn listed(source: u8, id: u16, name: &str, north: f64) -> Message {
    let mut p = vec![0xff; 9];
    field(&mut p, ROUTE, "nitems", 1);
    p.extend(string("Route"));
    p.push(0xff);
    p.extend(id.to_le_bytes());
    p.extend(string(name));
    let latitude = LATITUDE + north / METRES_PER_DEGREE;
    for degrees in [latitude, LONGITUDE] {
        p.extend(((degrees / 1e-7).round() as i32).to_le_bytes());
    }
    message(ROUTE, source, p)
}

/// The course after these messages, each said the given number of milliseconds after the start.
fn course(messages: &[(u64, Message)]) -> Option<ReceivedCourse> {
    let mut mapper = Mapper::new(Origin::new("bus"));
    let mut store = Store::new(Config::new());
    let mut last = Monotonic::ZERO;
    for (millis, message) in messages {
        last = Monotonic::from_millis(*millis);
        if let Some((sender, statement)) = mapper.course(message, last) {
            store.apply_course(last, &sender, statement);
        }
    }
    let now = last.plus(Duration::from_millis(1));
    store.tick(now);
    store.cell().load().received_course(now)
}

fn name(messages: &[(u64, Message)]) -> Option<String> {
    let course = course(messages)?;
    Some(course.destination?.value.name?.to_string())
}

fn time_to_go(messages: &[(u64, Message)]) -> Option<f64> {
    course(messages)?.time_to_go.map(|part| part.value)
}

#[test]
fn a_destination_is_named_by_a_waypoint_listed_within_100_metres_of_it() {
    let after = |list| name(&[(0, list), (100, navigation(8))]);
    assert_eq!(after(listed(8, 2, "Alki", 0.0)).as_deref(), Some("Alki"));
    assert_eq!(after(listed(8, 2, "Alki", 98.0)).as_deref(), Some("Alki"));
    assert_eq!(after(listed(8, 2, "Alki", 102.0)), None);
    // Another number, and another device's list.
    assert_eq!(after(listed(8, 3, "Alki", 0.0)), None);
    assert_eq!(after(listed(7, 2, "Alki", 0.0)), None);
}

#[test]
fn a_device_is_remembered_for_2048_waypoint_names_and_no_more() {
    for (before, expected) in [(2047, Some("Alki")), (2048, None)] {
        let mut messages: Vec<(u64, Message)> = (0..before)
            .map(|n: u16| (u64::from(n), listed(8, 100 + n, "Other", 0.0)))
            .collect();
        messages.push((3000, listed(8, 2, "Alki", 0.0)));
        messages.push((3100, navigation(8)));
        assert_eq!(name(&messages).as_deref(), expected, "after {before}");
    }
}

#[test]
fn a_time_to_go_needs_a_live_fix_at_most_five_seconds_old() {
    let after = |millis, method| time_to_go(&[(0, fix(8, method)), (millis, navigation(8))]);
    assert_eq!(after(0, 1), Some(100.0));
    assert_eq!(after(5000, 1), Some(95.0));
    assert_eq!(after(5001, 1), None);
    assert_eq!(after(0, 0), None);
    assert_eq!(time_to_go(&[(0, navigation(8))]), None);
}
