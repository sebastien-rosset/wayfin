//! Tests for SPEC-0066, criteria 1, 6 and 9: what each message says about its sender. The messages are
//! written out field by field; how bits become a message is tested in `nmea0183::ais`.

use geodesy::{Angle, Position};

use super::*;
use crate::nmea0183::ais::{Addressed, AddressedSafety};
use crate::nmea0183::ais::{
    AidLineKind, BaseStation, Bits, ClassBExtended, ClassBPosition, ClassBStatic, Epfd, Eta,
    Header, LongRange, Maneuver, Mmsi, PositionReport, SafetyBroadcast, SarAircraft,
    SlotAidToNavigation, StaticAndVoyage, UtcDateTime,
};
use engine_api::ExtentReport;
use engine_api::SafetyText;
use engine_api::{AidCourse as Course, AidLine, Extent};

const SHIP: u32 = 211_000_001;
const MOB: u32 = 972_000_001;

fn header(message_type: u8, mmsi: u32) -> Header {
    Header {
        message_type,
        repeat: 0,
        mmsi: Mmsi(mmsi),
    }
}

fn place() -> Option<Position> {
    Some(Position::from_degrees(53.5, 9.9).expect("a position"))
}

fn course() -> Option<Angle> {
    Some(Angle::from_degrees(120.0))
}

fn heading() -> Option<Angle> {
    Some(Angle::from_degrees(125.0))
}

fn talker(text: &str) -> Talker {
    Talker::new(text).expect("a talker")
}

fn of(message: &AisMessage) -> TargetReport {
    match said(message, false, talker("AI")) {
        Said::Target { report, .. } => *report,
        other => panic!("no target: {other:?}"),
    }
}

fn motion_of(message: &AisMessage) -> MotionReport {
    of(message).motion.expect("a motion")
}

fn class_a(mmsi: u32) -> PositionReport {
    PositionReport {
        header: header(1, mmsi),
        status: NavStatus::Fishing,
        rate_of_turn: Some(RateOfTurn::Rate(0.01)),
        speed: Some(5.0),
        high_accuracy: true,
        position: place(),
        course: course(),
        heading: heading(),
        time_stamp: TimeStamp::Second(7),
        maneuver: Maneuver::NoSpecial,
        low_power: false,
        raim: false,
    }
}

fn class_b(mmsi: u32) -> ClassBPosition {
    ClassBPosition {
        header: header(18, mmsi),
        speed: Some(5.0),
        high_accuracy: true,
        position: place(),
        course: course(),
        heading: heading(),
        time_stamp: TimeStamp::Second(7),
        low_power: false,
        carrier_sense: true,
        has_display: false,
        has_dsc: false,
        whole_band: false,
        accepts_message_22: false,
        assigned: false,
        raim: false,
    }
}

const SIZE: Dimensions = Dimensions {
    to_bow: 10,
    to_stern: 20,
    to_port: 3,
    to_starboard: 4,
};

const NO_SIZE: Dimensions = Dimensions {
    to_bow: 0,
    to_stern: 0,
    to_port: 0,
    to_starboard: 0,
};

const TARGET_SIZE: Option<Size> = Some(Size::Dimensions {
    to_bow: 10,
    to_stern: 20,
    to_port: 3,
    to_starboard: 4,
});

fn class_b_extended() -> ClassBExtended {
    ClassBExtended {
        header: header(19, SHIP),
        speed: Some(5.0),
        high_accuracy: true,
        position: place(),
        course: course(),
        heading: heading(),
        time_stamp: TimeStamp::Second(7),
        name: Some("ANNA".to_owned()),
        ship_type: 36,
        dimensions: SIZE,
        epfd: Epfd::Gps,
        raim: false,
        dte_available: false,
        assigned: false,
    }
}

fn voyage() -> StaticAndVoyage {
    StaticAndVoyage {
        header: header(5, SHIP),
        ais_version: 2,
        imo: 9_074_729,
        call_sign: Some("DABC".to_owned()),
        name: Some("ANNA".to_owned()),
        ship_type: 70,
        dimensions: SIZE,
        epfd: Epfd::Gps,
        eta: Eta {
            month: Some(5),
            day: Some(14),
            hour: Some(20),
            minute: Some(10),
        },
        draught: 12.2,
        destination: Some("HAMBURG".to_owned()),
        dte_available: Some(true),
    }
}

