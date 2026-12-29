//! Tests for SPEC-0051, criterion 12: the values as text.

use std::sync::Arc;
use std::time::Duration;

use engine_api::CourseReport;
use engine_api::CourseSays;
use engine_api::ExtentReport;
use engine_api::KindReport;
use engine_api::MotionReport;
use engine_api::Replaces;
use engine_api::SafetyText;
use engine_api::TargetReport;
use engine_api::{Acknowledgement, Alert, AlertId, Change, Condition, Details, Identity, Origin};
use engine_api::{CrossTrackError, Method, Range, SteerTo};
use engine_api::{Extent, Motion};
use engine_api::{Key, Monotonic, Quality, SourceId, Value};
use engine_api::{Priority, Silence, Subject, Transition};
use geodesy::{Angle, Position};
use ingest::mapping::ROWS;
use navcore::store::Config;
use navcore::store::PathConfig;
use navcore::store::Report;
use navcore::store::SourcePattern;
use navcore::store::Store;

use engine_api::{DateSource, EngineDate, View};

use super::*;

fn ms(millis: u64) -> Monotonic {
    Monotonic::from_millis(millis)
}

fn number(store: &mut Store, path: &str, source: &str, at: u64) {
    let value = Report::Value {
        value: Value::Number(1.5),
        quality: Quality::Good,
    };
    let key = Key::own(path).expect("path");
    let source = SourceId::new(source);
    store.apply(ms(at), &key, &source, value);
}

fn text(store: &Store, now: u64) -> String {
    let mut out = Vec::new();
    write_values(&mut out, &View::new(store.cell().load(), ms(now))).expect("a vector takes it");
    String::from_utf8(out).expect("text")
}

#[test]
fn every_path_of_the_mapping_is_printed_with_its_unit() {
    let units = [
        ("environment.depth.belowKeel", "m"),
        ("environment.depth.belowSurface", "m"),
        ("environment.depth.belowTransducer", "m"),
        ("environment.current.drift", "m/s"),
        ("environment.current.setMagnetic", "rad"),
        ("environment.current.setTrue", "rad"),
        ("environment.depth.surfaceToTransducer", "m"),
        ("environment.depth.transducerToKeel", "m"),
        ("environment.water.salinity", ""),
        ("navigation.attitude.pitch", "rad"),
        ("navigation.attitude.roll", "rad"),
        ("propulsion.engine0.revolutions", "Hz"),
        ("propulsion.engine1.revolutions", "Hz"),
        ("propulsion.engine2.revolutions", "Hz"),
        ("propulsion.engine3.revolutions", "Hz"),
        ("propulsion.engine4.revolutions", "Hz"),
        ("propulsion.shaft0.revolutions", "Hz"),
        ("propulsion.shaft1.revolutions", "Hz"),
        ("propulsion.shaft2.revolutions", "Hz"),
        ("propulsion.shaft3.revolutions", "Hz"),
        ("propulsion.shaft4.revolutions", "Hz"),
        ("environment.outside.dewPointTemperature", "K"),
        ("environment.outside.pressure", "Pa"),
        ("environment.outside.relativeHumidity", ""),
        ("environment.outside.temperature", "K"),
        ("environment.water.temperature", "K"),
        ("environment.wind.angleApparent", "rad"),
        ("environment.wind.angleTrueWater", "rad"),
        ("environment.wind.directionMagnetic", "rad"),
        ("environment.wind.directionTrue", "rad"),
        ("environment.wind.speedApparent", "m/s"),
        ("environment.wind.speedOverGround", "m/s"),
        ("environment.heave", "m"),
        ("performance.tackMagnetic", "rad"),
        ("performance.targetAngle", "rad"),
        ("performance.targetSpeed", "m/s"),
        ("performance.velocityMadeGood", "m/s"),
        ("environment.wind.speedTrue", "m/s"),
        ("navigation.courseOverGroundMagnetic", "rad"),
        ("navigation.courseOverGroundTrue", "rad"),
        ("navigation.gnss.antennaAltitude", "m"),
        ("navigation.gnss.differentialAge", "s"),
        ("navigation.gnss.differentialReference", ""),
        ("navigation.gnss.geoidalSeparation", "m"),
        ("navigation.gnss.horizontalDilution", ""),
        ("navigation.gnss.positionDilution", ""),
        ("navigation.gnss.positionError", "m"),
        ("navigation.gnss.satellites", ""),
        ("navigation.gnss.verticalDilution", ""),
        ("navigation.headingMagnetic", "rad"),
        ("navigation.headingTrue", "rad"),
        ("navigation.log", "m"),
        ("navigation.magneticDeviation", "rad"),
        ("navigation.magneticVariation", "rad"),
        ("navigation.rateOfTurn", "rad/s"),
        ("navigation.speedOverGround", "m/s"),
        ("navigation.speedThroughWater", "m/s"),
        ("navigation.speedThroughWaterTransverse", "m/s"),
        ("navigation.trip.log", "m"),
        ("steering.rudderAngle", "rad"),
    ];
    // Positions, times and codes (SPEC-0053) are not numbers; their own tests print them.
    let not_numbers = [
        "navigation.position",
        "navigation.datetime",
        "navigation.gnss.methodQuality",
        "navigation.gnss.integrity",
        "navigation.gnss.fixDimension",
    ];
    for row in ROWS {
        assert!(
            not_numbers.contains(&row.path) || units.iter().any(|(p, _)| *p == row.path),
            "no unit is expected for {}",
            row.path
        );
    }
    for (path, unit) in units {
        let mut store = Store::new(Config::new());
        number(&mut store, path, "a", 0);
        store.tick(ms(100));
        assert_eq!(
            text(&store, 100),
            format!("{path} 1.5000 {unit} from a age 0.1 s\n")
        );
    }
}

