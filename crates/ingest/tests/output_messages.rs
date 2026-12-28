//! SPEC-0150 criteria 5 and 6: the guard over NMEA 2000 messages.

#![allow(clippy::expect_used)] // A helper outside a test makes the guard.

use std::time::Duration;

use geodesy::{Angle, Position};
use ingest::n2k::Message;
use ingest::n2k::course::{
    CROSS_TRACK_ERROR, Calculation, CourseValues, NAVIGATION_DATA, Navigation, Waypoint,
};
use ingest::n2k::fast::Limits;
use ingest::n2k::gateway::{ActisenseFrame, actisense_send_frame, parse_actisense_binary};
use ingest::n2k::pgn::is_fast;
use ingest::n2k::stream::{GatewayFormat, GatewayReader};
use ingest::nmea0183::parse::BearingReference;
use ingest::output::{
    Decision, Frames, Held, Notice, Origin, OutputGuard, OutputKind, OutputMessage, OutputPolicy,
};

fn guard() -> OutputGuard {
    let mut guard = OutputGuard::new(OutputPolicy::default()).expect("guard");
    guard.set_enabled(Duration::ZERO, OutputKind::CrossTrackPgn, true);
    guard
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn submit(
    guard: &mut OutputGuard,
    now: Duration,
    kind: OutputKind,
    origin: Origin,
    age: Duration,
) -> Decision {
    guard
        .submit_message(now, kind, origin, age, || CourseValues::CrossTrack {
            sid: 1,
            to_port: 5.0,
        })
        .decision
}

#[test]
fn a_message_is_allowed_for_its_output() {
    let mut guard = guard();
    let now = secs(1);
    let decision = submit(
        &mut guard,
        now,
        OutputKind::CrossTrackPgn,
        Origin::Engine,
        secs(0),
    );
    let Decision::Message(message) = decision else {
        unreachable_decision(&decision);
        return;
    };
    assert_eq!(message.pgn(), CROSS_TRACK_ERROR);
    assert_eq!(message.priority(), 3);
    assert_eq!(message.data().len(), 8);
    assert!(OutputKind::CrossTrackPgn.autopilot());
    assert!(OutputKind::NavigationPgn.autopilot());
}

/// `panic!` is denied also in tests.
fn unreachable_decision(decision: &Decision) {
    assert!(matches!(decision, Decision::Message(_)), "{decision:?}");
}

#[test]
fn the_rules_of_an_output_hold_for_messages() {
    let kind = OutputKind::CrossTrackPgn;
    let mut off = OutputGuard::new(OutputPolicy::default()).expect("guard");
    let hold = Decision::Hold;
    assert_eq!(
        submit(&mut off, secs(1), kind, Origin::Engine, secs(0)),
        hold(Held::Disabled)
    );
    let mut guard = guard();
    assert_eq!(
        submit(&mut guard, secs(1), kind, Origin::Ai, secs(0)),
        hold(Held::NotEngine)
    );
    assert_eq!(
        submit(&mut guard, secs(1), kind, Origin::Engine, secs(3)),
        hold(Held::Stale)
    );
    assert!(matches!(
        submit(&mut guard, secs(2), kind, Origin::Engine, secs(0)),
        Decision::Message(_)
    ));
    assert_eq!(
        submit(&mut guard, secs(2), kind, Origin::Engine, secs(0)),
        hold(Held::TooSoon)
    );
    let notices = guard.tick(secs(7));
    assert!(
        matches!(notices[..], [Notice::Stopped { .. }]),
        "{notices:?}"
    );
}

#[test]
fn only_the_message_of_the_output_passes() {
    let mut guard = guard();
    guard.set_enabled(Duration::ZERO, OutputKind::NavigationPgn, true);
    guard.set_enabled(Duration::ZERO, OutputKind::Xte, true);
    // Cross track error where navigation data is wanted, and a message where a sentence is.
    for kind in [OutputKind::NavigationPgn, OutputKind::Xte] {
        assert_eq!(
            submit(&mut guard, secs(1), kind, Origin::Engine, secs(0)),
            Decision::Hold(Held::Rejected),
            "{kind:?}"
        );
    }
    // A well formed sentence of no kind, which an empty formatter would let by.
    let sentence = guard.submit(
        secs(1),
        OutputKind::CrossTrackPgn,
        Origin::Engine,
        secs(0),
        |_| Ok("$EC,X*72".to_owned()),
    );
    assert_eq!(sentence.decision, Decision::Hold(Held::Rejected));
    assert_eq!(NAVIGATION_DATA, 129_284);
}

#[test]
fn what_a_message_cannot_say_stops_its_output() {
    let mut guard = guard();
    let outcome = guard.submit_message(
        secs(1),
        OutputKind::CrossTrackPgn,
        Origin::Engine,
        secs(0),
        || CourseValues::CrossTrack {
            sid: 1,
            to_port: f64::NAN,
        },
    );
    assert_eq!(outcome.decision, Decision::Hold(Held::Unwritable));
    assert!(matches!(outcome.notice, Some(Notice::Stopped { .. })));
}

#[test]
fn the_route_message_is_its_own_output_with_the_interval_of_a_waypoint() {
    let mut guard = guard();
    let kind = OutputKind::RoutePgn;
    guard.set_enabled(Duration::ZERO, kind, true);
    let end = Waypoint {
        name: "Pier",
        position: Position::from_degrees(48.0, -11.0).expect("position"),
    };
    let mut send = |now| {
        guard
            .submit_message(now, kind, Origin::Engine, Duration::ZERO, || {
                CourseValues::Route {
                    name: "",
                    origin: end,
                    destination: end,
                }
            })
            .decision
    };
    assert!(matches!(send(secs(1)), Decision::Message(m) if m.pgn() == 129_285));
    assert_eq!(send(secs(10)), Decision::Hold(Held::TooSoon));
    assert!(matches!(send(secs(11)), Decision::Message(_)));
    assert!(!kind.autopilot());
}

/// The message the guard allows for a cross track error of this many metres.
fn allowed(to_port: f64) -> Option<OutputMessage> {
    let mut guard = guard();
    let outcome = guard.submit_message(
        secs(1),
        OutputKind::CrossTrackPgn,
        Origin::Engine,
        Duration::ZERO,
        || CourseValues::CrossTrack { sid: 16, to_port },
    );
    match outcome.decision {
        Decision::Message(message) => Some(message),
        _ => None,
    }
}

/// The bytes between the marks, with each doubled `10` made single.
fn unstuffed(frame: &[u8]) -> Vec<u8> {
    assert_eq!(frame[..2], [0x10, 0x02]);
    assert_eq!(frame[frame.len() - 2..], [0x10, 0x03]);
    let mut rest = frame[2..frame.len() - 2].iter();
    let mut out = Vec::new();
    while let Some(&byte) = rest.next() {
        out.push(byte);
        if byte == 0x10 {
            assert_eq!(rest.next(), Some(&0x10), "a single 10 between the marks");
        }
    }
    out
}

#[test]
fn a_message_is_framed_for_an_actisense_gateway() {
    // A sequence of 16 and an error of 0.16 m, so that the payload holds bytes of 10.
    let message = allowed(0.16).expect("allowed");
    let frame = actisense_send_frame(&message);
    let body = unstuffed(&frame);
    assert_eq!(body[..8], [0x94, 14, 3, 0x03, 0xF9, 0x01, 0xFF, 8]);
    assert_eq!(body[8..16], *message.data());
    assert!(message.data().contains(&0x10));
    assert_eq!(body.len(), 17);
    assert_eq!(body.iter().fold(0u8, |sum, b| sum.wrapping_add(*b)), 0);
    assert_eq!(parse_actisense_binary(&body), Ok(ActisenseFrame::Sent));
}

#[test]
fn a_checksum_of_10_is_doubled_too() {
    // Some error among these has 10 as its checksum.
    let found = (0..2000).find_map(|cm| {
        let message = allowed(f64::from(cm) / 100.0)?;
        let frame = actisense_send_frame(&message);
        (unstuffed(&frame).last() == Some(&0x10)).then_some(frame)
    });
    let frame = found.expect("a checksum of 10");
    assert_eq!(frame[frame.len() - 4..], [0x10, 0x10, 0x10, 0x03]);
}

/// SPEC-0190, criterion 7: what is written as RAW lines reads back as the message.
#[test]
fn raw_lines_read_back_as_the_message() {
    let message = allowed(5.0).expect("allowed");
    let (pgn, data) = (message.pgn(), message.data().to_vec());
    let frames = message.framed(100, 3).expect("frames");
    let lines = String::from_utf8(frames.raw_lines()).expect("text");
    assert!(lines.ends_with("\r\n"));
    let mut reader = GatewayReader::new(GatewayFormat::YachtDevicesRaw, Limits::default(), is_fast);
    let read: Vec<_> = lines
        .lines()
        .filter_map(|line| {
            // As the gateway hands a frame on.
            reader.line(secs(1), format!("12:00:00.000 R {line}").as_bytes())
        })
        .collect();
    let [read] = &read[..] else {
        panic!("one message: {read:?}");
    };
    assert_eq!(
        (read.pgn, read.source, read.data.as_slice()),
        (pgn, 100, &data[..])
    );
}

#[test]
fn only_the_management_of_an_address_is_framed_without_the_guard() {
    let mut message = Message {
        pgn: CROSS_TRACK_ERROR,
        priority: 3,
        source: 1,
        destination: None,
        time: None,
        data: vec![0; 8],
    };
    assert!(Frames::management(&message, 0).is_none());
    message.pgn = 60_928;
    let frames = Frames::management(&message, 0).expect("a claim");
    assert_eq!(frames.raw_lines(), b"0CEEFF01 00 00 00 00 00 00 00 00\r\n");
}

/// SPEC-0190, criterion 7: a message of several frames reads back too.
#[test]
fn a_long_message_reads_back_from_its_raw_lines() {
    let at = Position::from_degrees(48.2, 11.7).expect("a position");
    let mut guard = guard();
    guard.set_enabled(Duration::ZERO, OutputKind::NavigationPgn, true);
    let outcome = guard.submit_message(
        secs(1),
        OutputKind::NavigationPgn,
        Origin::Engine,
        Duration::ZERO,
        || CourseValues::Navigation {
            sid: 2,
            leg: Navigation {
                distance: 1200.0,
                calculation: Calculation::GreatCircle,
                arrived: false,
                reference: BearingReference::True,
                leg_bearing: Angle::from_degrees(45.0),
                bearing: Angle::from_degrees(47.0),
                destination: at,
                closing_speed: Some(3.0),
                arrival: None,
            },
        },
    );
    let Decision::Message(message) = outcome.decision else {
        panic!("navigation data: {outcome:?}");
    };
    let data = message.data().to_vec();
    let frames = message.framed(100, 5).expect("frames");
    assert!(frames.frames().len() > 1);
    let mut reader = GatewayReader::new(GatewayFormat::YachtDevicesRaw, Limits::default(), is_fast);
    let lines = String::from_utf8(frames.raw_lines()).expect("text");
    let read: Vec<_> = lines
        .lines()
        .filter_map(|line| reader.line(secs(1), format!("12:00:00.000 R {line}").as_bytes()))
        .collect();
    let [read] = &read[..] else {
        panic!("one message: {read:?}");
    };
    assert_eq!(
        (read.pgn, read.data.as_slice()),
        (NAVIGATION_DATA, &data[..])
    );
}
