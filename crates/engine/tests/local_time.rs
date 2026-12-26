//! SPEC-0155 criteria 1, 8, 9 and 11, through `engine` and `engine-api` alone.

#![allow(clippy::expect_used)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use engine_api::{Engine, LocalTimes, Position, ZoneChoice, ZoneFileOrigin, ZoneRule};

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("local-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("directory");
    directory
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "not in time: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_client_reads_the_display_zone_and_a_change_of_the_file_applies() {
    let data = data("display");
    std::fs::write(
        data.join("display.toml"),
        "schema = 1\ntime_zone = \"fixed\"\ntime_offset = -360\n",
    )
    .expect("settings");
    let engine = engine::start(&data).expect("it starts");
    let zone = engine.display_zone();
    assert_eq!(
        (zone.choice, zone.rule, zone.offset),
        (ZoneChoice::Fixed, ZoneRule::Fixed, Some(-21_600))
    );
    // The date stays in UTC whatever the zone.
    let date = engine.read().date().millis.expect("a date");
    assert!((zone.local_millis.expect("local") - date + 21_600_000).abs() < 5_000);

    std::fs::write(
        data.join("display.toml"),
        "schema = 1\ntime_zone = \"utc\"\n",
    )
    .expect("settings");
    wait("utc", || engine.display_zone().rule == ZoneRule::Utc);
    // A value that cannot be taken leaves the one in force, and is said.
    std::fs::write(data.join("display.toml"), "schema = 1\ntime_offset = 900\n").expect("settings");
    wait("the problem", || {
        engine
            .notices(0)
            .iter()
            .any(|n| format!("{n:?}").contains("display.time_offset"))
    });
}

#[test]
fn a_client_reads_the_time_at_a_place_and_the_file_in_use() {
    let data = data("place");
    std::fs::write(data.join("timezones.tzf"), "nonsense").expect("written");
    let times = engine::local_times(&data).expect("it opens");
    let brest = Position::from_degrees(48.383, -4.495).expect("position");
    // 2027-07-01T00:00:00Z.
    let found = times.local_time(brest, 1_814_400_000_000).expect("a time");
    assert_eq!((found.zone.as_str(), found.offset), ("Europe/Paris", 7200));
    assert_eq!(found.local_millis, 1_814_407_200_000);
    assert!(times.local_time(brest, i64::MAX).is_err());
    let status = times.zone_file();
    assert_eq!(status.origin, ZoneFileOrigin::BuiltIn);
    assert!(status.problem.expect("a problem").contains("timezones.tzf"));
    assert!(status.rules_release.starts_with("20"));
}