fn base(message_type: u8) -> BaseStation {
    BaseStation {
        header: header(message_type, SHIP),
        utc: UtcDateTime {
            year: None,
            month: None,
            day: None,
            hour: None,
            minute: None,
            second: None,
        },
        high_accuracy: true,
        position: place(),
        epfd: Epfd::Gps,
        raim: false,
    }
}

fn long_range() -> LongRange {
    LongRange {
        header: header(27, SHIP),
        high_accuracy: true,
        raim: false,
        status: NavStatus::Fishing,
        position: place(),
        speed: Some(5.0),
        course: course(),
        current_position: true,
    }
}

fn slot_aid(extent: AidExtent) -> SlotAidToNavigation {
    SlotAidToNavigation {
        header: header(28, SHIP),
        time_stamp: TimeStamp::Second(7),
        position: place(),
        restricted_use: 0,
        station: ais::AidStation::Mobile,
        aid_type: 40,
        resource_number: None,
        extent,
        more_extents: false,
        charted: false,
        status: ais::AidStatus::Adrift,
        status_bits: 0,
        authenticated: false,
    }
}

const STILL: AidExtent = AidExtent::SwingCircle { radius: None };

fn expected_motion(seconds: u64) -> Motion {
    Motion {
        position: place(),
        speed: Some(5.0),
        course: course(),
        heading: heading(),
        high_accuracy: true,
        fix: Some(Fix::Live),
        ..Motion::new(Duration::from_secs(seconds))
    }
}

fn always(motion: Motion) -> Option<MotionReport> {
    Some(MotionReport {
        motion,
        outdated: false,
        second: Some(7),
        replaces: Replaces::Always,
    })
}

// Criterion 1: each row of the table, whole.
#[test]
fn a_class_a_position_report_fills_the_motion() {
    for message_type in [1, 2, 3] {
        let mut message = class_a(SHIP);
        message.header.message_type = message_type;
        let message = AisMessage::PositionReport(message);
        let expected = TargetReport {
            kind: Some(KindReport::Is(Kind::ClassA)),
            motion: always(Motion {
                turn_rate: Some(TurnRate::Rate(0.01)),
                status: Some(NavigationStatus::Fishing),
                ..expected_motion(60)
            }),
            ..TargetReport::default()
        };
        assert_eq!(of(&message), expected);
        let said = said(&message, false, talker("AI"));
        assert!(matches!(said, Said::Target { mmsi: SHIP, .. }));
    }
}

#[test]
fn class_b_messages_fill_their_fields() {
    let kind = Some(KindReport::Is(Kind::ClassB));
    let expected = TargetReport {
        kind,
        motion: always(expected_motion(90)),
        ..TargetReport::default()
    };
    assert_eq!(of(&AisMessage::ClassBPosition(class_b(SHIP))), expected);
    let expected = TargetReport {
        name: Some(Some("ANNA".into())),
        data: Some(StaticReport {
            data: Static {
                ship_type: Some(36),
                size: TARGET_SIZE,
                ..Static::default()
            },
            has_call_sign: false,
        }),
        ..expected
    };
    assert_eq!(
        of(&AisMessage::ClassBExtended(class_b_extended())),
        expected
    );
}

#[test]
fn a_static_and_voyage_message_fills_name_static_and_voyage() {
    let expected = TargetReport {
        kind: Some(KindReport::Perhaps(Kind::ClassA)),
        name: Some(Some("ANNA".into())),
        data: Some(StaticReport {
            data: Static {
                ship_type: Some(70),
                call_sign: Some("DABC".into()),
                imo: Some(9_074_729),
                size: TARGET_SIZE,
            },
            has_call_sign: true,
        }),
        voyage: Some(Voyage {
            destination: Some("HAMBURG".into()),
            arrival: Arrival {
                month: Some(5),
                day: Some(14),
                hour: Some(20),
                minute: Some(10),
            },
            draught: Some(12.2),
        }),
        ..TargetReport::default()
    };
    assert_eq!(of(&AisMessage::StaticAndVoyage(voyage())), expected);
}

