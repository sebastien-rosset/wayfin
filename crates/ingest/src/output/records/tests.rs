//! Tests for SPEC-0164: what is written reads back to what was said.

use std::time::Duration;

use engine_api::{
    Call, CallCategory, CallFormat, CallNews, DistressNature, OtherDatum, TargetReport,
};
use geodesy::Position;

use super::*;
use crate::mapping::ais::{Said, said, said_n2k};
use crate::n2k::Message;
use crate::nmea0183::ais::{Bits, decode, unarmor};
use crate::nmea0183::dsc::DscAssembler;
use crate::nmea0183::parse::{Sentence as Read, Talker, parse};
use crate::output::OutputPolicy;

/// The sentences of the AIS messages that stations send, by type.
const HEARD: &[&str] = &[
    "!AIVDM,1,1,,A,13u?etPv2;0n:dDPwUM1U1Cb069D,0*23",
    "!AIVDM,1,1,,B,B6:hQDh0029Pt<4TAS003h6TSP00,0*5D",
    "!AIVDM,1,1,,A,403OviQuMGCqWrRO9>E6fE700@GO,0*4D",
    "!AIVDM,2,1,3,B,55P5TL01VIaAL@7WKO@mBplU@<PDhh000000001S;AJ::4A80?4i@E53,0*3E",
    "!AIVDM,2,2,3,B,1@0000000000000,2*55",
];

fn send(age: u64, record: RelayRecord<'_>, protocol: Protocol) -> Vec<Outgoing> {
    let mut guard = OutputGuard::new(OutputPolicy::default()).expect("guard");
    let now = Duration::from_secs(100);
    guard.set_enabled(now, OutputKind::Relay(record.kind()), true);
    guard
        .submit_record(now, protocol, Duration::from_secs(age), record, 3)
        .outgoing
}

/// The report of the sentences of one message.
fn heard(lines: &[String]) -> Option<(u32, TargetReport)> {
    let mut bits = String::new();
    let mut fill = 0;
    for line in lines {
        assert!(line.len() + 2 <= 82, "{line}");
        let body = line.strip_prefix('!')?.split_once('*')?.0;
        let fields: Vec<&str> = body.split(',').collect();
        bits.push_str(fields[5]);
        fill = fields[6].parse().ok()?;
    }
    let bits: Bits = unarmor(&bits, fill).ok()?;
    match said(&decode(&bits).ok()?, false, Talker::ECDIS) {
        Said::Target { mmsi, report } => Some((mmsi, *report)),
        _ => None,
    }
}

fn text(outgoing: &[Outgoing]) -> Vec<String> {
    outgoing
        .iter()
        .map(|o| match o {
            Outgoing::Sentence(s) => s.as_str().to_owned(),
            other => panic!("a sentence: {other:?}"),
        })
        .collect()
}

fn from_bus(outgoing: &[Outgoing]) -> Option<(u32, TargetReport)> {
    let Some(Outgoing::Message(message)) = outgoing.first() else {
        return None;
    };
    let message = Message {
        pgn: message.pgn(),
        priority: message.priority(),
        source: 1,
        destination: None,
        time: Default::default(),
        data: message.data().to_vec(),
    };
    match said_n2k(&message)? {
        Said::Target { mmsi, report } => Some((mmsi, *report)),
        _ => None,
    }
}

fn originals() -> Vec<(u32, TargetReport)> {
    let single = |line: &str| heard(&[line.to_owned()]).expect(line);
    vec![
        single(HEARD[0]),
        single(HEARD[1]),
        single(HEARD[2]),
        heard(&[HEARD[3].to_owned(), HEARD[4].to_owned()]).expect("static"),
    ]
}

// Criteria 2 and 3: a report written as sentences reads back as it was.
#[test]
fn a_report_written_as_sentences_reads_back() {
    for (mmsi, report) in originals() {
        let record = RelayRecord::Station {
            mmsi,
            report: &report,
        };
        let out = text(&send(0, record, Protocol::Nmea0183));
        let (again, read) = heard(&out).expect("read back");
        assert_eq!(again, mmsi);
        assert_eq!(read, report, "{out:?}");
    }
}

