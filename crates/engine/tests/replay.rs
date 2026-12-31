//! SPEC-0238, criteria 1 to 5 and 9: a replay instance beside a live engine.

#![allow(clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine_api::{Engine, Key, Value, View};

/// A log that says it is at this latitude in degrees north.
fn log(directory: &Path, name: &str, latitude: u8) -> PathBuf {
    let body = format!("GPRMC,123519,A,{latitude}00.000,N,01131.000,E,022.4,084.4,230394,003.1,W");
    let sum = body.bytes().fold(0, |sum, byte| sum ^ byte);
    let file = directory.join(format!("{name}.log"));
    std::fs::write(&file, format!("${body}*{sum:02X}\r\n")).expect("log");
    file
}

/// A new, empty directory.
fn directory(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("replay-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("connections")).expect("directory");
    directory
}

/// A connection document of the boat that replays `log`.
fn connect(data: &Path, id: &str, log: &Path) {
    let document = format!(
        "schema = 1\nkind = \"log\"\nfile = {:?}\n",
        log.display().to_string()
    );
    std::fs::write(
        data.join("connections").join(format!("{id}.toml")),
        document,
    )
    .expect("document");
}

fn latitude(view: &View) -> Option<f64> {
    let key = Key::own("navigation.position").expect("a path");
    match view.get(&key)?.value {
        Value::Position(position) => Some(position.latitude_degrees().round()),
        _ => None,
    }
}

fn wait_for(engine: &impl Engine, expected: f64) {
    let started = Instant::now();
    while latitude(&engine.read()) != Some(expected) {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "no position {expected}: {:?}",
            engine.notices(0)
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Every file under `directory` and what it holds.
fn files(directory: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![directory.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                found.insert(path.clone(), Vec::new());
                folders.push(path);
            } else {
                found.insert(path.clone(), std::fs::read(&path).expect("a file"));
            }
        }
    }
    found
}

// SPEC-0238, criteria 1 and 2.
#[test]
fn a_replay_is_read_like_an_engine_and_says_it_is_one() {
    let boat = directory("read");
    let trip = log(&boat, "trip", 48);
    let replay = engine::replay(&boat, &trip).expect("a replay");
    wait_for(&replay, 48.0);
    assert!(replay.is_replay());
    let live = engine::start(&directory("read-live")).expect("an engine");
    assert!(!live.is_replay());
}

// SPEC-0238, criteria 3 and 4: what the boat's directory asks to be done is not done, and
// nothing in it changes.
#[test]
fn the_boats_directory_is_left_as_it_was() {
    let boat = directory("untouched");
    let trip = log(&boat, "trip", 48);
    connect(&boat, "other", &log(&boat, "other", 10));
    std::fs::create_dir_all(boat.join("recordings")).expect("directory");
    std::fs::write(
        boat.join("recordings").join("all.toml"),
        "schema = 1\nformat = \"nmea0183\"\n",
    )
    .expect("a recording");
    let before = files(&boat);
    let replay = engine::replay(&boat, &trip).expect("a replay");
    wait_for(&replay, 48.0);
    let names: Vec<_> = replay.connections().into_iter().map(|c| c.name).collect();
    assert_eq!(names, ["replay"]);
    assert!(
        replay
            .outputs()
            .iter()
            .all(|output| output.course.is_empty() && output.relay.is_empty())
    );
    drop(replay);
    assert_eq!(files(&boat), before);
}

// SPEC-0238, criterion 5.
#[test]
fn a_replay_and_the_live_engine_do_not_see_each_others_values() {
    let boat = directory("beside");
    connect(&boat, "gps", &log(&boat, "live", 10));
    let trip = log(&boat, "trip", 48);
    let live = engine::start(&boat).expect("an engine");
    let replay = engine::replay(&boat, &trip).expect("a replay");
    wait_for(&live, 10.0);
    wait_for(&replay, 48.0);
    assert_eq!(latitude(&live.read()), Some(10.0));
}

// SPEC-0238, criterion 1: a log that is not there is said at once.
#[test]
fn a_log_that_is_not_there_is_refused() {
    let boat = directory("missing");
    let error = engine::replay(&boat, &boat.join("no.log")).expect_err("refused");
    assert!(error.contains("no.log"), "{error}");
}

// SPEC-0238, criterion 10: a log of any bytes is replayed to its end.
#[test]
fn a_log_of_any_bytes_is_replayed() {
    let boat = directory("noise");
    let noise: Vec<u8> = (0..=u8::MAX).cycle().take(2000).collect();
    let file = boat.join("noise.log");
    std::fs::write(&file, noise).expect("log");
    let replay = engine::replay(&boat, &file).expect("a replay");
    let started = Instant::now();
    while !replay.is_finished() {
        assert!(started.elapsed() < Duration::from_secs(20), "not finished");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!replay.has_failed());
}