#[test]
fn what_is_not_available_is_absent() {
    let empty = AisMessage::StaticAndVoyage(StaticAndVoyage {
        imo: 0,
        call_sign: None,
        name: None,
        ship_type: 0,
        dimensions: NO_SIZE,
        draught: 0.0,
        destination: None,
        ..voyage()
    });
    let report = of(&empty);
    assert_eq!(report.name, Some(None), "it says that it has none");
    assert_eq!(report.data.expect("data").data, Static::default());
    let voyage = report.voyage.expect("a voyage");
    assert_eq!((voyage.destination, voyage.draught), (None, None));
    // One distance is enough for a size.
    for index in 0..4 {
        let mut distances = [0; 4];
        distances[index] = 1;
        let [to_bow, to_stern, to_port, to_starboard] = distances;
        let given = size(Dimensions {
            to_bow,
            to_stern,
            to_port,
            to_starboard,
        });
        assert!(given.is_some());
    }
}

#[test]
fn base_station_and_answer_fill_position_and_accuracy() {
    let motion = Motion {
        position: place(),
        high_accuracy: true,
        ..Motion::new(Duration::from_secs(60))
    };
    let expected = TargetReport {
        kind: Some(KindReport::Is(Kind::BaseStation)),
        // A base station report has no time stamp.
        motion: Some(MotionReport {
            motion,
            outdated: false,
            second: None,
            replaces: Replaces::Always,
        }),
        ..TargetReport::default()
    };
    assert_eq!(of(&AisMessage::BaseStation(base(4))), expected);
    let expected = TargetReport {
        motion: Some(MotionReport {
            motion,
            outdated: false,
            second: None,
            replaces: Replaces::NotFresh,
        }),
        ..TargetReport::default()
    };
    assert_eq!(of(&AisMessage::BaseStation(base(11))), expected);
}

#[test]
fn an_aircraft_has_an_altitude() {
    let message = AisMessage::SarAircraft(SarAircraft {
        header: header(9, SHIP),
        altitude: Some(300.0),
        speed: Some(5.0),
        high_accuracy: true,
        position: place(),
        course: course(),
        time_stamp: TimeStamp::Second(7),
        barometric_altitude: false,
        dte_available: false,
        assigned: false,
        raim: false,
    });
    let expected = TargetReport {
        kind: Some(KindReport::Is(Kind::Aircraft)),
        motion: always(Motion {
            altitude: Some(300.0),
            heading: None,
            ..expected_motion(60)
        }),
        ..TargetReport::default()
    };
    assert_eq!(of(&message), expected);
}

#[test]
fn an_aid_to_navigation_says_what_it_is() {
    let message = AisMessage::AidToNavigation(ais::AidToNavigation {
        header: header(21, SHIP),
        aid_type: 14,
        name: Some("BUOY 3".to_owned()),
        label: None,
        high_accuracy: true,
        position: place(),
        dimensions: SIZE,
        epfd: Epfd::Surveyed,
        time_stamp: TimeStamp::Second(7),
        off_position: Some(true),
        status_bits: 0,
        raim: false,
        virtual_aid: false,
        assigned: false,
    });
    let expected = TargetReport {
        kind: Some(KindReport::Is(Kind::AidToNavigation)),
        motion: always(Motion {
            speed: None,
            course: None,
            heading: None,
            ..expected_motion(540)
        }),
        name: Some(Some("BUOY 3".into())),
        data: Some(StaticReport {
            data: Static {
                size: TARGET_SIZE,
                ..Static::default()
            },
            has_call_sign: true,
        }),
        aid: Some(Aid {
            aid_type: 14,
            off_position: Some(true),
            virtual_aid: Some(false),
            station: None,
            status: None,
        }),
        ..TargetReport::default()
    };
    assert_eq!(of(&message), expected);
}

