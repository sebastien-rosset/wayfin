//! SPEC-0072 and SPEC-0066, held at the store while the mappings move (SPEC-0137): how long an AIS
//! position stays live depends on what its station said, and a coarse or a second-hand position may not
//! replace a live one. Both show only over time, so the messages are replayed here, at the edge of each
//! rule.

use std::time::Duration;

use engine_api::{Freshness, Monotonic, Quality, SourceId, Target};
use ingest::mapping::ais::{Said, said_n2k};
use ingest::n2k::Message;
use ingest::n2k::pgn::definitions;
use navcore::store::{Config, Store};

#[path = "n2k_payloads/mod.rs"]
#[expect(dead_code, reason = "only its field setter is used here")]
mod n2k_payloads;
use n2k_payloads::set;

const CLASS_A: u32 = 129_038;
const CLASS_B: u32 = 129_039;
const CLASS_B_EXTENDED: u32 = 129_040;
const AID: u32 = 129_041;
const BASE_STATION: u32 = 129_793;
const AIRCRAFT: u32 = 129_798;
const LONG_RANGE: u32 = 129_813;

const SHIP: u64 = 211_000_001;
const BEACON: u64 = 972_000_001;
const KNOT: f64 = 1852.0 / 3600.0;

/// A position report of this PGN with these raw values; every other field is "not available", but for a
/// latitude, a longitude and a time stamp of a working receiver.
fn report(pgn: u32, fields: &[(&str, u64)]) -> Message {
    let definition = &definitions(pgn)[0];
    let bits = definition
        .fields
        .iter()
        .map(|field| usize::from(field.bit_offset) + usize::from(field.bit_length))
        .max()
        .unwrap_or_default();
    let mut data = vec![0xff; bits.div_ceil(8)];
    let mut put = |id: &str, raw: u64, needed: bool| {
        let found = definition.fields.iter().find(|field| field.id == id);
        assert!(found.is_some() || !needed, "{pgn} has no field {id}");
        if let Some(found) = found {
            set(
                &mut data,
                usize::from(found.bit_offset),
                usize::from(found.bit_length),
                raw,
            );
        }
    };
    put("userId", SHIP, true);
    put("latitude", 450_000_000, true);
    put("longitude", (-1_220_000_000_i64).cast_unsigned(), true);
    put("timeStamp", 30, false);
    for &(id, raw) in fields {
        put(id, raw, true);
    }
    Message {
        priority: 4,
        pgn,
        source: 43,
        destination: None,
        time: None,
        data,
    }
}

/// A speed over ground, in the 0.01 m/s of the bus.
fn sog(knots: f64) -> u64 {
    (knots * KNOT * 100.0).round() as u64
}

/// The station as the store holds it after these messages, each received the given number of seconds
/// after the start.
fn heard(mmsi: u64, messages: &[(u64, Message)]) -> Option<Target> {
    let mut store = Store::new(Config::new());
    let source = SourceId::new("bus");
    let mut last = Monotonic::ZERO;
    for (secs, message) in messages {
        last = Monotonic::from_secs(*secs);
        store.tick(last);
        let said = said_n2k(message);
        assert!(
            matches!(said, Some(Said::Target { .. })),
            "{}: {said:?}",
            message.pgn
        );
        if let Some(Said::Target { mmsi, report }) = said {
            store.apply_target(last, mmsi, &source, *report);
        }
    }
    // The list of targets is published at most about once a second.
    store.tick(last.plus(Duration::from_secs(2)));
    let mmsi = u32::try_from(mmsi).ok()?;
    store.cell().load().target(mmsi).cloned()
}

/// Whether the motion of the station is live that many milliseconds after the start.
fn live(target: &Target, millis: u64) -> bool {
    let motion = target.motion(Monotonic::from_millis(millis));
    assert!(motion.is_some(), "{} has no motion", target.mmsi());
    motion.is_some_and(|motion| motion.freshness == Freshness::Fresh)
}

/// The message stays live for exactly this many seconds.
fn stays_live_for(seconds: u64, mmsi: u64, message: Message, what: &str) {
    let target = heard(mmsi, &[(0, message)]);
    assert!(target.is_some(), "{what}: no target");
    if let Some(target) = target {
        assert!(live(&target, seconds * 1000), "{what}: {seconds} s");
        assert!(
            !live(&target, seconds * 1000 + 1),
            "{what}: after {seconds} s"
        );
    }
}

