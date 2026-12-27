#![allow(clippy::expect_used, clippy::panic)]

use engine_api::{SignalKKind, SignalKServer};

use super::*;

const BOAT: &str = "vessels.urn:mrn:signalk:uuid:cd5ee89b-c6d7-477b-9599-5cd0029f1c29";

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
        assert_eq!(Some(kind_of(path)), SignalKKind::named(kind), "{path}");
    }
    assert_eq!(SignalKKind::named("dsc"), None);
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

#[test]
fn a_name_is_made_from_its_seed_alone() {
    let options = Options {
        seed: "boat".to_owned(),
        ..Options::default()
    };
    // Pinned: a client that remembers the vessel must find it again after an update.
    assert_eq!(options.self_context(), BOAT);
}

#[test]
fn only_thirty_two_digits_are_written_as_a_uuid() {
    assert_eq!(
        uuid("0123456789abcdef0123456789abcdef"),
        "01234567-89ab-cdef-0123-456789abcdef"
    );
    assert_eq!(uuid("short"), "short");
    let other = "é123456789abcdef0123456789abcde";
    assert_eq!(other.len(), 32);
    assert_eq!(uuid(other), other);
}

#[test]
fn a_block_of_six_ends_where_its_length_says() {
    assert!(admits("fd00::/16", "fd00:1::1"));
    assert!(!admits("fd00::/16", "fd01::1"));
    assert!(!admits("fd00::1", "fd00::2"));
    assert!(admits("::/0", "fe80::1"));
}

// SPEC-0165, criteria 1 to 3: what the settings ask for is what the server does.
#[test]
fn the_options_are_what_the_settings_ask_for() {
    let mut settings = SignalKServer {
        address: "0.0.0.0:3000".parse().expect("an address"),
        allow: vec!["192.168.1.0/24".to_owned(), "fd00::/8".to_owned()],
        relay: [SignalKKind::Depth, SignalKKind::Ais].into(),
        course: true,
    };
    let options = Options::new(&settings, "boat".to_owned()).expect("options");
    assert_eq!(options.allow.len(), 2);
    assert!(options.admits("192.168.1.9".parse().expect("an address")));
    assert!(!options.admits("192.168.2.9".parse().expect("an address")));
    assert_eq!(options.relay, settings.relay);
    assert!(options.course);
    assert_eq!(options.seed, "boat");

    // A block that is none is not left out of the list unsaid.
    settings.allow.push("the cabin".to_owned());
    let refused = Options::new(&settings, "boat".to_owned()).expect_err("no block");
    assert!(refused.contains("the cabin"), "{refused}");
}