// Criteria 2 and 3: the same through NMEA 2000. An arrival date without a year is not carried.
#[test]
fn a_report_written_as_a_message_reads_back() {
    for (mmsi, mut report) in originals() {
        let record = RelayRecord::Station {
            mmsi,
            report: &report,
        };
        let out = send(0, record, Protocol::Nmea2000);
        let (again, mut read) =
            from_bus(&out).unwrap_or_else(|| panic!("read back {report:?} {out:?}"));
        assert_eq!(again, mmsi);
        if let Some(voyage) = &mut report.voyage {
            voyage.arrival.month = None;
            voyage.arrival.day = None;
        }
        // The bus has finer steps and coarser ones than AIS; compare what a display shows.
        if let (Some(read), Some(sent)) = (&mut read.motion, &report.motion) {
            let (a, b) = (read.motion.position, sent.motion.position);
            if let (Some(a), Some(b)) = (a, b) {
                assert!((a.latitude_degrees() - b.latitude_degrees()).abs() < 1e-6);
                assert!((a.longitude_degrees() - b.longitude_degrees()).abs() < 1e-6);
            }
            read.motion.position = sent.motion.position;
            let close = |a: Option<f64>, b: Option<f64>| match (a, b) {
                (Some(a), Some(b)) => (a - b).abs() < 0.02,
                (a, b) => a.is_none() && b.is_none(),
            };
            assert!(close(read.motion.speed, sent.motion.speed));
            assert!(close(
                read.motion.course.map(|c| c.radians()),
                sent.motion.course.map(|c| c.radians())
            ));
            assert!(close(
                read.motion.heading.map(|c| c.radians()),
                sent.motion.heading.map(|c| c.radians())
            ));
            read.motion.speed = sent.motion.speed;
            read.motion.course = sent.motion.course;
            read.motion.heading = sent.motion.heading;
            read.motion.turn_rate = sent.motion.turn_rate;
        }
        assert_eq!(read, report);
    }
}

// Criteria 1 and 5: off, or too old, nothing is written.
#[test]
fn nothing_is_written_off_or_late() {
    let (mmsi, report) = originals().remove(0);
    let record = RelayRecord::Station {
        mmsi,
        report: &report,
    };
    assert!(send(3, record, Protocol::Nmea0183).is_empty());
    let mut guard = OutputGuard::new(OutputPolicy::default()).expect("guard");
    let off = guard.submit_record(
        Duration::ZERO,
        Protocol::Nmea0183,
        Duration::ZERO,
        record,
        0,
    );
    assert!(off.outgoing.is_empty());
}

fn distress() -> Call {
    Call {
        format: CallFormat::Distress,
        category: Some(CallCategory::Distress),
        nature: Some(DistressNature::Sinking),
        caller: Some(366_000_007),
        in_distress: Some(366_000_007),
        position: Position::from_degrees(-(40.0 + 14.5 / 60.0), 122.0 + 26.25 / 60.0).ok(),
        time: Some((16, 27)),
        ..Call::default()
    }
}

fn relayed_distress() -> Call {
    Call {
        format: CallFormat::AllShips,
        relay: true,
        caller: Some(3_669_999),
        in_distress: Some(366_000_007),
        ..distress()
    }
}

/// The call as a radio's sentences are read.
fn read_call(lines: &[String]) -> Call {
    let mut assembler = DscAssembler::default();
    let mut news = Vec::new();
    for line in lines {
        let events = match parse(line).expect(line) {
            Read::Dsc(dsc) => assembler.push_call(Duration::ZERO, dsc),
            Read::Dse(dse) => assembler.push_expansion(Duration::ZERO, dse),
            other => panic!("{other:?}"),
        };
        news.extend(crate::mapping::dsc::news(events));
    }
    match news.pop() {
        Some(CallNews::Received(call) | CallNews::Expanded(call)) => call,
        other => panic!("{other:?}"),
    }
}

// Criterion 6: a call reads back, the finer position of its expansion too.
#[test]
fn a_call_written_as_sentences_reads_back() {
    for call in [distress(), relayed_distress()] {
        for expanded in [false, true] {
            let record = RelayRecord::Call {
                call: &call,
                expanded,
            };
            let out = text(&send(0, record, Protocol::Nmea0183));
            let read = read_call(&out);
            assert_eq!(read.format, call.format);
            assert_eq!(read.caller, call.caller);
            assert_eq!(read.in_distress, call.in_distress);
            assert_eq!(read.nature, call.nature);
            assert_eq!(read.relay, call.relay);
            // Only a distress alert has its position and time in a sentence.
            if call.format != CallFormat::Distress {
                assert_eq!((read.position, read.time), (None, None));
                continue;
            }
            let expected = if expanded {
                engine_api::Expansion::Added
            } else {
                engine_api::Expansion::None
            };
            assert_eq!(read.expansion, expected);
            assert_eq!(read.time, call.time);
            let (a, b) = (
                read.position.expect("position"),
                call.position.expect("sent"),
            );
            let limit = if expanded { 1e-5 } else { 1.0 / 60.0 };
            assert!((a.latitude_degrees() - b.latitude_degrees()).abs() < limit);
            assert!((a.longitude_degrees() - b.longitude_degrees()).abs() < limit);
        }
    }
}