#[test]
fn a_class_a_position_is_live_as_long_as_its_status_and_speed_say() {
    // Status 0 is under way with an engine, 1 at anchor, 5 moored. 3 kn is the limit of lying still.
    for (status, speed, seconds) in [
        (0, sog(0.0), 60),
        (1, sog(0.0), 540),
        (5, sog(0.0), 540),
        (1, sog(3.0) - 1, 540),
        (1, sog(3.0) + 1, 60),
        (5, sog(3.0) + 1, 60),
        (1, 0xffff, 540),
        (0, 0xffff, 60),
    ] {
        let message = report(CLASS_A, &[("navStatus", status), ("sog", speed)]);
        stays_live_for(
            seconds,
            SHIP,
            message,
            &format!("status {status} sog {speed}"),
        );
    }
}

#[test]
fn a_class_b_position_is_live_as_long_as_its_speed_and_unit_say() {
    // Unit type 0 organises itself and reports more often above 14 kn; 1 is carrier sense.
    for (unit, speed, seconds) in [
        (0, sog(14.0) + 1, 60),
        (0, sog(14.0) - 1, 90),
        (1, sog(14.0) + 1, 90),
        (0, sog(2.0) + 1, 90),
        (0, sog(2.0) - 1, 540),
        (1, sog(2.0) - 1, 540),
        (0, 0xffff, 540),
    ] {
        let message = report(CLASS_B, &[("unitType", unit), ("sog", speed)]);
        stays_live_for(seconds, SHIP, message, &format!("unit {unit} sog {speed}"));
    }
    for (speed, seconds) in [
        (sog(14.0) + 1, 60),
        (sog(14.0) - 1, 90),
        (sog(2.0) - 1, 540),
    ] {
        let message = report(CLASS_B_EXTENDED, &[("sog", speed)]);
        stays_live_for(seconds, SHIP, message, &format!("extended sog {speed}"));
    }
}

#[test]
fn the_other_stations_have_their_own_intervals() {
    stays_live_for(540, SHIP, report(AID, &[]), "aid to navigation");
    stays_live_for(60, SHIP, report(AIRCRAFT, &[]), "aircraft");
    stays_live_for(60, SHIP, report(BASE_STATION, &[("messageId", 4)]), "base");
    stays_live_for(
        540,
        SHIP,
        report(LONG_RANGE, &[("positionLatency", 0)]),
        "long range",
    );
}

#[test]
fn a_distress_beacon_is_live_for_three_minutes_whatever_it_says() {
    for (pgn, fields) in [
        (CLASS_A, vec![("navStatus", 1), ("sog", sog(0.0))]),
        (CLASS_B, vec![("sog", sog(0.0))]),
    ] {
        let mut fields = fields;
        fields.push(("userId", BEACON));
        stays_live_for(180, BEACON, report(pgn, &fields), &format!("{pgn}"));
    }
}

/// A class A position under way, at 45 N.
fn under_way() -> Message {
    report(CLASS_A, &[("navStatus", 0), ("sog", sog(5.0))])
}

/// The latitude, in degrees, that the store holds for the ship after these messages.
fn latitude(messages: &[(u64, Message)]) -> Option<f64> {
    let target = heard(SHIP, messages)?;
    let motion = target.motion(Monotonic::ZERO)?;
    Some(motion.group.value.position?.latitude_degrees().round())
}

#[test]
fn a_coarse_or_an_answered_position_replaces_only_a_position_that_is_not_live() {
    // 46 N, so that it shows which one is held.
    let long_range = report(
        LONG_RANGE,
        &[("latitude", 460_000_000), ("positionLatency", 0)],
    );
    let answer = report(
        BASE_STATION,
        &[("latitude", 460_000_000), ("messageId", 11)],
    );
    for later in [long_range, answer] {
        let what = later.pgn;
        let while_live = latitude(&[(0, under_way()), (60, later.clone())]);
        assert_eq!(while_live, Some(45.0), "{what}");
        let once_stale = latitude(&[(0, under_way()), (61, later)]);
        assert_eq!(once_stale, Some(46.0), "{what}");
    }
}

#[test]
fn a_position_that_was_not_measured_now_is_not_taken_as_good() {
    // Time stamps: 61 is typed in by hand, 62 is dead reckoning, 63 says the receiver is not working.
    let of = |time_stamp| heard(SHIP, &[(0, report(CLASS_B, &[("timeStamp", time_stamp)]))]);
    for (time_stamp, quality) in [
        (30, Quality::Good),
        (61, Quality::Suspect),
        (62, Quality::Suspect),
    ] {
        let target = of(time_stamp);
        let motion = target.as_ref().and_then(|t| t.motion(Monotonic::ZERO));
        assert_eq!(
            motion.map(|motion| motion.group.quality),
            Some(quality),
            "{time_stamp}"
        );
    }
    // A receiver that is not working keeps no position in the motion.
    let target = of(63);
    let motion = target.as_ref().and_then(|t| t.motion(Monotonic::ZERO));
    assert_eq!(
        motion.map(|motion| (motion.group.value.position, motion.group.quality)),
        Some((None, Quality::Suspect))
    );
}