#[test]
fn a_mobile_aid_has_the_motion_of_its_extent() {
    let moving = |knots: f64| AidExtent::Movement {
        course: AidCourse::Course(Angle::from_degrees(120.0)),
        speed: Some(knots * KNOT),
    };
    let expected = |speed: Option<f64>, course, seconds| TargetReport {
        kind: Some(KindReport::Is(Kind::AidToNavigation)),
        motion: always(Motion {
            speed: speed.map(|knots| knots * KNOT),
            course,
            heading: None,
            high_accuracy: false,
            ..expected_motion(seconds)
        }),
        aid: Some(Aid {
            aid_type: 40,
            off_position: None,
            virtual_aid: None,
            station: Some(AidStation::Mobile),
            status: Some(AidStatus::Adrift),
        }),
        ..TargetReport::default()
    };
    // The part that is kept (SPEC-0079) is checked in `safety_texts_and_extents_are_told`.
    let of = |extent| {
        let mut report = of(&AisMessage::SlotAidToNavigation(slot_aid(extent)));
        assert!(report.extent.take().is_some(), "{extent:?}");
        report
    };
    assert_eq!(of(STILL), expected(None, None, 540));
    assert_eq!(of(moving(2.0)), expected(Some(2.0), course(), 540));
    assert_eq!(of(moving(2.5)), expected(Some(2.5), course(), 90));
    let unknown = AidExtent::Movement {
        course: AidCourse::Tethered,
        speed: None,
    };
    assert_eq!(of(unknown), expected(None, None, 540));
}

#[test]
fn a_corner_or_a_line_of_an_area_is_a_part_of_it() {
    let line = AidExtent::Line {
        kind: AidLineKind::SectorSide,
        bearing: Angle::from_degrees(1.0),
        length: None,
    };
    let corner = AidExtent::PolygonCorner {
        number: 1,
        lines: 4,
    };
    let cases = [
        (corner, Replaces::Part),
        (line, Replaces::Part),
        (AidExtent::Circle { radius: None }, Replaces::Always),
        (STILL, Replaces::Always),
    ];
    for (extent, replaces) in cases {
        let message = AisMessage::SlotAidToNavigation(slot_aid(extent));
        assert_eq!(motion_of(&message).replaces, replaces);
    }
}

#[test]
fn the_parts_of_a_class_b_static_message() {
    let part = |part| {
        of(&AisMessage::ClassBStatic(ClassBStatic {
            header: header(24, SHIP),
            part,
        }))
    };
    let expected = TargetReport {
        name: Some(Some("ANNA".into())),
        ..TargetReport::default()
    };
    let name = Some("ANNA".to_owned());
    assert_eq!(part(ClassBStaticPart::A { name }), expected);
    let sizes = [
        (VesselSize::Dimensions(SIZE), TARGET_SIZE),
        (VesselSize::MotherShip(Mmsi(7)), Some(Size::MotherShip(7))),
    ];
    for (given, size) in sizes {
        let expected = TargetReport {
            data: Some(StaticReport {
                data: Static {
                    ship_type: Some(36),
                    call_sign: Some("DABC".into()),
                    imo: None,
                    size,
                },
                has_call_sign: true,
            }),
            ..TargetReport::default()
        };
        let part = part(ClassBStaticPart::B {
            ship_type: 36,
            vendor_id: None,
            model: 0,
            serial: 0,
            call_sign: Some("DABC".to_owned()),
            size: given,
            epfd: None,
            vdes: None,
        });
        assert_eq!(part, expected);
    }
}

#[test]
fn a_long_range_message_is_coarse() {
    let expected = MotionReport {
        motion: Motion {
            heading: None,
            fix: None,
            status: Some(NavigationStatus::Fishing),
            coarse: true,
            ..expected_motion(540)
        },
        outdated: false,
        second: None,
        replaces: Replaces::Coarse,
    };
    let report = of(&AisMessage::LongRange(long_range()));
    assert_eq!(report.motion, Some(expected));
    assert_eq!(report.kind, None);
}