// SPEC-0053, criterion 8.
#[test]
fn a_code_is_printed_as_it_is_with_no_unit() {
    for (path, word) in [
        ("navigation.gnss.methodQuality", "Estimated (DR) mode"),
        ("navigation.gnss.integrity", "no Integrity checking"),
        ("navigation.gnss.fixDimension", "3D"),
    ] {
        let mut store = Store::new(Config::new());
        let value = Report::good(Value::Code(word.into()));
        let key = Key::own(path).expect("path");
        store.apply(ms(0), &key, &SourceId::new("a"), value);
        store.tick(ms(100));
        assert_eq!(
            text(&store, 100),
            format!("{path} {word} from a age 0.1 s\n")
        );
    }
}

#[test]
fn a_position_is_in_degrees() {
    let mut store = Store::new(Config::new());
    let value = Report::Value {
        value: Value::Position(Position::from_degrees(48.5, -11.25).expect("position")),
        quality: Quality::Good,
    };
    let key = Key::own("navigation.position").expect("path");
    let source = SourceId::new("a");
    store.apply(ms(0), &key, &source, value);
    store.tick(ms(0));
    assert_eq!(
        text(&store, 0),
        "navigation.position 48.500000 -11.250000 deg from a age 0.0 s\n"
    );
}

// SPEC-0063, criterion 12.
#[test]
fn fresh_but_unselected_is_not_used() {
    let path = "navigation.speedOverGround";
    let settings = PathConfig::new(Duration::from_secs(5))
        .expect("a timeout")
        .with_pattern_priority(vec![SourcePattern::Between {
            prefix: "listed".into(),
            suffix: "".into(),
        }]);
    let config = Config::new().with_path(Key::own(path).expect("path"), settings);
    let mut store = Store::new(config);
    number(&mut store, path, "other", 0);
    store.tick(ms(0));
    assert_eq!(
        text(&store, 0),
        format!("{path} 1.5000 m/s from other age 0.0 s not used\n")
    );
    // Once it is old, that is what matters.
    assert_eq!(
        text(&store, 6000),
        format!("{path} 1.5000 m/s from other age 6.0 s stale\n")
    );
}

#[test]
fn a_selected_value_read_after_its_timeout_is_stale() {
    let mut store = Store::new(Config::new());
    number(&mut store, "navigation.log", "a", 0);
    store.tick(ms(0));
    assert!(text(&store, 6000).ends_with("age 6.0 s stale\n"));
}

