//! Tests for SPEC-0086: how the records are read.

#![allow(clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;

use super::*;

const DAY: i64 = 24 * 60 * 60 * 1000;

/// Every day of eight centuries, counted one after another.
#[test]
fn a_date_is_written_as_the_calendar_counts_it() {
    let leap = |year: i64| year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    // 1600-01-01 is 135140 days before 1970-01-01.
    let mut days = -135_140;
    for year in 1600..2400 {
        let february = if leap(year) { 29 } else { 28 };
        let months = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        for (month, length) in (1..).zip(months) {
            for day in 1..=length {
                let expected = format!("{year:04}-{month:02}-{day:02}T00:00:00.000Z");
                assert_eq!(utc_text(days * DAY), expected);
                days += 1;
            }
        }
    }
}

#[test]
fn a_time_of_day_is_written_to_the_millisecond() {
    let time = ((23 * 60 + 58) * 60 + 57) * 1000 + 250;
    assert_eq!(utc_text(time), "1970-01-01T23:58:57.250Z");
    assert_eq!(utc_text(-1), "1969-12-31T23:59:59.999Z");
    // Before the year 0 of the count.
    assert_eq!(utc_text(-800_000 * DAY), "-221-09-04T00:00:00.000Z");
}

#[test]
fn instants_count_and_never_go_below_zero() {
    let instant = Monotonic::from_millis(1500);
    assert_eq!(instant.as_nanos(), 1_500_000_000);
    assert_eq!(
        Monotonic::from_secs(2).since(instant),
        Duration::from_millis(500)
    );
    assert_eq!(instant.since(Monotonic::from_secs(2)), Duration::ZERO);
}

#[test]
fn a_path_is_its_text() {
    let path = Path::new("navigation.log").expect("a path");
    assert_eq!(path.as_str(), "navigation.log");
    assert_eq!(SourceId::new("gps").as_str(), "gps");
}

#[test]
fn the_side_to_steer_gives_the_sign_of_a_cross_track_error() {
    let signed = |steer| {
        CrossTrackError {
            distance: 100.0,
            steer,
        }
        .signed()
    };
    assert_eq!(signed(Some(SteerTo::Port)), Some(100.0));
    assert_eq!(signed(Some(SteerTo::Starboard)), Some(-100.0));
    assert_eq!(signed(None), None);
}

#[test]
fn a_distress_beacon_is_known_by_the_start_of_its_number() {
    assert_eq!(DistressBeacon::of(970_000_001), Some(DistressBeacon::Sart));
    assert_eq!(
        DistressBeacon::of(972_999_999),
        Some(DistressBeacon::ManOverboard)
    );
    assert_eq!(DistressBeacon::of(974_123_456), Some(DistressBeacon::Epirb));
    assert_eq!(DistressBeacon::of(971_000_000), None);
    assert_eq!(DistressBeacon::of(211_000_001), None);
}

const AT: Monotonic = Monotonic::from_secs(1000);
const FUTURE: Duration = Duration::from_secs(2);
const FRESH: Duration = Duration::from_secs(10);

fn group<T>(value: T) -> Group<T> {
    Group {
        value,
        source: SourceId::new("a"),
        received: AT,
        quality: Quality::Good,
    }
}

fn part() -> ExtentPart {
    ExtentPart {
        extent: Extent::Circle { radius: None },
        position: None,
    }
}

fn target() -> Target {
    let name: Arc<str> = "NAME".into();
    Target {
        mmsi: 211_000_001,
        kind: Kind::ClassB,
        own: true,
        first_heard: Monotonic::from_secs(1),
        last_heard: Monotonic::from_secs(2),
        max_future: FUTURE,
        motion: Some(group(Motion::new(FRESH))),
        last_position: None,
        details: Arc::new(TargetDetails {
            name: Some(group(Some(name))),
            data: Some(group(Static::default())),
            voyage: None,
            aid: None,
            extents: vec![group(part())],
        }),
        beacon: Some(group(BeaconState::Test)),
    }
}

fn before(by: Duration) -> Monotonic {
    Monotonic::from_nanos(AT.as_nanos() - u64::try_from(by.as_nanos()).expect("small"))
}

