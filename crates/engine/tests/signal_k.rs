//! SPEC-0165, criteria 1 and 2: what the settings of the data directory ask of a Signal K server.

#![allow(clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use engine_api::{Engine, Event, SignalKKind, SignalKServer};

/// A data directory with these lines of `signalk.toml`, none for no file.
fn data(name: &str, settings: Option<&str>) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("signalk-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    if let Some(settings) = settings {
        let text = format!("schema = 1\n{settings}\n");
        std::fs::write(directory.join("signalk.toml"), text).expect("the settings");
    }
    directory
}

/// What an engine on these settings asks to be served, and what it says about them.
fn asked(name: &str, settings: Option<&str>) -> (Option<SignalKServer>, Vec<String>) {
    let directory = data(name, settings);
    let engine = engine::start(&directory).expect("an engine");
    let problems = engine
        .notices(0)
        .into_iter()
        .filter_map(|notice| match notice.event {
            Event::Problem(text) if text.contains("signalk") => Some(text),
            _ => None,
        })
        .collect();
    let served = engine.signal_k();
    drop(engine);
    let _ = std::fs::remove_dir_all(directory);
    (served, problems)
}

#[test]
fn nothing_is_served_without_an_address() {
    assert_eq!(asked("none", None), (None, Vec::new()));
    let others = "allow = [\"192.168.1.0/24\"]\ncourse = true";
    assert_eq!(asked("no-address", Some(others)), (None, Vec::new()));
}

#[test]
fn an_address_of_this_computer_alone_serves_no_measured_value() {
    for (name, address) in [("v4", "127.0.0.1:3000"), ("v6", "[::1]:0")] {
        let settings = format!("address = \"{address}\"");
        let (served, problems) = asked(name, Some(&settings));
        let served = served.expect("served");
        assert_eq!(served.address, address.parse().expect("an address"));
        assert!(served.allow.is_empty() && served.relay.is_empty() && !served.course);
        assert!(problems.is_empty(), "{problems:?}");
    }
}

#[test]
fn every_setting_is_passed_on() {
    let settings = "address = \"0.0.0.0:3000\"\nallow = [\"192.168.1.0/24\", \"fd00::/8\"]\n\
                    relay = [\"position\", \"water-temperature\", \"ais\"]\ncourse = true";
    let (served, problems) = asked("all", Some(settings));
    assert!(problems.is_empty(), "{problems:?}");
    let served = served.expect("served");
    assert_eq!(served.allow, ["192.168.1.0/24", "fd00::/8"]);
    let relay = [
        SignalKKind::Position,
        SignalKKind::WaterTemperature,
        SignalKKind::Ais,
    ];
    assert_eq!(served.relay, relay.into());
    assert!(served.course);
}

#[test]
fn a_boat_is_not_open_to_the_network_without_saying_to_whom() {
    for (name, allow) in [("open", ""), ("wrong", "allow = [\"the cabin\"]")] {
        let settings = format!("address = \"0.0.0.0:3000\"\n{allow}");
        let (served, problems) = asked(name, Some(&settings));
        assert_eq!(served, None, "{allow}");
        assert!(
            problems.iter().any(|p| p.contains("signalk.allow")),
            "{problems:?}"
        );
    }
}

#[test]
fn a_value_that_does_not_parse_is_said_and_not_used() {
    let (served, problems) = asked("address", Some("address = \"boat\""));
    assert_eq!(served, None);
    assert!(
        problems.iter().any(|p| p.contains("signalk.address")),
        "{problems:?}"
    );
    let settings = "address = \"127.0.0.1:3000\"\nrelay = [\"depth\", \"dsc\"]";
    let (served, problems) = asked("relay", Some(settings));
    assert!(served.expect("served").relay.is_empty());
    assert!(
        problems.iter().any(|p| p.contains("signalk.relay")),
        "{problems:?}"
    );
}