// SPEC-0086, criterion 11.
#[test]
fn a_path_that_only_nmea2000_fills_is_printed() {
    let mut store = Store::new(Config::new());
    number(&mut store, "steering.trimTab.port", "a", 0);
    store.tick(ms(0));
    assert!(text(&store, 0).starts_with("steering.trimTab.port 1.5000 "));
}

// SPEC-0086, criterion 11: the paths that are made for an instance have their units too.
#[test]
fn the_values_of_an_engine_a_tank_and_a_battery_have_their_units() {
    for (path, unit) in [
        ("propulsion.engine0.runTime", "s"),
        ("electrical.batteries.1.capacity.timeRemaining", "s"),
        ("tanks.fuel.0.capacity", "m3"),
        ("propulsion.engine0.alternatorVoltage", "V"),
        ("propulsion.engine0.boostPressure", "Pa"),
    ] {
        let mut store = Store::new(Config::new());
        number(&mut store, path, "a", 0);
        store.tick(ms(0));
        let expected = format!("{path} 1.5000 {unit} from a ");
        assert!(
            text(&store, 0).starts_with(&expected),
            "{}",
            text(&store, 0)
        );
    }
}

// A fuel rate of 5 l/h is 0.000001389 m3/s.
#[test]
fn a_small_fuel_rate_is_not_printed_as_zero() {
    let mut store = Store::new(Config::new());
    let key = Key::own("propulsion.engine0.fuel.rate").expect("path");
    let rate = Report::good(Value::Number(5.0e-3 / 3600.0));
    store.apply(ms(0), &key, &SourceId::new("a"), rate);
    store.tick(ms(0));
    let line = text(&store, 0);
    assert!(line.contains("fuel.rate 0.000001389 m3/s "), "{line}");
}

// --- SPEC-0066, criterion 14 -----------------------------------------------------------------------

fn targets(store: &mut Store, now: u64) -> String {
    store.tick(ms(now));
    let mut out = Vec::new();
    write_targets(&mut out, &View::new(store.cell().load(), ms(now))).expect("a vector takes it");
    String::from_utf8(out).expect("text")
}

fn moving() -> MotionReport {
    MotionReport {
        motion: Motion {
            position: Some(Position::from_degrees(53.5, -9.25).expect("a position")),
            speed: Some(5.0),
            ..Motion::new(Duration::from_secs(60))
        },
        outdated: false,
        second: None,
        replaces: Replaces::Always,
    }
}

#[test]
fn a_target_is_printed_with_what_is_known_and_how_far_it_is_live() {
    let source = SourceId::new("a");
    let whole = |outdated| TargetReport {
        kind: Some(KindReport::Is(Kind::ClassB)),
        name: Some(Some("ANNA".into())),
        motion: Some(MotionReport {
            outdated,
            second: None,
            ..moving()
        }),
        ..TargetReport::default()
    };
    let start =
        "target 002110001 class B ANNA position 53.500000 -9.250000 deg speed 5.0000 m/s from a";
    for (outdated, now, end) in [
        (false, 60_000, "age 60.0 s\n"),
        (false, 60_001, "age 60.0 s stale\n"),
        (true, 60_000, "age 60.0 s last known suspect\n"),
        (true, 61_000, "age 61.0 s last known suspect stale\n"),
    ] {
        let mut store = Store::new(Config::new());
        store.apply_target(ms(0), 2_110_001, &source, whole(outdated));
        assert_eq!(targets(&mut store, now), format!("{start} {end}"));
    }
}

#[test]
fn a_target_with_no_position_says_so() {
    let mut store = Store::new(Config::new());
    let source = SourceId::new("a");
    let report = TargetReport {
        beacon: Some(BeaconState::Active),
        ..TargetReport::default()
    };
    store.apply_target(ms(0), 972_000_001, &source, report);
    store.apply_own_mmsi(ms(0), &source, 211_000_001);
    let report = TargetReport {
        name: Some(None),
        ..TargetReport::default()
    };
    store.apply_target(ms(500), 211_000_001, &source, report);
    assert_eq!(
        targets(&mut store, 1000),
        "target 211000001 unknown (own vessel) no position, heard 0.5 s ago\n\
         target 972000001 man overboard ACTIVE no position, heard 1.0 s ago\n"
    );
}