// Criterion 7: a call of a format that is not known is not written.
#[test]
fn a_call_of_an_unknown_format_is_not_written() {
    let call = Call {
        format: CallFormat::Other,
        ..distress()
    };
    let record = RelayRecord::Call {
        call: &call,
        expanded: false,
    };
    assert!(send(0, record, Protocol::Nmea0183).is_empty());
    assert!(send(0, record, Protocol::Nmea2000).is_empty());
}

// Criterion 8: a call written as a message reads back.
#[test]
fn a_call_written_as_a_message_reads_back() {
    let acknowledged = Call {
        acknowledgement: true,
        relay: false,
        ..relayed_distress()
    };
    for call in [distress(), relayed_distress(), acknowledged] {
        let record = RelayRecord::Call {
            call: &call,
            expanded: false,
        };
        let out = send(0, record, Protocol::Nmea2000);
        let Some(Outgoing::Message(message)) = out.first() else {
            panic!("a message");
        };
        let message = Message {
            pgn: message.pgn(),
            priority: message.priority(),
            source: 1,
            destination: None,
            time: Default::default(),
            data: message.data().to_vec(),
        };
        let Some(CallNews::Received(read)) = crate::mapping::dsc::said_n2k(&message) else {
            panic!("a call");
        };
        assert_eq!(read.format, call.format);
        assert_eq!(read.category, call.category);
        assert_eq!(read.caller, call.caller);
        assert_eq!(read.in_distress, call.in_distress);
        assert_eq!(read.nature, call.nature);
        assert_eq!(read.relay, call.relay);
        assert_eq!(read.acknowledgement, call.acknowledgement);
        assert_eq!(read.time, call.time);
        assert!(!read.cancelled);
        let (a, b) = (
            read.position.expect("position"),
            call.position.expect("sent"),
        );
        assert!((a.latitude_degrees() - b.latitude_degrees()).abs() < 1e-5);
        assert!((a.longitude_degrees() - b.longitude_degrees()).abs() < 1e-5);
    }
}

// --- Every message, with every field it carries (criteria 2 and 3) -------------------------------

use engine_api::{
    Aid, AidStation, Angle, Arrival, BeaconState, Fix, Kind, KindReport, Motion, MotionReport,
    NavigationStatus, Replaces, SafetyText, Size, Static, StaticReport, TurnRate, Voyage,
};

use crate::nmea0183::parse::KNOT;

const MMSI: u32 = 366_123_456;

/// A motion with every field a position report can carry, in steps that AIS can say.
fn moving() -> MotionReport {
    let mut report = originals().remove(0).1.motion.expect("a motion");
    report.motion = Motion {
        position: Position::from_degrees(-33.5, -122.25).ok(),
        speed: Some(123.0 * KNOT / 10.0),
        course: Some(Angle::from_degrees(234.5)),
        heading: Some(Angle::from_degrees(231.0)),
        turn_rate: None,
        altitude: None,
        status: None,
        high_accuracy: true,
        fix: None,
        coarse: false,
        ..report.motion
    };
    report.second = Some(37);
    report.replaces = Replaces::Always;
    report.outdated = false;
    report
}

fn of(kind: Kind, motion: Option<MotionReport>) -> TargetReport {
    TargetReport {
        kind: Some(KindReport::Is(kind)),
        motion,
        ..TargetReport::default()
    }
}

fn static_data(size: Option<Size>) -> StaticReport {
    StaticReport {
        data: Static {
            ship_type: Some(37),
            call_sign: Some("WDC1234".into()),
            imo: None,
            size,
        },
        has_call_sign: true,
    }
}

const SIZE: Size = Size::Dimensions {
    to_bow: 301,
    to_stern: 77,
    to_port: 21,
    to_starboard: 13,
};

