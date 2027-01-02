//! SPEC-0155 criteria 2 to 7 and 9: which zone is shown.

#![allow(clippy::expect_used)]

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use engine_api::{
    Leg, LocalTimes, Position, RoutePoint, SavedCourse, UpdateError, Updated, ZoneChoice,
    ZoneFileOrigin, ZoneRule,
};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use timezones::{BUILT_IN, ZoneFile};

use super::{Asking, Facts, Standalone, Zones, computer_zone, display};
use crate::download::published::{line, serve_published};
use crate::download::serve;
use engine_api::{When, WhenError};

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
        zone_name: None,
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
        extras: Default::default(),
        position: at(latitude, longitude),
        name: String::new(),
        waypoint: None,
        leg: Leg::default(),
        margins: None,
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

/// The built-in file, said to be made `later` seconds after it was.
fn made(later: i64) -> Vec<u8> {
    let mut content = Vec::new();
    GzDecoder::new(BUILT_IN)
        .read_to_end(&mut content)
        .expect("unpacked");
    let at = b"TZFILE\x01\x00".len();
    let was = u64::from_le_bytes(content[at..at + 8].try_into().expect("eight bytes"));
    let is = was.checked_add_signed(later).expect("a time");
    content[at..at + 8].copy_from_slice(&is.to_le_bytes());
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&content).expect("packed");
    encoder.finish().expect("packed")
}

/// The address of a server that answers one request.
fn served(status: &'static str, body: Vec<u8>) -> String {
    format!("{}/timezones.tzf", serve(status, body).0)
}