#[test]
fn a_target_gives_what_it_holds() {
    let target = target();
    assert_eq!(target.mmsi(), 211_000_001);
    assert_eq!(target.context(), "urn:mrn:imo:mmsi:211000001");
    assert_eq!(target.kind(), Kind::ClassB);
    assert!(target.is_own());
    assert!(
        !Target {
            own: false,
            ..target.clone()
        }
        .is_own()
    );
    assert_eq!(target.first_heard(), Monotonic::from_secs(1));
    assert_eq!(target.last_heard(), Monotonic::from_secs(2));
    assert!(target.name().is_some() && target.data().is_some());
    assert!(target.voyage().is_none() && target.aid().is_none());
    let details = TargetDetails {
        voyage: Some(group(Voyage {
            destination: None,
            arrival: Arrival {
                month: None,
                day: None,
                hour: None,
                minute: None,
            },
            draught: None,
        })),
        aid: Some(group(Aid {
            aid_type: 1,
            off_position: None,
            virtual_aid: None,
            station: None,
            status: None,
        })),
        ..(*target.details).clone()
    };
    let full = Target {
        details: Arc::new(details),
        ..target.clone()
    };
    assert!(full.voyage().is_some() && full.aid().is_some());
    assert_eq!(target.beacon().map(|b| b.value), Some(BeaconState::Test));
    assert!(target.last_position().is_none());
    let last = LastPosition {
        position: geodesy::Position::from_degrees(1.0, 2.0).expect("a position"),
        coarse: false,
    };
    let moved = Target {
        last_position: Some(group(last)),
        ..target.clone()
    };
    assert_eq!(moved.last_position().map(|g| g.value), Some(last));
}

#[test]
fn a_motion_is_fresh_for_its_time_and_not_from_the_far_future() {
    let target = target();
    let fresh = |now| target.motion(now).expect("a motion").freshness;
    assert_eq!(fresh(AT), Freshness::Fresh);
    assert_eq!(fresh(AT.plus(FRESH)), Freshness::Fresh);
    assert_eq!(
        fresh(AT.plus(FRESH + Duration::from_nanos(1))),
        Freshness::Stale
    );
    assert_eq!(fresh(before(FUTURE)), Freshness::Fresh);
    assert_eq!(
        fresh(before(FUTURE + Duration::from_nanos(1))),
        Freshness::Stale
    );
    assert_eq!(target.motion(AT.plus(FRESH)).map(|m| m.age), Some(FRESH));
}

#[test]
fn a_part_of_an_extent_is_given_while_it_is_recent() {
    let target = target();
    let parts = |now| target.extents(now).count();
    assert_eq!(parts(AT), 1);
    assert_eq!(parts(AT.plus(Duration::from_secs(9 * 60))), 1);
    assert_eq!(parts(AT.plus(Duration::from_secs(9 * 60 + 1))), 0);
    assert_eq!(parts(before(FUTURE)), 1);
    assert_eq!(parts(before(FUTURE + Duration::from_nanos(1))), 0);
}

/// A snapshot that holds one of each, as a client over a network would.
#[derive(Debug)]
struct Held {
    target: Target,
    message: SafetyMessage,
}

fn key() -> Key {
    Key::own("navigation.log").expect("a path")
}

fn reading(now: Monotonic) -> Reading {
    Reading {
        value: Value::Number(1.0),
        source: SourceId::new("a"),
        received: AT,
        age: now.since(AT),
        freshness: Freshness::Fresh,
        quality: Quality::Good,
        basis: Basis::Measured,
        valid: None,
        origin: StatementOrigin::Input,
        observation: 1,
    }
}

fn course(now: Monotonic) -> ReceivedCourse {
    ReceivedCourse {
        sender: SourceId::new("plotter"),
        selected: now > AT,
        destination: None,
        origin: None,
        range: None,
        cross_track_error: None,
        track: None,
        closing_speed: None,
        time_to_go: None,
        heading_to_steer: None,
        arrived: None,
        arrival_radius: None,
        follows_route: None,
    }
}

impl Snapshot for Held {
    fn sequence(&self) -> u64 {
        7
    }
    fn published_at(&self) -> Monotonic {
        AT
    }
    fn keys(&self) -> Vec<Key> {
        vec![key()]
    }
    fn get(&self, _: &Key, now: Monotonic) -> Option<Reading> {
        Some(reading(now))
    }
    fn sources(&self, _: &Key, now: Monotonic) -> Vec<SourceReading> {
        vec![SourceReading {
            source: SourceId::new("a"),
            reading: Some(reading(now)),
            health: SourceHealth::Good,
            selected: true,
        }]
    }
    fn targets(&self) -> Box<dyn Iterator<Item = &Target> + '_> {
        Box::new(std::iter::once(&self.target))
    }
    fn target(&self, mmsi: u32) -> Option<&Target> {
        Some(&self.target).filter(|target| target.mmsi == mmsi)
    }
    fn safety_messages(&self) -> Box<dyn Iterator<Item = &SafetyMessage> + '_> {
        Box::new(std::iter::once(&self.message))
    }
    fn received_courses(&self, now: Monotonic) -> Vec<ReceivedCourse> {
        vec![course(now)]
    }
    fn received_course(&self, now: Monotonic) -> Option<ReceivedCourse> {
        Some(course(now))
    }
}