fn encoded(report: &TargetReport, mmsi: u32) -> Vec<String> {
    let record = RelayRecord::Station { mmsi, report };
    text(&send(0, record, Protocol::Nmea0183))
}

/// How many bits of message the sentences hold.
fn length(lines: &[String]) -> usize {
    lines
        .iter()
        .map(|line| {
            let fields: Vec<&str> = line.split('*').next().expect("a body").split(',').collect();
            fields[5].len() * 6 - fields[6].parse::<usize>().expect("fill bits")
        })
        .sum()
}

fn read_back(report: &TargetReport, bits: usize) -> TargetReport {
    let lines = encoded(report, MMSI);
    assert_eq!(length(&lines), bits, "{lines:?}");
    let (mmsi, read) = heard(&lines).expect("read back");
    assert_eq!(mmsi, MMSI);
    read
}

fn near(a: Option<f64>, b: Option<f64>, within: f64) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() <= within,
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// What both protocols carry of a motion.
fn same_place(read: &MotionReport, sent: &MotionReport) {
    let (a, b) = (read.motion, sent.motion);
    let latitude = |m: Motion| m.position.map(|p| p.latitude_degrees());
    let longitude = |m: Motion| m.position.map(|p| p.longitude_degrees());
    assert!(near(latitude(a), latitude(b), 2e-3), "{a:?}");
    assert!(near(longitude(a), longitude(b), 2e-3), "{a:?}");
    assert_eq!(a.high_accuracy, b.high_accuracy);
}

fn same_motion(read: &MotionReport, sent: &MotionReport) {
    same_place(read, sent);
    let (a, b) = (read.motion, sent.motion);
    assert!(near(a.speed, b.speed, 0.3), "{a:?}");
    let course = |m: Motion| m.course.map(|c| c.degrees().rem_euclid(360.0));
    assert!(near(course(a), course(b), 0.6), "{a:?}");
}

const STATUSES: [NavigationStatus; 13] = [
    NavigationStatus::UnderWayEngine,
    NavigationStatus::AtAnchor,
    NavigationStatus::NotUnderCommand,
    NavigationStatus::RestrictedManoeuvrability,
    NavigationStatus::ConstrainedByDraught,
    NavigationStatus::Moored,
    NavigationStatus::Aground,
    NavigationStatus::Fishing,
    NavigationStatus::UnderWaySailing,
    NavigationStatus::TowingAstern,
    NavigationStatus::PushingAhead,
    NavigationStatus::BeaconActive,
    NavigationStatus::Reserved,
];

#[test]
fn a_class_a_position_carries_every_field() {
    let rates = [
        Some(TurnRate::Rate(0.05)),
        Some(TurnRate::Rate(-0.05)),
        Some(TurnRate::ToStarboard),
        Some(TurnRate::ToPort),
        None,
    ];
    let fixes = [
        Some(Fix::Manual),
        Some(Fix::DeadReckoning),
        Some(Fix::Inoperative),
    ];
    for (at, status) in STATUSES.into_iter().enumerate() {
        let mut motion = moving();
        motion.motion.status = Some(status);
        motion.motion.turn_rate = rates[at % rates.len()];
        if at < fixes.len() {
            motion.motion.fix = fixes[at];
            motion.second = None;
        }
        let read = read_back(&of(Kind::ClassA, Some(motion)), 168);
        let read = read.motion.expect("a motion");
        assert_eq!(read.motion.status, Some(status));
        assert_eq!(read.second, motion.second);
        if at < fixes.len() {
            assert_eq!(read.motion.fix, fixes[at]);
        }
        same_motion(&read, &motion);
        assert!(near(
            read.motion.heading.map(Angle::degrees),
            Some(231.0),
            0.5
        ));
        match (read.motion.turn_rate, motion.motion.turn_rate) {
            (Some(TurnRate::Rate(a)), Some(TurnRate::Rate(b))) => {
                assert!((a - b).abs() < 0.002, "{a} {b}");
            }
            (a, b) => assert_eq!(a, b),
        }
    }
}