#[test]
fn every_kind_and_state_has_its_word() {
    let kinds = [
        (Kind::ClassA, "class A"),
        (Kind::ClassB, "class B"),
        (Kind::BaseStation, "base station"),
        (Kind::Aircraft, "aircraft"),
        (Kind::AidToNavigation, "aid to navigation"),
        (Kind::Distress(DistressBeacon::Sart), "SART"),
        (
            Kind::Distress(DistressBeacon::ManOverboard),
            "man overboard",
        ),
        (Kind::Distress(DistressBeacon::Epirb), "EPIRB"),
        (Kind::Unknown, "unknown"),
    ];
    for (kind, name) in kinds {
        assert_eq!(kind_name(kind), name);
    }
    let states = [
        (BeaconState::Active, "ACTIVE"),
        (BeaconState::Test, "test"),
        (BeaconState::Off, "off"),
        (BeaconState::Cancelled, "cancelled"),
        (BeaconState::Unknown, "state unknown"),
    ];
    for (state, name) in states {
        assert_eq!(beacon_name(state), name);
    }
}

// SPEC-0068, criterion 8.
#[test]
fn a_time_is_printed_as_a_date_and_a_time() {
    for (time, text_of_it) in [
        (1_709_251_199_250, "2024-02-29T23:59:59.250Z"),
        (1_709_251_200_000, "2024-03-01T00:00:00.000Z"),
        (0, "1970-01-01T00:00:00.000Z"),
        (-1, "1969-12-31T23:59:59.999Z"),
        (951_782_400_000, "2000-02-29T00:00:00.000Z"),
        (4_102_444_799_999, "2099-12-31T23:59:59.999Z"),
        (4_107_542_400_000, "2100-03-01T00:00:00.000Z"),
    ] {
        let mut store = Store::new(Config::new());
        let key = Key::own("navigation.datetime").expect("path");
        let value = Report::good(Value::Time(time));
        store.apply(ms(0), &key, &SourceId::new("a"), value);
        store.tick(ms(100));
        let expected = format!("navigation.datetime {text_of_it} from a age 0.1 s\n");
        assert_eq!(text(&store, 100), expected);
    }
}

// --- SPEC-0069, criterion 14 -----------------------------------------------------------------------

#[test]
fn a_received_course_is_printed_with_what_it_has() {
    let direction = |degrees| Some(Angle::from_degrees(degrees));
    let range = |distance, bearing_true, bearing_magnetic| {
        let method = Method::NotStated;
        Some((
            1,
            Range {
                distance,
                bearing_true,
                bearing_magnetic,
                method,
            },
        ))
    };
    let error = |steer| {
        Some((
            1,
            CrossTrackError {
                distance: 55.56,
                steer,
            },
        ))
    };
    let whole = CourseSays {
        names_destination: true,
        destination: Some("WPT1".into()),
        position: Position::from_degrees(53.5, -9.25).ok(),
        leg: Some(1),
        range: range(Some(4630.0), direction(90.0), direction(45.0)),
        cross_track_error: error(Some(SteerTo::Port)),
        ..CourseSays::default()
    };
    let other = CourseSays {
        position: None,
        destination: None,
        range: None,
        cross_track_error: error(Some(SteerTo::Starboard)),
        ..whole.clone()
    };
    let alone = CourseSays {
        cross_track_error: error(None),
        ..CourseSays::default()
    };
    let cases = [
        (
            whole,
            "received course from a to WPT1 at 53.500000 -9.250000 deg distance 4630.0 m \
             bearing 1.5708 rad true bearing 0.7854 rad magnetic off track 55.6 m steer to port\n",
        ),
        (
            other,
            "received course from a off track 55.6 m steer to starboard\n",
        ),
        (alone, "received course from a off track 55.6 m\n"),
    ];
    for (says, expected) in cases {
        let mut store = Store::new(Config::new());
        let statement = CourseReport {
            source: SourceId::new("aRMB"),
            says: Some(says),
        };
        store.apply_course(ms(0), &SourceId::new("a"), statement);
        store.tick(ms(0));
        let print = |now| {
            let mut out = Vec::new();
            write_received_course(&mut out, &View::new(store.cell().load(), ms(now)))
                .expect("written");
            String::from_utf8(out).expect("text")
        };
        assert_eq!(print(5000), expected);
        assert_eq!(print(5001), "");
    }
}

