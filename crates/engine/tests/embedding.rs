//! SPEC-0345: what an application that embeds the engine gives it.

#![allow(clippy::expect_used, clippy::panic)]

use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use engine_api::{
    AppFix, Condition, Engine, FixRefused, Freshness, Key, Priority, Safety, Value, View,
};
use geodesy::Position;

/// A new, empty data directory.
fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("embed-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("made");
    directory
}

fn key(path: &str) -> Key {
    Key::own(path).expect("a path")
}

fn fix(latitude: f64) -> AppFix {
    AppFix {
        position: Position::from_degrees(latitude, -122.0).expect("a position"),
        speed: Some(3.0),
        course: Some(1.0),
        age_ms: 0,
    }
}

fn latitude(view: &View) -> Option<(f64, Freshness, String)> {
    let reading = view.get(&key("navigation.position"))?;
    match reading.value {
        Value::Position(position) => Some((
            position.latitude_degrees(),
            reading.freshness,
            reading.source.as_str().to_owned(),
        )),
        _ => None,
    }
}

/// Looks until `seen` is satisfied, for at most half a minute.
fn until(engine: &engine::Handle, seen: impl Fn(&View) -> bool) {
    let start = Instant::now();
    loop {
        let view = engine.read();
        if seen(&view) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{:?}",
            latitude(&view)
        );
        std::thread::yield_now();
    }
}

// SPEC-0345, criteria 1, 2 and 4
#[test]
fn the_position_of_the_app_is_used_where_no_instrument_says_one() {
    let directory = data("position");
    let engine = engine::start(&directory).expect("an engine");
    engine.give_position(&fix(48.0)).expect("taken");
    until(&engine, |view| {
        latitude(view).is_some_and(|(at, freshness, source)| {
            (at - 48.0).abs() < 1e-4
                && freshness == Freshness::Fresh
                && source.contains(":this device:")
        })
    });
    let view = engine.read();
    for (path, expected) in [
        ("navigation.speedOverGround", 3.0),
        ("navigation.courseOverGroundTrue", 1.0),
    ] {
        let reading = view.get(&key(path)).expect(path);
        let Value::Number(found) = reading.value else {
            panic!("{path}: {:?}", reading.value);
        };
        assert!((found - expected).abs() < 0.01, "{path} {found}");
    }
    assert!(directory.join("actions").exists() || directory.join("sounds").exists());
    until(&engine, |view| {
        latitude(view).is_none_or(|(_, freshness, _)| freshness != Freshness::Fresh)
    });
}

// SPEC-0345, criterion 3
#[test]
fn an_instrument_comes_before_the_app() {
    let directory = data("instrument");
    let port = UdpSocket::bind("127.0.0.1:0")
        .expect("a socket")
        .local_addr()
        .expect("an address")
        .port();
    std::fs::create_dir_all(directory.join("connections")).expect("made");
    std::fs::write(
        directory.join("connections/gps.toml"),
        format!("schema = 1\nkind = \"udp\"\nhost = \"127.0.0.1\"\nport = {port}\n"),
    )
    .expect("written");
    let engine = engine::start(&directory).expect("an engine");
    let sender = UdpSocket::bind("127.0.0.1:0").expect("a socket");
    let body = "GPRMC,123519,A,4700.000,N,12200.000,W,0.0,0.0,230327,,,A";
    let sum = body.bytes().fold(0, |sum, byte| sum ^ byte);
    let sentence = format!("${body}*{sum:02X}\r\n");
    until(&engine, |view| {
        let _ = sender.send_to(sentence.as_bytes(), ("127.0.0.1", port));
        engine.give_position(&fix(48.0)).expect("taken");
        latitude(view).is_some_and(|(at, ..)| (at - 47.0).abs() < 1e-4)
    });
    engine.give_position(&fix(48.0)).expect("taken");
    let _ = sender.send_to(sentence.as_bytes(), ("127.0.0.1", port));
    let (at, _, source) = latitude(&engine.read()).expect("a position");
    assert!((at - 47.0).abs() < 1e-4, "{at} {source}");
}

// SPEC-0345, criterion 5
#[test]
fn a_position_that_is_not_one_is_refused() {
    let engine = engine::start(&data("refused")).expect("an engine");
    for wrong in [
        AppFix {
            speed: Some(-1.0),
            ..fix(48.0)
        },
        AppFix {
            speed: Some(f64::NAN),
            ..fix(48.0)
        },
        AppFix {
            course: Some(7.0),
            ..fix(48.0)
        },
        AppFix {
            age_ms: 10_001,
            ..fix(48.0)
        },
    ] {
        assert!(
            matches!(
                engine.give_position(&wrong),
                Err(FixRefused::Value(_) | FixRefused::Old)
            ),
            "{wrong:?}"
        );
    }
    let log = data("replayed").join("a.log");
    std::fs::write(&log, "$GPGLL\n").expect("written");
    let replay = engine::replay(&data("boat"), &log).expect("a replay");
    assert_eq!(replay.give_position(&fix(48.0)), Err(FixRefused::Replay));
    assert_eq!(latitude(&engine.read()), None);
}

// SPEC-0345, criterion 6
#[test]
fn the_apps_player_sounds_the_alarm() {
    let played = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&played);
    let player = Arc::new(move |priority: Priority, tone: &Path| {
        log.lock()
            .expect("log")
            .push((priority, tone.to_path_buf(), tone.is_file()));
        Err("the speaker is muted".to_owned())
    });
    let engine = engine::start_with_player(&data("sound"), player).expect("an engine");
    engine.safety("test").raise_mob().expect("raised");
    until(&engine, |view| {
        view.alerts().iter().any(|alert| {
            alert.identity.kind == "action.failed" && alert.condition != Condition::Ended
        })
    });
    let played = played.lock().expect("log");
    let (priority, tone, there) = played.first().expect("played");
    assert_eq!(*priority, Priority::Emergency);
    assert!(*there, "{tone:?}");
}

// SPEC-0345, criterion 5
#[test]
fn a_position_made_before_the_engine_started_is_refused() {
    let engine = engine::start(&data("before")).expect("an engine");
    let old = AppFix {
        age_ms: 10_000,
        ..fix(48.0)
    };
    assert_eq!(engine.give_position(&old), Err(FixRefused::Old));
    assert_eq!(latitude(&engine.read()), None);
}

// SPEC-0345, criterion 2: kept apart from the instruments, the app's positions are not recorded.
#[test]
fn the_apps_positions_are_not_recorded() {
    let directory = data("recording");
    let engine = engine::start(&directory).expect("an engine");
    engine.give_position(&fix(48.0)).expect("taken");
    until(&engine, |view| latitude(view).is_some());
    drop(engine);
    let mut folders = vec![directory];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("read") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let bytes = std::fs::read(&path).expect("read");
                assert!(
                    !bytes.windows(6).any(|at| at == b"$GNRMC"),
                    "{}",
                    path.display()
                );
            }
        }
    }
}