#[test]
fn every_other_position_report_carries_its_fields() {
    // Class B without a name or data is the short report; with them, the extended one.
    let motion = moving();
    let read = read_back(&of(Kind::ClassB, Some(motion)), 168);
    same_motion(&read.motion.expect("a motion"), &motion);

    let mut extended = of(Kind::ClassB, Some(motion));
    extended.name = Some(Some("SEA BREEZE".into()));
    let read = read_back(&extended, 312);
    assert_eq!(read.name, extended.name);
    same_motion(&read.motion.expect("a motion"), &motion);
    extended.name = None;
    extended.data = Some(static_data(Some(SIZE)));
    let read = read_back(&extended, 312);
    let data = read.data.expect("data").data;
    assert_eq!((data.ship_type, data.size), (Some(37), Some(SIZE)));

    // A base station says where it is, and an answer to a request for the time is message 11.
    for replaces in [Replaces::Always, Replaces::NotFresh] {
        let mut base = motion;
        base.replaces = replaces;
        let read = read_back(&of(Kind::BaseStation, Some(base)), 168);
        let read = read.motion.expect("a motion");
        assert_eq!(
            read.replaces == Replaces::NotFresh,
            replaces == Replaces::NotFresh
        );
        same_place(&read, &base);
    }
    let mut answer = motion;
    answer.replaces = Replaces::NotFresh;
    let unnamed = TargetReport {
        motion: Some(answer),
        ..TargetReport::default()
    };
    assert_eq!(length(&encoded(&unnamed, MMSI)), 168);

    let mut aircraft = motion;
    aircraft.motion.speed = Some(211.0 * KNOT);
    aircraft.motion.altitude = Some(1234.0);
    aircraft.motion.heading = None;
    let read = read_back(&of(Kind::Aircraft, Some(aircraft)), 168);
    let read = read.motion.expect("a motion");
    assert_eq!(read.motion.altitude, Some(1234.0));
    same_motion(&read, &aircraft);

    let mut coarse = motion;
    coarse.motion.coarse = true;
    coarse.motion.status = Some(NavigationStatus::Moored);
    coarse.motion.speed = Some(17.0 * KNOT);
    coarse.motion.heading = None;
    coarse.second = None;
    for outdated in [false, true] {
        coarse.outdated = outdated;
        let report = TargetReport {
            motion: Some(coarse),
            ..TargetReport::default()
        };
        let read = read_back(&report, 96).motion.expect("a motion");
        assert_eq!(read.outdated, outdated);
        assert_eq!(read.motion.status, Some(NavigationStatus::Moored));
        same_motion(&read, &coarse);
    }
}

fn aid_to_navigation(name: &str, second: Option<u8>) -> TargetReport {
    let mut motion = moving();
    motion.second = second;
    motion.motion.speed = None;
    motion.motion.course = None;
    motion.motion.heading = None;
    let mut report = of(Kind::AidToNavigation, Some(motion));
    report.name = Some(Some(name.into()));
    report.data = Some(StaticReport {
        data: Static {
            size: Some(SIZE),
            ..Static::default()
        },
        has_call_sign: false,
    });
    report.aid = Some(Aid {
        aid_type: 14,
        off_position: second.map(|_| true),
        virtual_aid: Some(true),
        station: None,
        status: None,
    });
    report
}

#[test]
fn an_aid_to_navigation_carries_its_name_however_long() {
    for name in ["NUN 4", "ENTRANCE BUOY NUMBER FOUR NORTH"] {
        let report = aid_to_navigation(name, Some(9));
        let over = name.len().saturating_sub(20);
        let read = read_back(&report, 272 + 6 * over);
        assert_eq!(read.name, report.name);
        let aid = read.aid.expect("an aid");
        assert_eq!(
            (aid.aid_type, aid.off_position, aid.virtual_aid),
            (14, Some(true), Some(true))
        );
        assert_eq!(read.data.expect("data").data.size, Some(SIZE));
    }
    // An aid that stands on the ground is another station's to say.
    let mut fixed = aid_to_navigation("NUN 4", Some(9));
    if let Some(aid) = &mut fixed.aid {
        aid.station = Some(AidStation::Fixed);
    }
    let record = RelayRecord::Station {
        mmsi: MMSI,
        report: &fixed,
    };
    assert!(send(0, record, Protocol::Nmea0183).is_empty());
}

fn class_a_static() -> TargetReport {
    let mut data = static_data(Some(SIZE));
    data.data.imo = Some(9_074_729);
    TargetReport {
        name: Some(Some("NORTHERN STAR".into())),
        data: Some(data),
        voyage: Some(Voyage {
            destination: Some("PUERTO QUETZAL".into()),
            arrival: Arrival {
                month: Some(12),
                day: Some(27),
                hour: Some(13),
                minute: Some(45),
            },
            draught: Some(7.3),
        }),
        ..TargetReport::default()
    }
}

