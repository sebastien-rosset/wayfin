//! Tests for SPEC-0163: what is written reads back to what was said.

use std::time::Duration;

use engine_api::{Call, CallCategory, CallFormat, CallNews, DistressNature, TargetReport};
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
            Outgoing::Message(_) => panic!("a sentence"),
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