// Criterion 1: a distress beacon, and criterion 17.
#[test]
fn a_safety_text_is_about_a_beacon_only_if_a_beacon_sent_it() {
    let text = |mmsi, text: &str| {
        of(&AisMessage::SafetyBroadcast(SafetyBroadcast {
            header: header(14, mmsi),
            text: Some(text.to_owned()),
        }))
    };
    let cases = [
        ("MOB ACTIVE", BeaconState::Active),
        ("MOB TEST", BeaconState::Test),
        ("MOB OFF", BeaconState::Off),
        ("MOB CANCEL", BeaconState::Cancelled),
        ("HELLO", BeaconState::Unknown),
    ];
    for (said, state) in cases {
        let kept = TargetReport {
            safety: Some(SafetyText {
                to: None,
                text: said.into(),
            }),
            ..TargetReport::default()
        };
        // A text that says a state is the beacon's state; any other is a message too (SPEC-0079).
        let expected = TargetReport {
            beacon: Some(state),
            safety: kept
                .safety
                .clone()
                .filter(|_| state == BeaconState::Unknown),
            ..TargetReport::default()
        };
        assert_eq!(text(MOB, said), expected);
        assert_eq!(text(SHIP, said), kept);
    }
}

// Rules, "A message that says nothing about its sender".
#[test]
fn the_other_messages_say_only_that_the_sender_is_there() {
    for message_type in [6u32, 7, 8, 10, 12, 13, 14, 15, 16, 17, 20, 22, 23, 25, 26] {
        // Zeros after the header, as long as the type needs them.
        let message = (40..=424).find_map(|length: u32| {
            let head = u64::from(message_type) << 32 | u64::from(SHIP);
            let bit = |i: u32| i < 38 && head >> (37 - i) & 1 == 1;
            ais::decode(&Bits::from_bits((0..length).map(bit))).ok()
        });
        let message = message.expect("a length that decodes");
        assert_eq!(of(&message), TargetReport::default(), "{message_type}");
    }
    let unknown = AisMessage::Other(ais::Other {
        header: header(60, SHIP),
    });
    assert_eq!(said(&unknown, false, talker("AI")), Said::Nothing);
}

// "Not current" (criterion 4).
#[test]
fn a_position_that_the_message_calls_old_is_outdated() {
    let old = LongRange {
        current_position: false,
        ..long_range()
    };
    assert!(motion_of(&AisMessage::LongRange(old)).outdated);
    let lost = SlotAidToNavigation {
        status: ais::AidStatus::OffStationUnknown,
        ..slot_aid(STILL)
    };
    assert!(motion_of(&AisMessage::SlotAidToNavigation(lost)).outdated);
    let stamps = [
        (TimeStamp::Second(0), Some(Fix::Live)),
        (TimeStamp::NotAvailable, None),
        (TimeStamp::Manual, Some(Fix::Manual)),
        (TimeStamp::DeadReckoning, Some(Fix::DeadReckoning)),
        (TimeStamp::Inoperative, Some(Fix::Inoperative)),
    ];
    for (time_stamp, fix) in stamps {
        let message = PositionReport {
            time_stamp,
            ..class_a(SHIP)
        };
        let report = motion_of(&AisMessage::PositionReport(message));
        assert_eq!(report.motion.fix, fix);
    }
}

// Criterion 6: the table, in knots and seconds.
#[test]
fn how_long_a_position_report_is_fresh() {
    use NavStatus::{AtAnchor, Moored, UnderWayEngine};
    let class_a_cases = [
        (SHIP, UnderWayEngine, Some(0.0), 60),
        (SHIP, UnderWayEngine, None, 60),
        (SHIP, AtAnchor, Some(3.0), 540),
        (SHIP, AtAnchor, Some(3.1), 60),
        (SHIP, Moored, None, 540),
        (MOB, AtAnchor, None, 180),
        (MOB, UnderWayEngine, Some(20.0), 180),
    ];
    for (mmsi, status, knots, seconds) in class_a_cases {
        let message = PositionReport {
            status,
            speed: knots.map(|knots| knots * KNOT),
            ..class_a(mmsi)
        };
        let report = motion_of(&AisMessage::PositionReport(message));
        let expected = Duration::from_secs(seconds);
        assert_eq!(report.motion.fresh_for, expected, "{status:?} {knots:?}");
    }
    let class_b_cases = [
        (SHIP, true, None, 540),
        (SHIP, false, Some(1.9), 540),
        (SHIP, false, Some(2.0), 90),
        (SHIP, false, Some(14.0), 90),
        (SHIP, false, Some(14.1), 60),
        (SHIP, true, Some(14.1), 90),
        (MOB, true, Some(5.0), 180),
    ];
    for (mmsi, carrier_sense, knots, seconds) in class_b_cases {
        let message = ClassBPosition {
            carrier_sense,
            speed: knots.map(|knots| knots * KNOT),
            ..class_b(mmsi)
        };
        let report = motion_of(&AisMessage::ClassBPosition(message));
        let expected = Duration::from_secs(seconds);
        assert_eq!(report.motion.fresh_for, expected, "{knots:?}");
    }
}