fn folder(name: &str) -> PathBuf {
    let data = std::env::temp_dir().join(format!("update-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("directory");
    data
}

fn zones(data: &Path, address: String) -> Zones {
    Zones::load(data).0.fetching_from(address, false)
}

#[test]
fn a_later_file_is_taken_saved_and_used_at_once() {
    let data = folder("later");
    let zones = zones(&data, served("200 OK", made(60)));
    let before = zones.status().made;
    let held = zones.clone();
    let done = zones.update().expect("updated");
    assert!(matches!(done, Updated::Replaced(_)));
    assert_eq!(held.status().made, before + 60);
    assert_eq!(held.status().origin, ZoneFileOrigin::DataDirectory);
    assert_eq!(Zones::load(&data).0.status().made, before + 60);
}

#[test]
fn the_same_file_is_up_to_date_and_nothing_is_written() {
    let data = folder("same");
    let zones = zones(&data, served("200 OK", BUILT_IN.to_vec()));
    assert_eq!(zones.update(), Ok(Updated::UpToDate));
    assert_eq!(std::fs::read_dir(&data).expect("directory").count(), 0);
}

#[test]
fn a_failed_update_says_why_and_changes_nothing() {
    let half = BUILT_IN[..BUILT_IN.len() / 2].to_vec();
    let cases = [
        ("older", served("200 OK", made(-60)), "older"),
        ("damaged", served("200 OK", half), "refused"),
        ("missing", served("404 Not Found", Vec::new()), "fetched"),
        // Nothing listens on port 1.
        ("unreachable", "http://127.0.0.1:1/x".to_owned(), "fetched"),
    ];
    for (name, address, why) in cases {
        let data = folder(name);
        let zones = zones(&data, address);
        let before = zones.status();
        let error = zones.update().expect_err(name);
        assert!(error.to_string().contains(why), "{name}: {error}");
        assert_eq!(zones.status(), before, "{name}");
        assert_eq!(
            std::fs::read_dir(&data).expect("directory").count(),
            0,
            "{name}"
        );
    }
}

#[test]
fn a_directory_that_cannot_be_written_is_said() {
    let data = folder("unwritable");
    // A directory where the new file would go.
    std::fs::create_dir(data.join("timezones.tzf.new")).expect("directory");
    let zones = zones(&data, served("200 OK", made(60)));
    assert!(matches!(zones.update(), Err(UpdateError::NotSaved(_))));
}

#[test]
fn a_save_that_fails_leaves_nothing_behind() {
    let data = folder("no-rename");
    let zones = zones(&data, served("200 OK", made(60)));
    // A directory with something in it cannot be renamed over.
    std::fs::create_dir_all(data.join("timezones.tzf/kept")).expect("directory");
    assert!(matches!(zones.update(), Err(UpdateError::NotSaved(_))));
    assert!(!data.join("timezones.tzf.new").exists());
}

#[test]
fn nothing_is_fetched_unless_asked() {
    let data = folder("unasked");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.set_nonblocking(true).expect("nonblocking");
    let address = format!("http://{}/x", listener.local_addr().expect("address"));
    let zones = zones(&data, address);
    let _ = zones.status();
    let _ = display(&zones.file(), &zones.file(), &facts(ZoneChoice::Computer));
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(listener.accept().is_err());
}

#[test]
fn the_published_address_is_of_the_repository_and_https() {
    assert!(super::PUBLISHED.starts_with("https://"));
    assert!(super::PUBLISHED.ends_with("/releases/download/timezones-v1/timezones.tzf"));
}

// SPEC-0266, criterion 6
#[test]
fn a_file_another_instance_saved_is_taken_at_the_next_look() {
    let data = folder("looked");
    let held = Zones::load(&data).0;
    let before = held.status().made;
    held.look();
    assert_eq!(held.status().made, before);
    zones(&data, served("200 OK", made(10)))
        .update()
        .expect("updated");
    held.look();
    assert_eq!(held.status().made, before + 10);
}

const NAME: &str = "timezones.tzf";

/// The time zones of a server that publishes `said` beside `body`.
fn published(
    data: &Path,
    body: &[u8],
    said: Vec<u8>,
) -> (Zones, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let (address, asked) = serve_published(NAME, body.to_vec(), said);
    (zones(data, format!("{address}/{NAME}")), asked)
}

// SPEC-0292, criteria 1 and 2
#[test]
fn a_zone_file_already_held_or_built_in_is_not_fetched() {
    let later = made(60);
    for (name, body, there) in [
        ("sha-held", &later[..], Some(&later[..])),
        ("sha-built-in", BUILT_IN, None),
    ] {
        let data = folder(name);
        if let Some(there) = there {
            std::fs::write(data.join(NAME), there).expect("written");
        }
        let (zones, asked) = published(&data, body, line(body, NAME));
        assert_eq!(zones.update(), Ok(Updated::UpToDate), "{name}");
        assert_eq!(
            *asked.lock().expect("lock"),
            ["timezones.tzf.sha256"],
            "{name}"
        );
        assert_eq!(data.join(NAME).exists(), there.is_some(), "{name}");
    }
}

// SPEC-0292, criteria 3 and 7
#[test]
fn a_zone_file_not_held_or_damaged_is_fetched() {
    for (name, body, there) in [
        ("sha-new", made(60), None),
        ("sha-damaged", BUILT_IN.to_vec(), Some(&b"nonsense"[..])),
    ] {
        let data = folder(name);
        if let Some(there) = there {
            std::fs::write(data.join(NAME), there).expect("written");
        }
        let (zones, asked) = published(&data, &body, line(&body, NAME));
        zones.update().expect(name);
        assert_eq!(
            *asked.lock().expect("lock"),
            ["timezones.tzf.sha256", "timezones.tzf"],
            "{name}"
        );
    }
}

// SPEC-0292, criterion 4
#[test]
fn a_zone_file_without_the_published_hash_is_not_installed() {
    let data = folder("sha-other");
    let (zones, _asked) = published(&data, &made(60), line(b"another", NAME));
    let error = zones.update().expect_err("refused");
    assert!(matches!(error, UpdateError::Refused(_)), "{error}");
    assert!(!data.join(NAME).exists());
}

// SPEC-0293, criteria 2 and 6.
#[test]
fn a_request_reads_now_once_and_refuses_it_when_the_date_is_unknown() {
    let file = ZoneFile::read(BUILT_IN).expect("the built-in file reads");
    let unknown = Asking::new(|| None, |_| panic!("the display zone is not needed"));
    assert_eq!(
        unknown.instant(&file, &When::Now),
        Err(WhenError::UnknownDate)
    );
    let read = std::cell::Cell::new(0);
    let ticking = Asking::new(
        || {
            read.set(read.get() + 1);
            Some(read.get())
        },
        |_| panic!("the display zone is not needed"),
    );
    assert_eq!(ticking.instant(&file, &When::Utc(5)), Ok(5));
    assert_eq!(read.get(), 0);
    assert_eq!(ticking.instant(&file, &When::Now), Ok(1));
    assert_eq!(ticking.instant(&file, &When::Now), Ok(1));
}

// SPEC-0293, criterion 17.
#[test]
fn a_time_from_now_is_the_engines_date_and_the_span() {
    let file = ZoneFile::read(BUILT_IN).expect("the built-in file reads");
    let known = Asking::new(|| Some(10_000_000), |_| panic!("no display zone is needed"));
    assert_eq!(
        known.instant(&file, &When::FromNow(7_200_000)),
        Ok(17_200_000)
    );
    assert_eq!(known.instant(&file, &When::FromNow(-1)), Ok(9_999_999));
    assert_eq!(
        known.instant(&file, &When::FromNow(i64::MAX)),
        Err(WhenError::OutOfRange)
    );
    let unknown = Asking::new(|| None, |_| panic!("no display zone is needed"));
    assert_eq!(
        unknown.instant(&file, &When::FromNow(0)),
        Err(WhenError::UnknownDate)
    );
}