// SPEC-0075, criterion 8: the unit of every kind of path that can be assigned.
#[test]
fn the_units_of_assigned_paths() {
    for (path, expected) in [
        ("environment.inside.refrigerator.temperature", "K"),
        ("environment.inside.pressure", "Pa"),
        ("propulsion.port.oilPressure", "Pa"),
        ("tanks.gas.1.pressure", "Pa"),
        ("environment.inside.relativeHumidity", ""),
        ("navigation.attitude.yaw", "rad"),
        ("propulsion.port.revolutions", "Hz"),
        ("electrical.batteries.house.voltage", "V"),
        ("propulsion.port.alternatorVoltage", "V"),
        ("electrical.batteries.house.current", "A"),
        ("tanks.fuel.1.currentVolume", "m3"),
        ("environment.water.salinity", ""),
        // Not a current of electricity.
        ("environment.current.drift", "m/s"),
        ("some.other.current", ""),
    ] {
        assert_eq!(unit(path), expected, "{path}");
    }
}

// SPEC-0079 criterion 15.
#[test]
fn safety_messages_and_parts_are_printed() {
    let mut store = Store::new(Config::new());
    let source = SourceId::new("nmea0183:own:AIVDM");
    let says = |to, text: &str| TargetReport {
        safety: Some(SafetyText {
            to,
            text: text.into(),
        }),
        ..TargetReport::default()
    };
    store.apply_target(ms(1_000), 2_111_000, &source, says(None, "NAV WARNING"));
    store.apply_target(
        ms(1_000),
        211_000_001,
        &source,
        says(Some(211_000_002), "CALL"),
    );
    for extent in [
        Extent::Circle {
            radius: Some(100.0),
        },
        Extent::PolygonCorner {
            number: 2,
            lines: 4,
        },
    ] {
        let report = TargetReport {
            extent: Some(ExtentReport {
                extent,
                position: Some(Position::from_degrees(53.5, -9.25).expect("a position")),
                more: true,
            }),
            ..TargetReport::default()
        };
        store.apply_target(ms(1_000), 992_111_001, &source, report);
    }
    let printed = targets(&mut store, 3_000);
    for line in [
        "message 002111000 to all age 2.0 s: NAV WARNING",
        "message 211000001 to 211000002 age 2.0 s: CALL",
        "part 992111001 circle radius 100 m at 53.500000 -9.250000 deg",
        "part 992111001 polygon corner 2 of 4 lines at 53.500000 -9.250000 deg",
    ] {
        assert!(printed.lines().any(|l| l == line), "{line} in {printed}");
    }
}

fn alert(id: u64, subject: Subject, priority: Priority, condition: Condition) -> Alert {
    Alert {
        id: AlertId(id),
        identity: Identity {
            kind: "source.lost".into(),
            subject,
            origin: Origin::Engine("store".into()),
        },
        priority,
        condition,
        details: Details::default(),
        raised: ms(0),
        changed: ms(0),
        ended: None,
        acknowledged: None,
        silence: None,
        escalated: None,
    }
}

// SPEC-0104, criterion 8.
#[test]
fn the_alerts_are_listed_with_who_took_them() {
    let mut taken = alert(
        2,
        Subject::Target(2_275_000),
        Priority::Alarm,
        Condition::Ended,
    );
    taken.acknowledged = Some(Acknowledgement {
        actor: "cli".to_owned(),
        at: ms(1),
    });
    taken.silence = Some(Silence {
        actor: "deck".to_owned(),
        at: ms(1),
        until: ms(2),
    });
    let list = vec![
        alert(
            1,
            Subject::OwnVessel,
            Priority::Emergency,
            Condition::Active,
        ),
        taken,
        alert(
            3,
            Subject::Instance("port".into()),
            Priority::Warning,
            Condition::Unknown,
        ),
        alert(
            4,
            Subject::Output("horn".into()),
            Priority::Caution,
            Condition::Active,
        ),
    ];
    let store = Store::new(Config::new());
    let view = View::new(store.cell().load(), ms(5)).with_alerts(Arc::new(list));
    let mut out = Vec::new();
    write_alerts(&mut out, &view).expect("a vector takes it");
    assert_eq!(
        String::from_utf8(out).expect("text"),
        "alert 1: emergency source.lost own vessel, active\n\
         alert 2: alarm source.lost target 002275000, ended, acknowledged by cli, silenced by deck\n\
         alert 3: warning source.lost device port, unknown\n\
         alert 4: caution source.lost output horn, active\n"
    );
}