#[test]
fn every_status_has_its_name() {
    use NavigationStatus as To;
    let cases = [
        (NavStatus::UnderWayEngine, Some(To::UnderWayEngine)),
        (NavStatus::AtAnchor, Some(To::AtAnchor)),
        (NavStatus::NotUnderCommand, Some(To::NotUnderCommand)),
        (
            NavStatus::RestrictedManoeuvrability,
            Some(To::RestrictedManoeuvrability),
        ),
        (
            NavStatus::ConstrainedByDraught,
            Some(To::ConstrainedByDraught),
        ),
        (NavStatus::Moored, Some(To::Moored)),
        (NavStatus::Aground, Some(To::Aground)),
        (NavStatus::Fishing, Some(To::Fishing)),
        (NavStatus::UnderWaySailing, Some(To::UnderWaySailing)),
        (NavStatus::ReservedHsc, Some(To::Reserved)),
        (NavStatus::ReservedWig, Some(To::Reserved)),
        (NavStatus::TowingAstern, Some(To::TowingAstern)),
        (NavStatus::PushingAhead, Some(To::PushingAhead)),
        (NavStatus::Reserved, Some(To::Reserved)),
        (NavStatus::AisSartActive, Some(To::BeaconActive)),
        (NavStatus::Undefined, None),
    ];
    for (from, to) in cases {
        assert_eq!(status(from), to);
    }
    assert_eq!(
        turn_rate(RateOfTurn::RightBeyondRange),
        TurnRate::ToStarboard
    );
    assert_eq!(turn_rate(RateOfTurn::LeftBeyondRange), TurnRate::ToPort);
}

#[test]
fn every_station_and_status_of_an_aid_has_its_name() {
    let stations = [
        (ais::AidStation::Floating, AidStation::Floating),
        (ais::AidStation::Fixed, AidStation::Fixed),
        (
            ais::AidStation::SyntheticPredicted,
            AidStation::SyntheticPredicted,
        ),
        (
            ais::AidStation::SyntheticMonitored,
            AidStation::SyntheticMonitored,
        ),
        (ais::AidStation::Virtual, AidStation::Virtual),
        (ais::AidStation::Mobile, AidStation::Mobile),
        (ais::AidStation::Reserved(7), AidStation::Reserved(7)),
    ];
    for (from, to) in stations {
        assert_eq!(aid_station(from), to);
    }
    let statuses = [
        (ais::AidStatus::OnStation, AidStatus::OnStation),
        (
            ais::AidStatus::NotProperlyVisible,
            AidStatus::NotProperlyVisible,
        ),
        (
            ais::AidStatus::IntendedPosition,
            AidStatus::IntendedPosition,
        ),
        (
            ais::AidStatus::OffStationUnknown,
            AidStatus::OffStationUnknown,
        ),
        (ais::AidStatus::OffStation, AidStatus::OffStation),
        (ais::AidStatus::Adrift, AidStatus::Adrift),
        (ais::AidStatus::Removed, AidStatus::Removed),
        (ais::AidStatus::Temporary, AidStatus::Temporary),
        (ais::AidStatus::UnmarkedHazard, AidStatus::UnmarkedHazard),
        (
            ais::AidStatus::UnmarkedObstruction,
            AidStatus::UnmarkedObstruction,
        ),
        (ais::AidStatus::Reserved(14), AidStatus::Reserved(14)),
    ];
    for (from, to) in statuses {
        assert_eq!(aid_status(from), to);
    }
}

