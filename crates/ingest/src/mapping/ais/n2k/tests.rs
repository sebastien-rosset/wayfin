//! Tests for SPEC-0072. Payloads are built from the vendored layouts (`pgn::definitions`).

use engine_api::{BeaconState, Fix, Kind, Size, TurnRate};
use navcore::targets::KindReport;
use navcore::targets::Replaces;
use navcore::targets::TargetReport;
use proptest::prelude::*;

use super::*;
use crate::n2k::pgn::definitions;

const PGNS: [u32; 8] = [
    129_038, 129_039, 129_040, 129_041, 129_793, 129_794, 129_809, 129_810,
];
const SHIP: u32 = 211_000_001;

/// A payload that starts with every field "unknown".
struct Payload {
    pgn: u32,
    data: Vec<u8>,
}

impl Payload {
    /// From this ship.
    fn new(pgn: u32) -> Self {
        let bits = definitions(pgn)[0]
            .fields
            .iter()
            .map(|f| usize::from(f.bit_offset) + usize::from(f.bit_length))
            .max()
            .unwrap();
        let mut p = Self {
            pgn,
            data: vec![0xff; bits.div_ceil(8)],
        };
        for f in definitions(pgn)[0].fields {
            if let Some(unknown) = f.unknown {
                p.raw(f.id, unknown as u64);
            }
        }
        p.raw("userId", SHIP.into());
        p
    }

    fn raw(&mut self, id: &str, value: u64) -> &mut Self {
        let f = definitions(self.pgn)[0]
            .fields
            .iter()
            .find(|f| f.id == id)
            .unwrap_or_else(|| panic!("{} has no field {id}", self.pgn));
        for i in 0..usize::from(f.bit_length) {
            let at = usize::from(f.bit_offset) + i;
            if (value >> i) & 1 == 1 {
                self.data[at / 8] |= 1 << (at % 8);
            } else {
                self.data[at / 8] &= !(1 << (at % 8));
            }
        }
        self
    }

    fn set(&mut self, id: &str, value: f64) -> &mut Self {
        let f = definitions(self.pgn)[0]
            .fields
            .iter()
            .find(|f| f.id == id)
            .unwrap();
        let raw = ((value - f.offset) / f.resolution).round() as i64;
        self.raw(id, raw as u64)
    }

    /// A text of fixed length.
    fn text(&mut self, id: &str, text: &str) -> &mut Self {
        let f = definitions(self.pgn)[0]
            .fields
            .iter()
            .find(|f| f.id == id)
            .unwrap();
        let start = usize::from(f.bit_offset) / 8;
        let field = &mut self.data[start..start + usize::from(f.bit_length) / 8];
        field.fill(b'@');
        field[..text.len()].copy_from_slice(text.as_bytes());
        self
    }

    fn message(&self) -> Message {
        Message {
            pgn: self.pgn,
            priority: 4,
            source: 43,
            destination: None,
            time: None,
            data: self.data.clone(),
        }
    }

