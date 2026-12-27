#![allow(clippy::expect_used, clippy::panic)]

use super::*;

fn admits(allow: &str, address: &str) -> bool {
    Options {
        allow: Network::parse(allow).into_iter().collect(),
        ..Options::default()
    }
    .admits(address.parse().expect("an address"))
}

#[test]
fn this_computer_may_always_connect_and_others_only_from_an_allowed_block() {
    assert!(admits("192.168.1.0/24", "127.0.0.1"));
    assert!(admits("192.168.1.0/24", "::1"));
    assert!(admits("192.168.1.0/24", "192.168.1.200"));
    assert!(admits("192.168.1.0/24", "::ffff:192.168.1.200"));
    assert!(!admits("192.168.1.0/24", "192.168.2.1"));
    assert!(!admits("192.168.1.0/24", "fe80::1"));
    assert!(admits("0.0.0.0/0", "8.8.8.8"));
    assert!(admits("fd00::/8", "fd12::1"));
    assert!(admits("10.0.0.7", "10.0.0.7"));
    assert!(!admits("10.0.0.7", "10.0.0.8"));
}

#[test]
fn a_block_that_is_none_is_refused() {
    for text in ["", "boat", "10.0.0.0/33", "fd00::/129", "10.0.0.0/x", "/8"] {
        assert_eq!(Network::parse(text), None, "{text}");
    }
}

#[test]
fn each_path_has_its_kind() {
    for (path, kind) in [
        ("navigation.position", "position"),
        ("navigation.courseOverGroundTrue", "cog-sog"),
        ("navigation.speedOverGround", "cog-sog"),
        ("navigation.headingTrue", "heading"),
        ("navigation.headingMagnetic", "heading"),
        ("environment.depth.belowKeel", "depth"),
        ("navigation.speedThroughWater", "speed"),
        ("environment.wind.angleApparent", "wind"),
        ("environment.water.temperature", "water-temperature"),
        ("steering.rudderAngle", "rudder"),
        ("tanks.fuel.0.currentLevel", "other"),
    ] {
        assert_eq!(Some(RelayKind::of(path)), RelayKind::parse(kind), "{path}");
    }
    assert_eq!(RelayKind::parse("dsc"), None);
}

#[test]
fn the_own_vessel_is_named_alike_on_every_start() {
    let name = |seed: &str| {
        Options {
            seed: seed.to_owned(),
            ..Options::default()
        }
        .self_context()
    };
    assert_eq!(name("/data"), name("/data"));
    assert_ne!(name("/data"), name("/other"));
    let uuid = name("/data")
        .strip_prefix("vessels.urn:mrn:signalk:uuid:")
        .expect("a UUID name")
        .to_owned();
    let parts: Vec<usize> = uuid.split('-').map(str::len).collect();
    assert_eq!(parts, [8, 4, 4, 4, 12]);
    assert_eq!(uuid.as_bytes()[14], b'4');
    assert!(matches!(uuid.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
}
