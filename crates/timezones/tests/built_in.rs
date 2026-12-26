//! SPEC-0155 criteria 5, 8 and 10, on the file built into the program.

#![allow(clippy::expect_used)]

use std::sync::OnceLock;

use geodesy::Position;
use timezones::{BUILT_IN, ZoneFile};

fn file() -> &'static ZoneFile {
    static FILE: OnceLock<ZoneFile> = OnceLock::new();
    FILE.get_or_init(|| ZoneFile::read(BUILT_IN).expect("the built-in file reads"))
}

fn at(latitude: f64, longitude: f64) -> &'static str {
    file().zone_at(Position::from_degrees(latitude, longitude).expect("position"))
}

/// Ports on each side of land and sea borders, at least 2 km from the border.
#[test]
fn ports_are_in_their_zones() {
    let ports = [
        ("Brest", 48.383, -4.495, "Europe/Paris"),
        ("Plymouth", 50.366, -4.143, "Europe/London"),
        ("Dover", 51.120, 1.320, "Europe/London"),
        ("Calais", 50.966, 1.850, "Europe/Paris"),
        (
            "Vila Real de Santo Antonio",
            37.194,
            -7.415,
            "Europe/Lisbon",
        ),
        ("Isla Cristina", 37.200, -7.325, "Europe/Madrid"),
        ("Menton", 43.775, 7.500, "Europe/Paris"),
        ("Sanremo", 43.815, 7.780, "Europe/Rome"),
        ("Key West", 24.560, -81.800, "America/New_York"),
        ("Havana", 23.135, -82.360, "America/Havana"),
        ("Charlotte Amalie", 18.340, -64.930, "America/St_Thomas"),
        ("Road Town", 18.425, -64.620, "America/Tortola"),
        ("Puerto Barrios", 15.740, -88.600, "America/Guatemala"),
        ("Belize City", 17.495, -88.185, "America/Belize"),
        ("San Diego", 32.710, -117.170, "America/Los_Angeles"),
        ("Ensenada", 31.855, -116.625, "America/Tijuana"),
        ("Singapore", 1.265, 103.820, "Asia/Singapore"),
        ("Sydney", -33.855, 151.230, "Australia/Sydney"),
        ("Auckland", -36.840, 174.765, "Pacific/Auckland"),
        ("Honolulu", 21.305, -157.870, "Pacific/Honolulu"),
    ];
    let wrong: Vec<_> = ports
        .iter()
        .filter(|(_, latitude, longitude, zone)| at(*latitude, *longitude) != *zone)
        .map(|(name, latitude, longitude, _)| (*name, at(*latitude, *longitude)))
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    assert!(BUILT_IN.len() < 5 * 1024 * 1024);
}

#[test]
fn mid_ocean_is_the_nautical_zone_on_both_sides_of_the_antimeridian() {
    assert_eq!(at(40.0, -40.0), "Etc/GMT+3");
    assert_eq!(at(-30.0, 80.0), "Etc/GMT-5");
    assert_eq!(at(0.0, -1.0), "Etc/GMT");
    assert_eq!(at(30.0, 179.9), "Etc/GMT-12");
    assert_eq!(at(30.0, -179.9), "Etc/GMT+12");
    let now = 1_798_300_800;
    assert_eq!(file().offset("Etc/GMT+3", now), Some(-3 * 3600));
    assert_eq!(file().offset("Etc/GMT-12", now), Some(12 * 3600));
}

#[test]
fn daylight_saving_gives_each_side_of_a_change_its_offset() {
    // Europe/Paris goes to summer time at 01:00 UTC on 2027-03-28.
    let change = 1_806_195_600;
    assert_eq!(file().offset("Europe/Paris", change - 1), Some(3600));
    assert_eq!(file().offset("Europe/Paris", change), Some(7200));
    assert_eq!(file().offset("Asia/Kathmandu", change), Some(20_700));
}

#[test]
fn old_names_of_a_computer_are_known_and_unknown_ones_are_not() {
    let now = 1_798_300_800;
    assert_eq!(file().offset("Asia/Calcutta", now), Some(19_800));
    assert_eq!(file().offset("US/Pacific", now), Some(-8 * 3600));
    assert_eq!(file().offset("Mars/Olympus", now), None);
}

#[test]
fn it_names_its_releases_and_licence() {
    assert!(file().rules_release().starts_with("20"));
    assert!(file().map_release().starts_with("20"));
    assert!(file().attribution().contains("ODbL"));
    assert_eq!(file().made(), 1_798_300_800);
}