// SPEC-0104: a line for each transition.
#[test]
fn every_change_of_an_alert_has_its_words() {
    let changes = [
        (Change::Raised, "raised"),
        (Change::Updated, "updated"),
        (Change::Silenced, "silenced"),
        (Change::SilenceEnded, "silence ended"),
        (Change::Escalated, "escalated"),
        (Change::Acknowledged, "acknowledged"),
        (Change::Unknown, "condition unknown"),
        (Change::Ended, "condition ended"),
        (Change::Returned, "returned"),
        (Change::Removed, "removed"),
    ];
    for (change, words) in changes {
        let transition = Transition {
            sequence: 1,
            change,
            alert: alert(
                7,
                Subject::Source("gps".into()),
                Priority::Caution,
                Condition::Active,
            ),
        };
        assert_eq!(
            transition_words(&transition),
            format!("alert 7 {words}: caution source.lost source gps")
        );
    }
}

// SPEC-0126, criteria 12 and 13.
#[test]
fn a_datum_caution_names_the_datum_without_what_would_steer_the_terminal() {
    let mut warned = alert(
        1,
        Subject::Source("nmea0183:gps:GPDTM".into()),
        Priority::Caution,
        Condition::Active,
    );
    warned.identity.kind = "gnss.datum-not-wgs84".into();
    warned.details.text = Some("P9\u{1b}[2J\u{202e}0\u{2066}".to_owned());
    let store = Store::new(Config::new());
    let view = View::new(store.cell().load(), ms(5)).with_alerts(Arc::new(vec![warned]));
    let mut out = Vec::new();
    write_alerts(&mut out, &view).expect("a vector takes it");
    assert_eq!(
        String::from_utf8(out).expect("text"),
        "alert 1: caution gnss.datum-not-wgs84 source nmea0183:gps:GPDTM (datum P9[2J0), active\n"
    );
}

// SPEC-0143, criterion 12: what the print shows of the course.
#[test]
fn the_course_is_printed_with_its_leg() {
    let here = engine_api::Position::from_degrees(48.0, -4.0).expect("a position");
    let course = engine_api::ActiveCourse {
        destination: engine_api::CoursePoint {
            position: here,
            name: "Mark\n2".to_owned(),
        },
        leg_start: here,
        method: engine_api::LegMethod::Rhumb,
        margins: None,
        route: None,
        arrived: false,
        restored: true,
        values: Some(engine_api::LegValues {
            distance: 1_852.0,
            bearing: geodesy::Angle::from_degrees(45.0),
            track: geodesy::Angle::from_degrees(45.0),
            cross_track: 12.0,
            steer: Some(engine_api::SteerTo::Port),
            closing_speed: Some(3.0),
            time_to_go: Some(600.0),
            magnetic: None,
        }),
    };
    let print = |course: engine_api::ActiveCourse| {
        let store = Store::new(Config::new());
        let view = View::new(store.cell().load(), ms(0)).with_course(Some(course));
        let mut out = Vec::new();
        write_course(&mut out, &view).expect("written");
        String::from_utf8(out).expect("text")
    };
    assert_eq!(
        print(course.clone()),
        "course to 48.000000 -4.000000 Mark2, restored, 1852 m on 045, off 12 m steer port, 10 min to go\n"
    );
    let unseen = engine_api::ActiveCourse {
        values: None,
        restored: false,
        arrived: true,
        ..course
    };
    assert_eq!(
        print(unseen),
        "course to 48.000000 -4.000000 Mark2, arrived, no position\n"
    );
}