// Criterion 9.
#[test]
fn only_a_position_report_of_a_transponder_says_the_own_mmsi() {
    let own = |message: &AisMessage| said(message, true, talker("AI"));
    let position = AisMessage::PositionReport(class_a(SHIP));
    let extended = AisMessage::ClassBExtended(class_b_extended());
    let positions = [
        position.clone(),
        AisMessage::ClassBPosition(class_b(SHIP)),
        extended,
    ];
    for message in &positions {
        assert_eq!(own(message), Said::OwnMmsi(SHIP));
    }
    assert_eq!(said(&position, true, talker("BS")), Said::Nothing);
    let others = [
        AisMessage::StaticAndVoyage(voyage()),
        AisMessage::BaseStation(base(4)),
        AisMessage::LongRange(long_range()),
        AisMessage::SlotAidToNavigation(slot_aid(STILL)),
    ];
    for message in &others {
        assert_eq!(own(message), Said::Nothing);
    }
}

// SPEC-0079 criteria 1 to 3, 8 and 14.
#[test]
fn safety_texts_and_extents_are_told() {
    let broadcast = |mmsi, text: Option<&str>| {
        of(&AisMessage::SafetyBroadcast(SafetyBroadcast {
            header: header(14, mmsi),
            text: text.map(Into::into),
        }))
    };
    let said = |to, text: &str| {
        Some(SafetyText {
            to,
            text: text.into(),
        })
    };
    assert_eq!(
        broadcast(SHIP, Some("MOB ACTIVE")).safety,
        said(None, "MOB ACTIVE")
    );
    assert_eq!(broadcast(SHIP, None).safety, None);
    assert_eq!(broadcast(MOB, Some("MOB ACTIVE")).safety, None);
    assert_eq!(broadcast(MOB, Some("MOB CANCEL")).safety, None);
    assert_eq!(broadcast(MOB, Some("HELP")).safety, said(None, "HELP"));
    let addressed = of(&AisMessage::AddressedSafety(AddressedSafety {
        header: header(12, SHIP),
        addressed: Addressed {
            sequence: 0,
            destination: Mmsi(MOB),
            retransmit: false,
        },
        text: Some("CALL ME".into()),
    }));
    assert_eq!(addressed.safety, said(Some(MOB), "CALL ME"));

    let part = |extent| of(&AisMessage::SlotAidToNavigation(slot_aid(extent))).extent;
    let told = |extent| {
        Some(ExtentReport {
            extent,
            position: place(),
            more: false,
        })
    };
    let bearing = Angle::from_degrees(45.0);
    for (sent, kept) in [
        (
            AidExtent::Structure {
                radius: Some(3.0),
                height: Some(2.5),
            },
            Extent::Structure {
                radius: Some(3.0),
                height: Some(2.5),
            },
        ),
        (STILL, Extent::SwingCircle { radius: None }),
        (
            AidExtent::Movement {
                course: ais::AidCourse::Tethered,
                speed: Some(1.0),
            },
            Extent::Movement {
                course: Course::Tethered,
                speed: Some(1.0),
            },
        ),
        (
            AidExtent::PolygonCorner {
                number: 2,
                lines: 4,
            },
            Extent::PolygonCorner {
                number: 2,
                lines: 4,
            },
        ),
        (
            AidExtent::Circle {
                radius: Some(100.0),
            },
            Extent::Circle {
                radius: Some(100.0),
            },
        ),
        (
            AidExtent::Line {
                kind: AidLineKind::SectorSide,
                bearing,
                length: Some(10.0),
            },
            Extent::Line {
                kind: AidLine::SectorSide,
                bearing,
                length: Some(10.0),
            },
        ),
    ] {
        assert_eq!(part(sent), told(kept), "{sent:?}");
    }
    assert_eq!(
        part(AidExtent::Raw {
            kind: 0,
            a: 1,
            b: 2
        }),
        None
    );

    let mut lost = slot_aid(STILL);
    lost.status = ais::AidStatus::OffStationUnknown;
    lost.more_extents = true;
    let kept = of(&AisMessage::SlotAidToNavigation(lost))
        .extent
        .expect("a part");
    assert_eq!((kept.position, kept.more), (None, true));
}
