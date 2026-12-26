//! SPEC-0155 criteria 2 to 7 and 9: which zone is shown.

#![allow(clippy::expect_used)]

use engine_api::{
    Leg, LocalTimes, Position, RoutePoint, SavedCourse, ZoneChoice, ZoneFileOrigin, ZoneRule,
};
use timezones::{BUILT_IN, ZoneFile};

use super::{Facts, Standalone, Zones, computer_zone, display};

/// 2026-12-26T16:00:00Z.
const WINTER: i64 = 1_798_300_800_000;
/// 2027-07-01T00:00:00Z.
const SUMMER: i64 = 1_814_400_000_000;

fn file() -> ZoneFile {
    ZoneFile::read(BUILT_IN).expect("the built-in file")
}

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("position")
}

fn facts(choice: ZoneChoice) -> Facts {
    Facts {
        choice,
        offset_minutes: 0,
        computer: Some("Europe/Paris".to_owned()),
        position: None,
        arrival: None,
        millis: Some(WINTER),
    }
}

fn shown(facts: &Facts) -> (ZoneRule, Option<String>, Option<i32>) {
    let found = display(&file(), &file(), facts);
    (found.rule, found.zone, found.offset)
}

fn named(rule: ZoneRule, zone: &str, offset: i32) -> (ZoneRule, Option<String>, Option<i32>) {
    (rule, Some(zone.to_owned()), Some(offset))
}

#[test]
fn the_computers_zone_follows_daylight_saving() {
    let mut facts = facts(ZoneChoice::Computer);
    assert_eq!(
        shown(&facts),
        named(ZoneRule::Computer, "Europe/Paris", 3600)
    );
    facts.millis = Some(SUMMER);
    assert_eq!(
        shown(&facts),
        named(ZoneRule::Computer, "Europe/Paris", 7200)
    );
    assert_eq!(
        display(&file(), &file(), &facts).local_millis,
        Some(SUMMER + 7_200_000)
    );
}

#[test]
fn an_unknown_computer_zone_is_utc() {
    for computer in [None, Some("Mars/Olympus".to_owned())] {
        let mut facts = facts(ZoneChoice::Computer);
        facts.computer = computer;
        assert_eq!(shown(&facts), (ZoneRule::Utc, None, Some(0)));
    }
}

#[test]
fn utc_and_a_fixed_offset_hold_whatever_the_place_and_date() {
    let mut fixed = facts(ZoneChoice::Fixed);
    fixed.offset_minutes = 345;
    fixed.position = Some((at(40.0, -40.0), true));
    assert_eq!(shown(&fixed), (ZoneRule::Fixed, None, Some(20_700)));
    fixed.millis = None;
    assert_eq!(shown(&fixed), (ZoneRule::Fixed, None, Some(20_700)));
    assert_eq!(display(&file(), &file(), &fixed).local_millis, None);
    assert_eq!(
        shown(&facts(ZoneChoice::Utc)),
        (ZoneRule::Utc, None, Some(0))
    );
}

#[test]
fn with_no_date_a_named_zone_has_no_offset() {
    let mut facts = facts(ZoneChoice::Computer);
    facts.millis = None;
    let found = display(&file(), &file(), &facts);
    assert_eq!(found.zone.as_deref(), Some("Europe/Paris"));
    assert_eq!((found.offset, found.local_millis), (None, None));
}

#[test]
fn arrival_is_the_zone_of_the_last_point_and_the_computers_with_no_course() {
    let mut facts = facts(ZoneChoice::Arrival);
    assert_eq!(
        shown(&facts),
        named(ZoneRule::Computer, "Europe/Paris", 3600)
    );
    facts.arrival = Some(at(21.305, -157.87));
    assert_eq!(
        shown(&facts),
        named(ZoneRule::Arrival, "Pacific/Honolulu", -36_000)
    );
}

#[test]
fn position_keeps_the_last_zone_and_starts_as_the_computers() {
    let mut facts = facts(ZoneChoice::Position);
    assert_eq!(
        shown(&facts),
        named(ZoneRule::Computer, "Europe/Paris", 3600)
    );
    facts.position = Some((at(40.0, -40.0), true));
    assert_eq!(
        shown(&facts),
        named(ZoneRule::Position, "Etc/GMT+3", -10_800)
    );
    facts.position = Some((at(40.0, -40.0), false));
    assert_eq!(
        shown(&facts),
        named(ZoneRule::LastPosition, "Etc/GMT+3", -10_800)
    );
}

#[test]
fn the_tz_variable_comes_before_the_system_where_it_names_a_zone() {
    let file = file();
    let system = || Some("Europe/London".to_owned());
    let zone = |tz| computer_zone(&file, tz, system());
    assert_eq!(
        zone(Some(":America/Guatemala")).as_deref(),
        Some("America/Guatemala")
    );
    for other in [
        None,
        Some(""),
        Some(":/etc/localtime"),
        Some("CET-1CEST,M3.5.0,M10.5.0/3"),
    ] {
        assert_eq!(zone(other).as_deref(), Some("Europe/London"), "{other:?}");
    }
    assert_eq!(computer_zone(&file, None, None), None);
}

/// Criterion 11: a file of the data directory that was not made later is not used.
#[test]
fn a_file_made_no_later_than_the_built_in_one_is_not_used() {
    let data = std::env::temp_dir().join(format!("no-later-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    std::fs::write(data.join("timezones.tzf"), BUILT_IN).expect("written");
    let (zones, problem) = Zones::load(&data);
    assert_eq!(problem, None);
    assert_eq!(zones.status().origin, ZoneFileOrigin::BuiltIn);
}

#[test]
fn arrival_is_read_from_the_saved_course_in_the_order_followed() {
    let data = std::env::temp_dir().join(format!("arrival-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    std::fs::write(
        data.join("display.toml"),
        "schema = 1\ntime_zone = \"arrival\"\n",
    )
    .expect("settings");
    let point = |latitude, longitude| RoutePoint {
        position: at(latitude, longitude),
        name: String::new(),
        waypoint: None,
        leg: Leg::default(),
    };
    let course = SavedCourse {
        // Followed from Brest to Honolulu.
        points: vec![point(48.383, -4.495), point(21.305, -157.87)],
        route: None,
        index: 0,
        leg_start: at(48.383, -4.495),
        arrived: false,
        short: false,
        held: false,
    };
    database::library::Library::open(&data)
        .expect("library")
        .set_active_course(Some(&course))
        .expect("saved");
    let shown = Standalone::open(&data).expect("it opens").display_zone();
    assert_eq!(shown.rule, ZoneRule::Arrival);
    assert_eq!(shown.zone.as_deref(), Some("Pacific/Honolulu"));
}