#[test]
fn what_seldom_changes_is_carried_whole() {
    let report = class_a_static();
    let lines = encoded(&report, MMSI);
    assert_eq!(length(&lines), 424);
    // Two sentences, numbered alike, and only the last one is filled.
    let fields: Vec<Vec<&str>> = lines.iter().map(|l| l.split(',').collect()).collect();
    let part = |at: usize| {
        (
            fields[at][1],
            fields[at][2],
            fields[at][3],
            &fields[at][6][..1],
        )
    };
    assert_eq!(fields.len(), 2);
    assert_eq!(part(0), ("2", "1", "3", "0"));
    assert_eq!(part(1), ("2", "2", "3", "2"));
    let read = heard(&lines).expect("read back").1;
    assert_eq!(read.name, report.name);
    let data = read.data.expect("data").data;
    assert_eq!(data, report.data.expect("data").data);
    let voyage = read.voyage.expect("a voyage");
    let sent = report.voyage.expect("a voyage");
    assert_eq!(
        (voyage.arrival, voyage.destination),
        (sent.arrival, sent.destination)
    );
    assert!(near(voyage.draught, sent.draught, 0.01));

    let name = TargetReport {
        name: Some(Some("SEA BREEZE".into())),
        ..TargetReport::default()
    };
    let lines = encoded(&name, MMSI);
    assert_eq!(length(&lines), 160);
    // One sentence has no number for its parts.
    assert_eq!(lines[0].split(',').nth(3), Some(""));
    assert_eq!(heard(&lines).expect("read back").1.name, name.name);

    for size in [Some(SIZE), Some(Size::MotherShip(235_000_007))] {
        let report = TargetReport {
            data: Some(static_data(size)),
            ..TargetReport::default()
        };
        let mmsi = if size == Some(SIZE) {
            MMSI
        } else {
            982_350_001
        };
        let lines = encoded(&report, mmsi);
        assert_eq!(length(&lines), 168);
        let read = heard(&lines).expect("read back").1;
        assert_eq!(read.data.expect("data").data, static_data(size).data);
    }
}

#[test]
fn a_safety_text_is_carried_to_one_or_to_all() {
    for to in [None, Some(235_000_007)] {
        let report = TargetReport {
            safety: Some(SafetyText {
                to,
                text: "LOG ADRIFT OFF THE POINT".into(),
            }),
            ..TargetReport::default()
        };
        let header = if to.is_some() { 72 } else { 40 };
        let read = read_back(&report, header + 6 * 24);
        assert_eq!(read.safety, report.safety);
    }
    // A beacon that says nothing of itself is given the words of its state.
    for (mmsi, state, words) in [
        (970_000_001, BeaconState::Active, "SART ACTIVE"),
        (970_000_001, BeaconState::Test, "SART TEST"),
        (970_000_001, BeaconState::Off, "SART OFF"),
        (972_000_001, BeaconState::Active, "MOB ACTIVE"),
        (972_000_001, BeaconState::Test, "MOB TEST"),
        (972_000_001, BeaconState::Off, "MOB OFF"),
        (972_000_001, BeaconState::Cancelled, "MOB CANCEL"),
        (974_000_001, BeaconState::Active, "EPIRB ACTIVE"),
        (974_000_001, BeaconState::Test, "EPIRB TEST"),
        (974_000_001, BeaconState::Off, "EPIRB OFF"),
        (974_000_001, BeaconState::Cancelled, "EPIRB CANCEL"),
    ] {
        let report = TargetReport {
            beacon: Some(state),
            ..TargetReport::default()
        };
        let lines = encoded(&report, mmsi);
        assert_eq!(length(&lines), 40 + 6 * words.len(), "{words}");
        let (_, read) = heard(&lines).expect(words);
        let said = read.safety.map(|safety| safety.text.to_string());
        assert!(
            read.beacon == Some(state) || said.as_deref() == Some(words),
            "{words}: {:?} {said:?}",
            read.beacon
        );
    }
}