#[test]
fn a_view_reads_its_snapshot_at_its_own_time() {
    let data = Arc::new(Held {
        target: target(),
        message: SafetyMessage {
            from: 1,
            to: None,
            text: "text".into(),
            source: SourceId::new("a"),
            first_heard: AT,
            last_heard: AT,
        },
    });
    let later = AT.plus(Duration::from_secs(3));
    let view = View::new(data.clone(), later);
    assert_eq!(view.data().sequence(), 7);
    assert_eq!(view.age(AT), Duration::from_secs(3));
    assert_eq!(view.keys(), [key()]);
    assert_eq!(view.get(&key()), Some(reading(later)));
    assert_eq!(view.sources(&key()).len(), 1);
    assert_eq!(view.targets().count(), 1);
    let target = view.target(211_000_001).expect("the target");
    assert!(view.target(2).is_none());
    assert_eq!(
        view.motion(target).map(|m| m.age),
        Some(Duration::from_secs(3))
    );
    assert_eq!(view.extents(target).count(), 1);
    assert_eq!(view.safety_messages().count(), 1);
    assert_eq!(view.received_course(), Some(course(later)));
    assert_eq!(view.received_courses(), [course(later)]);
    // SPEC-0069, criterion 16: the routes published beside the snapshot are in the view.
    assert!(view.received_routes().is_empty());
    let route = crate::ReceivedRoute {
        source: SourceId::new("a"),
        name: None,
        active: true,
        points: Vec::new(),
        heard: AT,
    };
    let view = view.with_received_routes(Arc::new(vec![route.clone()]));
    assert_eq!(view.received_routes(), [route]);
}

#[test]
fn an_id_is_32_lower_case_hexadecimal_digits() {
    let digits = "09af".repeat(8);
    let id = crate::Id::parse(&digits).expect("an id");
    assert_eq!(id.as_str(), digits);
    assert_eq!(id.to_string(), digits);
    for bad in [
        "",
        "0f",
        &"0F".repeat(16),
        &"0g".repeat(16),
        &"0".repeat(33),
    ] {
        assert_eq!(crate::Id::parse(bad), None, "{bad}");
    }
}

#[test]
fn a_time_that_is_written_is_read_back_and_no_other_date_is_taken() {
    for millis in [0, 1_700_000_000_250, -1000, 4_102_444_799_999] {
        assert_eq!(utc_millis(&utc_text(millis)), Some(millis));
    }
    assert_eq!(utc_millis("2026-12-24T17:00:00Z"), Some(1_798_131_600_000));
    for bad in [
        "",
        "2026-12-24",
        "2026-02-29T00:00:00Z",
        "2026-13-01T00:00:00Z",
        "2026-12-24T24:00:00Z",
        "2026-12-24T17:00:00",
        "2026-12-24T17:00:00+01:00",
        "+026-12-24T17:00:00Z",
        "2026-12-24T17:00:00.5Z",
        "99999999999999999999-01-01T00:00:00Z",
    ] {
        assert_eq!(utc_millis(bad), None, "{bad}");
    }
}

#[test]
fn a_cut_route_that_could_not_be_checked_says_why() {
    // SPEC-0175, criterion 15.
    use crate::{ChartQueryError, CheckedSimplifyError, LibraryError};
    let library = LibraryError::CannotFit { fewest: 3 };
    assert_eq!(
        CheckedSimplifyError::Library(library.clone()).to_string(),
        library.to_string()
    );
    assert_eq!(
        CheckedSimplifyError::Chart(ChartQueryError::Stopped).to_string(),
        ChartQueryError::Stopped.to_string()
    );
}

#[test]
fn a_stopped_import_says_how_far_it_got() {
    // SPEC-0198, criterion 9.
    let stopped = crate::ChartImportError::Cancelled { done: vec![] };
    assert_eq!(stopped.to_string(), "the import was stopped after 0 cells");
}