// SPEC-0158 criterion 9.
#[test]
fn the_course_line_says_when_the_route_was_activated() {
    let here = engine_api::Position::from_degrees(48.0, -4.0).expect("a position");
    let print = |activated| {
        let course = engine_api::ActiveCourse {
            destination: engine_api::CoursePoint {
                position: here,
                name: String::new(),
            },
            leg_start: here,
            method: engine_api::LegMethod::Rhumb,
            margins: None,
            route: Some(engine_api::FollowedRoute {
                id: engine_api::Id::parse(&"a".repeat(32)).expect("an id"),
                name: "Round".to_owned(),
                revision: 1,
                reversed: false,
                index: 1,
                points: 3,
                differs: false,
                activated,
            }),
            arrived: false,
            restored: false,
            values: None,
        };
        let store = Store::new(Config::new());
        let view = View::new(store.cell().load(), ms(0)).with_course(Some(course));
        let mut out = Vec::new();
        write_course(&mut out, &view).expect("written");
        String::from_utf8(out).expect("text")
    };
    assert_eq!(
        print(Some(1_797_768_000_000)),
        "course to 48.000000 -4.000000 (point 2 of 3), activated 2026-12-20T12:00:00.000Z, no position\n"
    );
    assert_eq!(
        print(None),
        "course to 48.000000 -4.000000 (point 2 of 3), no position\n"
    );
}

// SPEC-0153 criterion 10.
#[test]
fn the_date_its_source_and_the_computers_difference_are_one_line() {
    let line = |millis, source, computer_ahead| {
        let view =
            View::new(Store::new(Config::new()).cell().load(), ms(0)).with_date(EngineDate {
                millis,
                source,
                computer_ahead,
            });
        let mut out = Vec::new();
        write_date(&mut out, &view).expect("a vector takes it");
        String::from_utf8(out).expect("text")
    };
    let noon = Some(1_797_768_000_000);
    assert_eq!(
        line(noon, DateSource::Satellites, Some(-3_500)),
        "date 2026-12-20T12:00:00.000Z from satellites, computer clock 3.5 s behind\n"
    );
    assert_eq!(
        line(noon, DateSource::Satellites, Some(90_000)),
        "date 2026-12-20T12:00:00.000Z from satellites, computer clock 90.0 s ahead\n"
    );
    assert_eq!(
        line(noon, DateSource::ComputerChecked, Some(0)),
        "date 2026-12-20T12:00:00.000Z from the computer clock, which satellites agree with\n"
    );
    assert_eq!(
        line(noon, DateSource::ComputerUnchecked, Some(0)),
        "date 2026-12-20T12:00:00.000Z from the computer clock, not checked\n"
    );
    assert_eq!(line(None, DateSource::Unknown, None), "date unknown\n");
}

// SPEC-0173, criterion 11.
#[test]
fn each_point_ahead_has_its_distance_and_arrival_in_utc_and_local_time() {
    let point = |name: &str| engine_api::PointArrival {
        position: Position::from_degrees(48.0, 11.0).expect("a position"),
        name: name.to_owned(),
        distance: Some(1234.4),
        seconds: Some(720.0),
        // 2027-01-15 12:00:00 UTC.
        at: Some(1_800_014_400_000),
        local: Some(engine_api::LocalTime {
            zone: "Europe/Berlin".to_owned(),
            offset: 3600,
            local_millis: 1_800_018_000_000,
        }),
    };
    let mut dateless = point("");
    (dateless.at, dateless.local) = (None, None);
    let mut none = dateless.clone();
    none.seconds = None;
    let mut lost = none.clone();
    lost.distance = None;
    let arrivals = engine_api::Arrivals {
        pace: engine_api::Pace::Given(3.0),
        points: vec![point("O\n\u{1b}ne"), dateless, none, lost],
    };
    let mut out = Vec::new();
    write_arrivals(&mut out, &arrivals).expect("written");
    assert_eq!(
        String::from_utf8(out).expect("text"),
        "eta One: 1234 m, 2027-01-15T12:00:00.000Z, 2027-01-15 13:00 UTC+1\n\
         eta point 2: 1234 m, in 12 min\n\
         eta point 3: 1234 m, no estimate\n\
         eta point 4: no position\n"
    );
}