#[test]
fn a_message_carries_what_a_sentence_does() {
    let message = |report: &TargetReport| {
        let record = RelayRecord::Station { mmsi: MMSI, report };
        send(0, record, Protocol::Nmea2000)
    };
    let back = |report: &TargetReport| {
        let out = message(report);
        from_bus(&out).unwrap_or_else(|| panic!("{report:?}")).1
    };

    let mut motion = moving();
    motion.motion.turn_rate = Some(TurnRate::Rate(0.05));
    motion.motion.status = Some(NavigationStatus::Fishing);
    for kind in [Kind::ClassA, Kind::ClassB, Kind::Aircraft] {
        let mut sent = motion;
        sent.motion.altitude = (kind == Kind::Aircraft).then_some(300.0);
        let read = back(&of(kind, Some(sent))).motion.expect("a motion");
        same_motion(&read, &sent);
        assert_eq!(read.second, Some(37));
    }

    let report = class_a_static();
    let read = back(&report);
    assert_eq!(read.name, report.name);
    let voyage = read.voyage.expect("a voyage");
    assert_eq!(
        (voyage.arrival.hour, voyage.arrival.minute),
        (Some(13), Some(45))
    );
    assert_eq!(
        read.data.expect("data").data,
        report.data.expect("data").data
    );

    // The fields a message cannot be without are at what claims nothing.
    let mut coarse = motion;
    coarse.motion.coarse = true;
    let cases = [
        (
            of(Kind::Aircraft, Some(motion)),
            129_798,
            vec!["raim", "dte"],
        ),
        (of(Kind::BaseStation, Some(motion)), 129_793, vec!["raim"]),
        (aid_to_navigation("NUN 4", Some(9)), 129_041, vec!["raim"]),
        (
            TargetReport {
                motion: Some(coarse),
                ..TargetReport::default()
            },
            129_813,
            vec!["raim"],
        ),
        (
            TargetReport {
                safety: Some(SafetyText {
                    to: Some(235_000_007),
                    text: "HELLO".into(),
                }),
                ..TargetReport::default()
            },
            129_801,
            vec!["retransmitFlag"],
        ),
    ];
    for (report, pgn, fields) in cases {
        let out = message(&report);
        let Some(Outgoing::Message(sent)) = out.first() else {
            panic!("a message for {pgn}");
        };
        assert_eq!(sent.pgn(), pgn);
        let decoded = crate::n2k::pgn::decode(pgn, sent.data()).expect("decoded");
        for id in fields {
            let field = decoded.fields.iter().find(|f| f.info.id == id).expect(id);
            let value = format!("{:?}", field.value);
            let expected = if id == "dte" { "Code(1)" } else { "Code(0)" };
            assert_eq!(value, expected, "{pgn} {id}");
        }
    }

    // An aid with no second of its fix says so.
    let read = back(&aid_to_navigation("NUN 4", None));
    assert_eq!(read.motion.expect("a motion").second, None);
    let read = back(&aid_to_navigation("NUN 4", Some(9)));
    assert_eq!(read.motion.expect("a motion").second, Some(9));
    assert_eq!(read.aid.expect("an aid").off_position, Some(true));
}

// Criteria 6 to 8: where a call says a vessel is, in each quarter of the world.
#[test]
fn a_call_is_placed_in_every_quarter() {
    for (latitude, longitude, field) in [
        (40.5, 122.25, "0403012215"),
        (40.5, -122.25, "1403012215"),
        (-40.5, 122.25, "2403012215"),
        (-40.5, -122.25, "3403012215"),
    ] {
        let call = Call {
            position: Position::from_degrees(latitude, longitude).ok(),
            ..distress()
        };
        let record = RelayRecord::Call {
            call: &call,
            expanded: false,
        };
        let out = text(&send(0, record, Protocol::Nmea0183));
        assert_eq!(out[0].split(',').nth(6), Some(field));
    }
    // Only a distress alert has a position in its sentence, and only a cancelled alert is kept off
    // the bus.
    let relayed = relayed_distress();
    let record = RelayRecord::Call {
        call: &relayed,
        expanded: true,
    };
    let out = text(&send(0, record, Protocol::Nmea0183));
    assert_eq!(out.len(), 1);
    let fields: Vec<&str> = out[0].split(',').collect();
    assert_eq!((fields[6], fields[7]), ("", ""));
    for (call, sent) in [
        (
            Call {
                cancelled: true,
                ..distress()
            },
            false,
        ),
        (distress(), true),
        (
            Call {
                cancelled: true,
                ..relayed_distress()
            },
            true,
        ),
    ] {
        let record = RelayRecord::Call {
            call: &call,
            expanded: false,
        };
        assert_eq!(!send(0, record, Protocol::Nmea2000).is_empty(), sent);
    }
}