    fn report(&self) -> TargetReport {
        match said_n2k(&self.message()) {
            Some(Said::Target { mmsi, report }) => {
                assert_eq!(mmsi, SHIP);
                *report
            }
            other => panic!("{}: {other:?}", self.pgn),
        }
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

/// A position report at 45 N 122 W making 5 m/s on 1.5 rad.
fn moving(pgn: u32) -> Payload {
    let mut p = Payload::new(pgn);
    p.set("latitude", 45.0)
        .set("longitude", -122.0)
        .set("cog", 1.5)
        .set("sog", 5.0)
        .raw("timeStamp", 30)
        .raw("positionAccuracy", 1);
    p
}

// Criterion 1.
#[test]
fn a_class_a_position_fills_the_motion() {
    let mut p = moving(129_038);
    p.set("heading", 1.6)
        .set("rateOfTurn", 0.01)
        .raw("navStatus", 0);
    let report = p.report();
    assert_eq!(report.kind, Some(KindReport::Is(Kind::ClassA)));
    let motion = report.motion.expect("motion");
    assert_eq!(
        (motion.outdated, motion.replaces),
        (false, Replaces::Always)
    );
    let m = motion.motion;
    let position = m.position.expect("position");
    assert!(close(position.latitude_degrees(), 45.0));
    assert!(close(position.longitude_degrees(), -122.0));
    assert!(close(m.speed.unwrap(), 5.0));
    assert!(close(m.course.unwrap().radians(), 1.5));
    assert!(close(m.heading.unwrap().radians(), 1.6));
    assert!(matches!(m.turn_rate, Some(TurnRate::Rate(r)) if close(r, 0.01)));
    assert!(m.status.is_some());
    assert_eq!((m.fix, m.high_accuracy), (Some(Fix::Live), true));
    assert_eq!(m.fresh_for.as_secs(), 60);
    // At anchor and not moving: every three minutes.
    p.set("sog", 0.0).raw("navStatus", 1);
    assert_eq!(p.report().motion.unwrap().motion.fresh_for.as_secs(), 540);
}

#[test]
fn class_b_positions_fill_the_motion_with_their_interval() {
    let mut p = moving(129_039);
    let report = p.report();
    assert_eq!(report.kind, Some(KindReport::Is(Kind::ClassB)));
    assert_eq!(report.motion.unwrap().motion.fresh_for.as_secs(), 90);
    // 8 m/s is above 14 knots. The unit type is one bit, 0 for self-organising.
    p.set("sog", 8.0).raw("unitType", 0);
    assert_eq!(p.report().motion.unwrap().motion.fresh_for.as_secs(), 60);
    p.raw("unitType", 1);
    assert_eq!(p.report().motion.unwrap().motion.fresh_for.as_secs(), 90);
    assert_eq!(report.data, None);
}

#[test]
fn an_extended_class_b_report_adds_name_type_and_size() {
    let mut p = moving(129_040);
    p.text("name", "TERN")
        .raw("typeOfShip", 36)
        .set("length", 12.0)
        .set("beam", 4.0)
        .set("positionReferenceFromBow", 3.0)
        .set("positionReferenceFromStarboard", 1.0);
    let report = p.report();
    assert_eq!(report.kind, Some(KindReport::Is(Kind::ClassB)));
    assert!(report.motion.is_some());
    assert_eq!(report.name.unwrap().as_deref(), Some("TERN"));
    let data = report.data.unwrap();
    assert!(!data.has_call_sign);
    assert_eq!(data.data.ship_type, Some(36));
    assert_eq!(
        data.data.size,
        Some(Size::Dimensions {
            to_bow: 3,
            to_stern: 9,
            to_port: 3,
            to_starboard: 1
        })
    );
}

#[test]
fn an_aid_to_navigation_report_fills_the_aid() {
    let mut p = Payload::new(129_041);
    p.set("latitude", 45.0)
        .set("longitude", -122.0)
        .raw("timeStamp", 30)
        .raw("atonType", 14)
        .raw("offPositionIndicator", 1)
        .raw("virtualAtonFlag", 0);
    let report = p.report();
    assert_eq!(report.kind, Some(KindReport::Is(Kind::AidToNavigation)));
    assert_eq!(report.motion.unwrap().motion.fresh_for.as_secs(), 540);
    let aid = report.aid.unwrap();
    assert_eq!(
        (aid.aid_type, aid.off_position, aid.virtual_aid),
        (14, Some(true), Some(false))
    );
    assert!(report.data.unwrap().has_call_sign);
}

#[test]
fn a_base_station_report_and_its_answer_differ() {
    let mut p = Payload::new(129_793);
    p.set("latitude", 45.0)
        .set("longitude", -122.0)
        .raw("messageId", 4);
    let report = p.report();
    assert_eq!(report.kind, Some(KindReport::Is(Kind::BaseStation)));
    assert_eq!(report.motion.unwrap().replaces, Replaces::Always);
    p.raw("messageId", 11);
    let answer = p.report();
    assert_eq!(answer.kind, None);
    assert_eq!(answer.motion.unwrap().replaces, Replaces::NotFresh);
}

#[test]
fn class_a_static_data_fills_name_data_and_voyage() {
    let mut p = Payload::new(129_794);
    p.text("name", "OSPREY")
        .text("callsign", "DABC")
        .text("destination", "SAUSALITO")
        .raw("imoNumber", 9_000_001)
        .raw("typeOfShip", 70)
        // 2023-03-15, 13:45.
        .raw("etaDate", 19_431)
        .set("etaTime", 49_500.0)
        .set("draft", 2.5);
    let report = p.report();
    assert_eq!(report.kind, Some(KindReport::Perhaps(Kind::ClassA)));
    assert_eq!(report.motion, None);
    assert_eq!(report.name.unwrap().as_deref(), Some("OSPREY"));
    let data = report.data.unwrap();
    assert!(data.has_call_sign);
    assert_eq!(data.data.call_sign.as_deref(), Some("DABC"));
    assert_eq!(
        (data.data.imo, data.data.ship_type, data.data.size),
        (Some(9_000_001), Some(70), None)
    );
    let voyage = report.voyage.unwrap();
    assert_eq!(voyage.destination.as_deref(), Some("SAUSALITO"));
    let eta = voyage.arrival;
    assert_eq!(
        (eta.month, eta.day, eta.hour, eta.minute),
        (Some(3), Some(15), Some(13), Some(45))
    );
    assert!(close(voyage.draught.unwrap(), 2.5));
}

// Criterion 3.
#[test]
fn eta_dates_around_month_and_leap_day_ends() {
    for (days, month, day) in [
        (0, 1, 1),
        (58, 2, 28),
        (59, 3, 1),
        (11_016, 2, 29),
        (19_722, 12, 31),
        (19_723, 1, 1),
        (19_782, 2, 29),
    ] {
        let mut p = Payload::new(129_794);
        p.raw("etaDate", days);
        let eta = p.report().voyage.unwrap().arrival;
        assert_eq!((eta.month, eta.day), (Some(month), Some(day)), "{days}");
        assert_eq!((eta.hour, eta.minute), (None, None));
    }
}

#[test]
fn the_size_depends_on_what_the_bus_gives() {
    let size = |fields: &[(&str, f64)]| {
        let mut p = Payload::new(129_810);
        for &(id, value) in fields {
            p.set(id, value);
        }
        p.report().data.unwrap().data.size
    };
    let of = |to_bow, to_stern, to_port, to_starboard| {
        Some(Size::Dimensions {
            to_bow,
            to_stern,
            to_port,
            to_starboard,
        })
    };
    const BOW: &str = "positionReferenceFromBow";
    const SIDE: &str = "positionReferenceFromStarboard";
    assert_eq!(
        size(&[("length", 12.0), ("beam", 4.0), (BOW, 3.0), (SIDE, 1.0)]),
        of(3, 9, 3, 1)
    );
    // No offsets, or ones outside the boat: the reference point is unknown.
    assert_eq!(size(&[("length", 12.0), ("beam", 4.0)]), of(0, 12, 0, 4));
    assert_eq!(
        size(&[("length", 12.0), ("beam", 4.0), (BOW, 13.0), (SIDE, 1.0)]),
        of(0, 12, 0, 4)
    );
    assert_eq!(
        size(&[("length", 12.0), ("beam", 4.0), (BOW, 3.0), (SIDE, 5.0)]),
        of(0, 12, 0, 4)
    );
    assert_eq!(size(&[("length", 12.0)]), None);
    assert_eq!(size(&[("length", 0.0), ("beam", 0.0)]), None);
}

#[test]
fn class_b_static_parts_and_a_mother_ship() {
    let mut a = Payload::new(129_809);
    a.text("name", "PUFFIN");
    let report = a.report();
    assert_eq!(report.name.unwrap().as_deref(), Some("PUFFIN"));
    assert_eq!((report.data, report.kind), (None, None));
    let mut b = Payload::new(129_810);
    b.text("callsign", "WXY")
        .raw("mothershipUserId", 211_000_002);
    let data = b.report().data.unwrap();
    assert!(data.has_call_sign);
    assert_eq!(data.data.call_sign.as_deref(), Some("WXY"));
    // An auxiliary craft has an MMSI that starts with 98.
    b.raw("userId", 982_110_001);
    let Some(Said::Target { report, .. }) = said_n2k(&b.message()) else {
        panic!("target");
    };
    assert_eq!(
        report.data.unwrap().data.size,
        Some(Size::MotherShip(211_000_002))
    );
}

#[test]
fn a_distress_beacon_position_is_fresh_for_three_minutes() {
    let mut p = moving(129_038);
    p.raw("userId", 970_000_001).raw("navStatus", 14);
    let Some(Said::Target { report, .. }) = said_n2k(&p.message()) else {
        panic!("target");
    };
    assert_eq!(report.motion.unwrap().motion.fresh_for.as_secs(), 180);
    assert_eq!(report.beacon, None::<BeaconState>);
}

// Criterion 2.
#[test]
fn an_own_transmission_is_not_a_target() {
    for code in [2, 3, 4] {
        for pgn in [129_038, 129_039, 129_040] {
            let mut p = moving(pgn);
            p.raw("aisTransceiverInformation", code);
            assert_eq!(
                said_n2k(&p.message()),
                Some(Said::OwnMmsi(SHIP)),
                "{pgn} {code}"
            );
        }
        for pgn in [129_041, 129_793, 129_794, 129_809, 129_810] {
            let mut p = Payload::new(pgn);
            p.raw("aisTransceiverInformation", code);
            assert_eq!(said_n2k(&p.message()), Some(Said::Nothing), "{pgn} {code}");
        }
    }
    for code in [0, 1, 5, 31] {
        let mut p = moving(129_038);
        p.raw("aisTransceiverInformation", code);
        assert!(
            matches!(said_n2k(&p.message()), Some(Said::Target { .. })),
            "{code}"
        );
    }
}

#[test]
fn no_mmsi_and_no_ais_say_nothing() {
    for pgn in PGNS {
        assert!(is_ais(pgn), "{pgn}");
        let mut p = Payload::new(pgn);
        p.raw("userId", u64::from(u32::MAX));
        assert_eq!(said_n2k(&p.message()), None, "{pgn}");
    }
    assert!(!is_ais(129_025));
    let mut other = Payload::new(129_038).message();
    other.pgn = 129_025;
    assert_eq!(said_n2k(&other), None);
}

proptest! {
    // Criterion 5.
    #[test]
    fn no_payload_panics(pgn in prop::sample::select(PGNS.to_vec()), data in prop::collection::vec(any::<u8>(), 0..256)) {
        let _ = said_n2k(&Message { pgn, priority: 4, source: 1, destination: None, time: None, data });
    }
}

// Criterion 1: every field of the motion, for each message that reports a ship under way.
#[test]
fn every_ship_report_carries_its_whole_motion() {
    for (pgn, heading) in [(129_039, "heading"), (129_040, "trueHeading")] {
        let mut p = moving(pgn);
        p.set(heading, 1.6);
        let m = p.report().motion.unwrap().motion;
        assert!(close(m.position.unwrap().latitude_degrees(), 45.0), "{pgn}");
        assert!(close(m.speed.unwrap(), 5.0), "{pgn}");
        assert!(close(m.course.unwrap().radians(), 1.5), "{pgn}");
        assert!(close(m.heading.unwrap().radians(), 1.6), "{pgn}");
        assert_eq!((m.fix, m.high_accuracy), (Some(Fix::Live), true), "{pgn}");
        p.raw("positionAccuracy", 0);
        assert!(!p.report().motion.unwrap().motion.high_accuracy, "{pgn}");
    }
}

#[test]
fn beacons_and_stations_carry_their_position_and_accuracy() {
    for pgn in [129_041, 129_793] {
        let mut p = Payload::new(pgn);
        p.set("latitude", 45.0)
            .set("longitude", -122.0)
            .raw("positionAccuracy", 1);
        if pgn == 129_041 {
            p.raw("timeStamp", 30)
                .set("lengthDiameter", 6.0)
                .set("beamDiameter", 4.0);
        }
        let report = p.report();
        let m = report.motion.unwrap().motion;
        assert!(close(m.position.unwrap().latitude_degrees(), 45.0), "{pgn}");
        assert!(m.high_accuracy, "{pgn}");
        assert_eq!(m.fix, (pgn == 129_041).then_some(Fix::Live), "{pgn}");
        if pgn == 129_041 {
            assert!(report.data.unwrap().data.size.is_some());
        }
        p.raw("positionAccuracy", 0);
        assert!(!p.report().motion.unwrap().motion.high_accuracy, "{pgn}");
    }
}

#[test]
fn a_draught_of_zero_is_not_given() {
    let mut p = Payload::new(129_794);
    p.set("draft", 0.0);
    assert_eq!(p.report().voyage.unwrap().draught, None);
}

// ---- SPEC-0080: the other AIS messages

use crate::mapping::ais::said;
use crate::nmea0183::ais::{
    Addressed, AddressedSafety, AisMessage, Header, LongRange, SafetyBroadcast, SarAircraft,
    TimeStamp,
};
use crate::nmea0183::parse::Talker;

const OTHERS: [u32; 4] = [129_798, 129_801, 129_802, 129_813];
const MOB: u32 = 972_000_001;

fn header(message_type: u8, mmsi: u32) -> Header {
    Header {
        message_type,
        repeat: 0,
        mmsi: Mmsi(mmsi),
    }
}

/// What the NMEA 0183 message tells the store.
fn said_0183(message: &AisMessage) -> Option<Said> {
    Some(said(message, false, Talker::new("AI").expect("a talker")))
}

/// A payload of the given length, with the MMSI in its field.
fn other(pgn: u32, len: usize, mmsi: u32) -> Payload {
    let mut p = Payload {
        pgn,
        data: vec![0; len],
    };
    let id = if matches!(pgn, 129_801 | 129_802) {
        "sourceId"
    } else {
        "userId"
    };
    p.raw(id, mmsi.into());
    p
}

fn with_text(mut p: Payload, text: &str) -> Payload {
    p.data.push((text.len() + 2) as u8);
    p.data.push(1);
    p.data.extend_from_slice(text.as_bytes());
    p
}

fn aircraft() -> Payload {
    let mut p = other(129_798, 27, SHIP);
    p.set("latitude", 45.0)
        .set("longitude", -122.0)
        .set("cog", 1.5)
        .set("sog", 60.0)
        .set("altitude", 300.0)
        .raw("positionAccuracy", 1)
        .raw("timeStamp", 7);
    p
}

fn long(latency: u64) -> Payload {
    let mut p = other(129_813, 20, SHIP);
    p.set("latitude", 45.0)
        .set("longitude", -122.0)
        .set("cog", 1.5)
        .set("sog", 5.0)
        .raw("navStatus", 7)
        .raw("positionAccuracy", 1)
        .raw("positionLatency", latency);
    p
}

// Criterion 5.
#[test]
fn an_aircraft_is_the_target_that_0183_makes_of_it() {
    let found = said_n2k(&aircraft().message());
    let Some(Said::Target { report, .. }) = &found else {
        panic!("{found:?}")
    };
    let motion = report.motion.as_ref().expect("motion").motion;
    let position = motion.position.expect("position");
    assert!(close(position.latitude_degrees(), 45.0));
    assert!(close(position.longitude_degrees(), -122.0));
    assert!(close(motion.course.expect("course").radians(), 1.5));
    assert!(close(motion.altitude.unwrap(), 300.0));
    assert!(close(motion.speed.unwrap(), 60.0));
    // The values are checked above; the rest must be what 0183 makes of them.
    let expected = said_0183(&AisMessage::SarAircraft(SarAircraft {
        header: header(9, SHIP),
        altitude: motion.altitude,
        speed: motion.speed,
        high_accuracy: true,
        position: motion.position,
        course: motion.course,
        time_stamp: TimeStamp::Second(7),
        barometric_altitude: false,
        dte_available: true,
        assigned: false,
        raim: false,
    }));
    assert_eq!(found, expected);
}

#[test]
fn a_long_range_report_is_coarse_and_outdated_unless_current() {
    for (latency, current) in [(0, true), (1, false)] {
        let found = said_n2k(&long(latency).message());
        let Some(Said::Target { report, .. }) = &found else {
            panic!("{found:?}")
        };
        let motion = report.motion.as_ref().expect("motion").motion;
        let position = motion.position.expect("position");
        assert!(close(position.latitude_degrees(), 45.0));
        assert!(close(position.longitude_degrees(), -122.0));
        assert!(close(motion.course.expect("course").radians(), 1.5));
        assert!(close(motion.speed.expect("speed"), 5.0));
        let expected = said_0183(&AisMessage::LongRange(LongRange {
            header: header(27, SHIP),
            high_accuracy: true,
            raim: false,
            status: NavStatus::Fishing,
            position: motion.position,
            speed: motion.speed,
            course: motion.course,
            current_position: current,
        }));
        assert!(motion.coarse);
        assert_eq!(found, expected, "latency {latency}");
    }
    // Too short to say how old the position is.
    let mut short = long(0).message();
    short.data.truncate(14);
    let Some(Said::Target { report, .. }) = said_n2k(&short) else {
        panic!()
    };
    assert!(report.motion.expect("motion").outdated);
}

#[test]
fn safety_texts_are_those_of_0183() {
    for (mmsi, text) in [
        (SHIP, "LOG ADRIFT"),
        (MOB, "MOB ACTIVE"),
        (MOB, "MOB TEST"),
        (MOB, "HELLO"),
    ] {
        let p = with_text(other(129_802, 6, mmsi), text);
        let expected = said_0183(&AisMessage::SafetyBroadcast(SafetyBroadcast {
            header: header(14, mmsi),
            text: Some(text.to_owned()),
        }));
        assert_eq!(said_n2k(&p.message()), expected, "{mmsi} {text}");
    }
    let mut p = other(129_801, 11, SHIP);
    p.raw("destinationId", 244_000_002);
    let p = with_text(p, "MIND THE TOW");
    let expected = said_0183(&AisMessage::AddressedSafety(AddressedSafety {
        header: header(12, SHIP),
        addressed: Addressed {
            sequence: 0,
            destination: Mmsi(244_000_002),
            retransmit: false,
        },
        text: Some("MIND THE TOW".to_owned()),
    }));
    assert_eq!(said_n2k(&p.message()), expected);
    // A destination the message does not know: the text is not lost, and not shown as a broadcast.
    let mut p = other(129_801, 11, SHIP);
    p.raw("destinationId", u64::from(u32::MAX));
    let Some(Said::Target { report, .. }) = said_n2k(&with_text(p, "X").message()) else {
        panic!()
    };
    let safety = report.safety.expect("the text");
    assert_eq!((safety.to, &*safety.text), (Some(0), "X"));
}

// Criterion 5: a sender that pads its texts says the same as one that does not.
#[test]
fn a_padded_safety_text_is_read_as_0183_reads_it() {
    for (mmsi, padded, text) in [
        (MOB, "MOB TEST   ", "MOB TEST"),
        (MOB, "MOB ACTIVE@@@ ", "MOB ACTIVE"),
        (SHIP, "LOG ADRIFT @JUNK", "LOG ADRIFT"),
    ] {
        assert_eq!(
            said_n2k(&with_text(other(129_802, 6, mmsi), padded).message()),
            said_n2k(&with_text(other(129_802, 6, mmsi), text).message()),
            "{padded}"
        );
    }
    let Some(Said::Target { report, .. }) =
        said_n2k(&with_text(other(129_802, 6, SHIP), "   ").message())
    else {
        panic!()
    };
    assert_eq!(report.safety, None);
}

// Criterion 6.
#[test]
fn the_own_transponder_makes_no_target_of_these() {
    for message in [
        aircraft(),
        long(0),
        with_text(other(129_802, 6, SHIP), "X"),
        with_text(other(129_801, 11, SHIP), "X"),
    ]
    .iter_mut()
    {
        assert!(is_ais(message.pgn));
        message.raw("aisTransceiverInformation", 2);
        assert_eq!(said_n2k(&message.message()), Some(Said::Nothing));
    }
}

proptest! {
    // Criterion 7.
    #[test]
    fn no_payload_of_the_other_messages_panics(pgn in prop::sample::select(OTHERS.to_vec()), data in prop::collection::vec(any::<u8>(), 0..256)) {
        let _ = said_n2k(&Message { pgn, priority: 4, source: 43, destination: None, time: None, data });
    }
}

// ---- the binary messages (SPEC-0088 criterion 5)

fn binary(pgn: u32, mmsi: u32, transceiver: u8) -> Message {
    let mut data = vec![8];
    data.extend_from_slice(&mmsi.to_le_bytes());
    data.push(1 | (transceiver << 1));
    data.extend_from_slice(&[0; 12]);
    Message {
        pgn,
        priority: 5,
        source: 43,
        destination: None,
        time: None,
        data,
    }
}

#[test]
fn a_binary_message_says_only_that_its_sender_is_there() {
    for pgn in [129_795, 129_797] {
        assert_eq!(
            said_n2k(&binary(pgn, 244_660_378, 0)),
            Some(Said::Target {
                mmsi: 244_660_378,
                report: Box::new(TargetReport::default()),
            })
        );
        assert_eq!(said_n2k(&binary(pgn, 244_660_378, 2)), Some(Said::Nothing));
        assert_eq!(said_n2k(&binary(pgn, u32::MAX, 0)), None);
    }
}
