//! SPEC-0317: the time zones of an area, a position and a route, through `engine` and
//! `engine-api` alone.

#![allow(clippy::expect_used)]

use std::path::PathBuf;

use engine_api::{
    Area, LocalTimes as _, Position, When, ZoneChoice, ZoneMaps, ZoneRule, ZoneUpdate as _,
};

/// 2027-01-15T12:00:00Z.
const JANUARY: i64 = 1_800_014_400_000;
/// 2027-07-15T12:00:00Z.
const JULY: i64 = 1_815_652_800_000;

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("zones-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("directory");
    directory
}

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("position")
}

fn area(south: f64, north: f64, west: f64, east: f64) -> Area {
    Area {
        south,
        north,
        west,
        east,
    }
}

fn offsets(map: &engine_api::ZoneMap) -> Vec<i32> {
    let mut found: Vec<i32> = map.labels.iter().map(|label| label.offset).collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// Criteria 1, 3, 4 and 5.
#[test]
fn the_channel_has_a_line_and_labels_for_the_offsets_of_the_date() {
    let times = engine::local_times(&data("channel")).expect("opens");
    let channel = area(48.5, 51.5, -4.0, 2.0);
    for (when, expected) in [(JANUARY, [0, 3600]), (JULY, [3600, 7200])] {
        let map = times
            .zone_map(&channel, &When::Utc(when))
            .expect("answered");
        let between = map.lines.iter().flatten().any(|point| {
            (49.4..51.2).contains(&point.latitude_degrees())
                && (-2.0..1.8).contains(&point.longitude_degrees())
        });
        assert!(between, "no line in the Channel at {when}");
        let found = offsets(&map);
        assert!(
            expected.iter().all(|offset| found.contains(offset)),
            "{found:?}"
        );
        assert!(map.credit.contains("ODbL"), "{}", map.credit);
    }
}

/// Criterion 1: a line does not break up when the whole world is asked for.
#[test]
fn the_line_in_the_channel_is_whole_on_a_map_of_the_world() {
    let times = engine::local_times(&data("world")).expect("opens");
    let length = |map: engine_api::ZoneMap| -> f64 {
        let inside = |point: &Position| {
            (49.0..51.3).contains(&point.latitude_degrees())
                && (-4.0..2.0).contains(&point.longitude_degrees())
        };
        map.lines
            .iter()
            .flat_map(|line| line.windows(2))
            .filter(|pair| pair.iter().all(inside))
            .map(|pair| {
                (pair[1].longitude_degrees() - pair[0].longitude_degrees())
                    .hypot(pair[1].latitude_degrees() - pair[0].latitude_degrees())
            })
            .sum()
    };
    let ask = |area| {
        times
            .zone_map(&area, &When::Utc(JANUARY))
            .expect("answered")
    };
    let near = length(ask(area(48.5, 51.5, -4.0, 2.0)));
    let far = length(ask(area(-85.0, 85.0, -180.0, 180.0)));
    // The coarser outline is shorter, but not in pieces.
    assert!(far > 0.6 * near, "{far} of {near}");
}

/// Criterion 11: a running engine answers with the new zone at once.
#[test]
fn a_running_engine_keeps_the_zone_that_was_set() {
    let engine = engine::start(&data("running")).expect("it starts");
    for zone in ["Asia/Tokyo", "Europe/Paris", "Asia/Tokyo"] {
        engine.set_display_zone(zone).expect("set");
        for _ in 0..20 {
            assert_eq!(engine.display_zone().zone.as_deref(), Some(zone));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    assert!(engine.set_display_zone("Mars/Olympus").is_err());
}

/// Criterion 1: no line where both sides keep the same time.
#[test]
fn there_is_no_line_between_france_and_spain() {
    let times = engine::local_times(&data("pyrenees")).expect("opens");
    let inland = area(42.3, 43.2, -1.0, 2.0);
    let map = times
        .zone_map(&inland, &When::Utc(JANUARY))
        .expect("answered");
    assert_eq!(map.lines, Vec::<Vec<Position>>::new());
    assert_eq!(offsets(&map), [3600]);
}

/// Criteria 2 and 6.
#[test]
fn the_open_sea_has_nautical_zones_and_the_date_line_two_sides() {
    let times = engine::local_times(&data("date-line")).expect("opens");
    let pacific = area(30.0, 40.0, 170.0, -170.0);
    let map = times
        .zone_map(&pacific, &When::Utc(JANUARY))
        .expect("answered");
    assert!(!map.sea.is_empty());
    assert!(map.labels.iter().all(|label| label.sea));
    // Half an hour of longitude on each side of the meridian, and the zone beyond it.
    assert_eq!(offsets(&map), [-43_200, -39_600, 39_600, 43_200]);
    let on_the_line = map.lines.iter().flatten();
    assert!(
        on_the_line
            .into_iter()
            .any(|point| point.longitude_degrees().abs() > 179.9)
    );
}

/// Criterion 7.
#[test]
fn the_next_change_of_the_clock_at_a_place() {
    let times = engine::local_times(&data("change")).expect("opens");
    let brest = times
        .next_zone_change(at(48.383, -4.495), &When::Utc(JANUARY))
        .expect("answered")
        .expect("a change");
    // 2027-03-28T01:00:00Z.
    assert_eq!(
        (brest.time, brest.before, brest.after),
        (1_806_195_600_000, 3600, 7200)
    );
    let reykjavik = times
        .next_zone_change(at(64.15, -21.94), &When::Utc(JANUARY))
        .expect("answered");
    assert_eq!(reykjavik, None);
}

/// Criteria 8 and 9.
#[test]
fn a_route_across_the_channel_enters_france_once() {
    let times = engine::local_times(&data("route")).expect("opens");
    let route = [at(50.34, -4.14), at(48.74, -3.97)];
    let found = times
        .zone_crossings(&route, &When::Utc(JANUARY), 3.0)
        .expect("answered");
    assert_eq!(found.len(), 1, "{found:?}");
    let entry = &found[0];
    assert_eq!(
        (entry.zone.as_str(), entry.before, entry.after),
        ("Europe/Paris", 0, 3600)
    );
    let latitude = entry.at.latitude_degrees();
    assert!((48.8..49.6).contains(&latitude), "{latitude}");
    // About 111 km to the degree of latitude, at 3 m/s.
    let seconds = (entry.time - JANUARY) / 1000;
    let expected = (50.34 - latitude) * 111_200.0 / 3.0;
    #[allow(clippy::cast_precision_loss)]
    let off = (seconds as f64 - expected).abs();
    assert!(off < 900.0, "{seconds} against {expected}");

    for (route, speed) in [
        (&route[..1], 3.0),
        (&route[..], 0.0),
        (&route[..], f64::NAN),
        // It would arrive after the end of the calendar.
        (&route[..], 1e-300),
    ] {
        assert!(
            times
                .zone_crossings(route, &When::Utc(JANUARY), speed)
                .is_err()
        );
    }
}

/// Criteria 10 and 11.
#[test]
fn a_named_zone_is_read_and_set() {
    let data = data("named");
    std::fs::write(
        data.join("display.toml"),
        "schema = 1\ntime_zone = \"named\"\nzone_name = \"Asia/Tokyo\"\n",
    )
    .expect("settings");
    let times = engine::local_times(&data).expect("opens");
    let zone = times.display_zone();
    assert_eq!(
        (zone.choice, zone.rule, zone.offset),
        (ZoneChoice::Named, ZoneRule::Named, Some(32_400))
    );

    times.set_display_zone("Europe/Paris").expect("set");
    assert_eq!(times.display_zone().zone.as_deref(), Some("Europe/Paris"));
    // A file that had no schema line is given one.
    std::fs::remove_file(data.join("display.toml")).expect("removed");
    times.set_display_zone("Europe/Paris").expect("set");
    let saved = std::fs::read_to_string(data.join("display.toml")).expect("saved");
    assert!(saved.contains("schema = 1"), "{saved}");
    let again = engine::local_times(&data).expect("opens");
    assert_eq!(again.display_zone().zone.as_deref(), Some("Europe/Paris"));

    assert!(times.set_display_zone("Mars/Olympus").is_err());
    assert_eq!(times.display_zone().zone.as_deref(), Some("Europe/Paris"));

    std::fs::write(
        data.join("display.toml"),
        "schema = 1\ntime_zone = \"named\"\nzone_name = \"Mars/Olympus\"\n",
    )
    .expect("settings");
    let unknown = engine::local_times(&data).expect("opens");
    assert!(matches!(
        unknown.display_zone().rule,
        ZoneRule::Computer | ZoneRule::Utc
    ));
}

/// SPEC-0360, criteria 1, 2 and 5: a client asks for a turned view, with and without an engine
/// running.
#[test]
fn a_turned_view_of_the_channel_is_answered_by_both() {
    let directory = data("turned");
    let corners = [at(50.0, -3.0), at(51.5, 0.0), at(50.0, 2.0), at(48.5, -1.0)];
    let crossed = [corners[0], corners[2], corners[1], corners[3]];
    let alone = engine::local_times(&directory).expect("opens");
    let running = engine::start(&directory).expect("it starts");
    let when = When::Utc(JANUARY);
    let map = alone.zone_map_within(&corners, &when).expect("answered");
    assert_eq!(running.zone_map_within(&corners, &when), Ok(map.clone()));
    assert!(!map.labels.is_empty());
    for label in &map.labels {
        assert!((48.5..51.5).contains(&label.at.latitude_degrees()));
    }
    assert!(alone.zone_map_within(&crossed, &when).is_err());
    assert!(running.zone_map_within(&crossed, &when).is_err());
}