// Criteria 1, 5 and 8: at the edge of the age it is still written; a routine call and a time that
// is none.
#[test]
fn a_record_at_the_edge_of_its_age_and_a_call_of_every_form() {
    let (mmsi, report) = originals().remove(0);
    let record = RelayRecord::Station {
        mmsi,
        report: &report,
    };
    let limit = OutputPolicy::default().max_age.as_secs();
    assert!(!send(limit, record, Protocol::Nmea0183).is_empty());
    assert!(send(limit + 1, record, Protocol::Nmea0183).is_empty());

    let on_the_line = Call {
        position: Position::from_degrees(0.0, 0.0).ok(),
        ..distress()
    };
    let record = RelayRecord::Call {
        call: &on_the_line,
        expanded: false,
    };
    let out = text(&send(0, record, Protocol::Nmea0183));
    assert_eq!(out[0].split(',').nth(6), Some("0000000000"));

    let routine = Call {
        format: CallFormat::Individual,
        category: Some(CallCategory::Routine),
        nature: None,
        in_distress: None,
        ..distress()
    };
    let no_such_time = Call {
        time: Some((24, 0)),
        ..distress()
    };
    for (call, format, time) in [
        (routine, CallFormat::Individual, Some((16, 27))),
        (no_such_time, CallFormat::Distress, None),
    ] {
        let record = RelayRecord::Call {
            call: &call,
            expanded: false,
        };
        let out = send(0, record, Protocol::Nmea2000);
        let Some(Outgoing::Message(message)) = out.first() else {
            panic!("a message");
        };
        let message = Message {
            pgn: message.pgn(),
            priority: message.priority(),
            source: 1,
            destination: None,
            time: Default::default(),
            data: message.data().to_vec(),
        };
        let Some(CallNews::Received(read)) = crate::mapping::dsc::said_n2k(&message) else {
            panic!("a call");
        };
        assert_eq!((read.format, read.time), (format, time));
    }
}

// Criterion 11: a position that is not in WGS 84 stays marked, with its expansion and without.
#[test]
fn a_position_in_another_datum_keeps_its_mark_in_sentences() {
    for datum in [OtherDatum::Wgs72, OtherDatum::Other] {
        for expanded in [false, true] {
            let call = Call {
                datum: Some(datum),
                ..distress()
            };
            let record = RelayRecord::Call {
                call: &call,
                expanded,
            };
            let out = text(&send(0, record, Protocol::Nmea0183));
            let read = read_call(&out);
            assert_eq!(read.datum, Some(datum), "{out:?}");
            assert_eq!(read.position.is_some(), call.position.is_some());
            // No finer position is made up for a call whose expansion has not come.
            assert_eq!(out.iter().any(|line| line.contains(",00,")), expanded);
        }
    }
    // A call that is not a distress alert carries no position, so it has nothing to mark.
    let call = Call {
        datum: Some(OtherDatum::Wgs72),
        ..relayed_distress()
    };
    let record = RelayRecord::Call {
        call: &call,
        expanded: true,
    };
    let out = text(&send(0, record, Protocol::Nmea0183));
    assert!(!out.iter().any(|line| line.contains("DSE")), "{out:?}");
}

// SPEC-0164, criterion 11: on the NMEA 2000 bus too, as an expansion field of PGN 129808.
#[test]
fn a_position_in_another_datum_keeps_its_mark_in_129808() {
    for datum in [None, Some(OtherDatum::Wgs72), Some(OtherDatum::Other)] {
        for call in [distress(), relayed_distress()] {
            let call = Call { datum, ..call };
            let record = RelayRecord::Call {
                call: &call,
                expanded: false,
            };
            let out = send(0, record, Protocol::Nmea2000);
            let Some(Outgoing::Message(message)) = out.first() else {
                panic!("a message");
            };
            let message = Message {
                pgn: message.pgn(),
                priority: message.priority(),
                source: 1,
                destination: None,
                time: Default::default(),
                data: message.data().to_vec(),
            };
            let Some(CallNews::Received(read)) = crate::mapping::dsc::said_n2k(&message) else {
                panic!("a call");
            };
            assert_eq!(read.datum, datum.filter(|_| call.position.is_some()));
        }
    }
}
