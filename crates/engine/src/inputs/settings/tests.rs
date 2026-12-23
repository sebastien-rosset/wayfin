//! Tests for SPEC-0051, criterion 3: the connection arguments.

use std::path::PathBuf;
use std::time::Duration;

use ingest::n2k::stream::GatewayFormat;
use proptest::prelude::*;
use transport::tcp::server::parse_allowlist;

use super::*;

fn strings(arguments: &[&str]) -> Vec<String> {
    arguments.iter().map(|&a| a.to_owned()).collect()
}

fn connection(name: &str, kind: Kind) -> Connection {
    Connection {
        name: name.to_owned(),
        kind,
        format: None,
        late: Duration::ZERO,
        transducers: Vec::new(),
    }
}

#[test]
fn each_form_of_the_table_parses_to_its_settings() {
    let allow = |text| parse_allowlist(text).expect("allowlist");
    let cases = [
        (
            "plotter=tcp:192.168.1.10:10110",
            connection("plotter", Kind::Tcp("192.168.1.10:10110".into())),
        ),
        (
            "v6=tcp:[::1]:10110",
            connection("v6", Kind::Tcp("[::1]:10110".into())),
        ),
        (
            "wifi=udp:0.0.0.0:10110",
            connection("wifi", Kind::Udp("0.0.0.0:10110".into())),
        ),
        (
            "gps1=serial:/dev/ttyUSB0@4800",
            connection(
                "gps1",
                Kind::Serial("/dev/ttyUSB0".into(), Baud::Fixed(4800)),
            ),
        ),
        (
            "gps1=serial:/dev/serial/by-path/pci-0000:00:14.0@auto",
            connection(
                "gps1",
                Kind::Serial("/dev/serial/by-path/pci-0000:00:14.0".into(), Baud::Auto),
            ),
        ),
        (
            "trip=log:/data/trip.log",
            connection("trip", Kind::Log(PathBuf::from("/data/trip.log"))),
        ),
        (
            "t_1-B=log:C:/x=y.log",
            connection("t_1-B", Kind::Log(PathBuf::from("C:/x=y.log"))),
        ),
        (
            "phone=listen:10110/192.168.1.0/24",
            connection("phone", Kind::Listen(10110, allow("192.168.1.0/24"))),
        ),
        (
            "phone=listen:10110/192.168.1.0/24,10.0.0.7",
            connection(
                "phone",
                Kind::Listen(10110, allow("192.168.1.0/24,10.0.0.7")),
            ),
        ),
        (
            "phone=listen:10110/fd00::/8,192.168.1.0/24",
            connection(
                "phone",
                Kind::Listen(10110, allow("fd00::/8,192.168.1.0/24")),
            ),
        ),
    ];
    for (argument, want) in cases {
        assert_eq!(parse(&strings(&[argument])), Ok(vec![want]), "{argument}");
    }
}

#[test]
fn several_arguments_keep_their_order() {
    let got = parse(&strings(&["b=log:/b", "a=log:/a"])).expect("valid");
    let names: Vec<_> = got.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["b", "a"]);
}

#[test]
fn a_name_is_1_to_32_letters_digits_hyphens_or_underscores() {
    for name in ["a", "7", "-", "_", &"n".repeat(32)] {
        let argument = format!("{name}=log:/x");
        let got = parse(&[argument]).expect("a good name");
        assert_eq!(got[0].name, name);
    }
    for name in [
        "",
        &"n".repeat(33),
        "a b",
        " a",
        "a.b",
        "a:b",
        "é",
        "a\n",
        "a/b",
    ] {
        assert_refused(&format!("{name}=log:/x"));
    }
}

/// Refused alone and after a good argument, with a message that names the argument.
fn assert_refused(argument: &str) {
    for arguments in [vec![argument], vec!["good=log:/g", argument]] {
        let error = parse(&strings(&arguments)).expect_err(argument);
        assert!(
            error.0.contains(argument),
            "the message {:?} does not name {argument:?}",
            error.0
        );
    }
}

#[test]
fn a_bad_argument_is_refused_and_named() {
    let cases = [
        "plain",
        "=",
        "a=",
        "a=tcp",
        "a=ftp:host:21",
        "a=TCP:host:21",
        "a=:host:21",
        "a=tcp:",
        "a=tcp:hostonly",
        "a=tcp:host:",
        "a=tcp::10110",
        "a=tcp:host:65536",
        "a=tcp:host:0",
        "a=udp:0.0.0.0:0",
        "a=listen:10110/fd00::/129",
        "a=listen:10110/10.0.0.1,::g",
        "a=udp:",
        "a=udp:0.0.0.0",
        "a=log:",
        "a=serial:",
        "a=serial:/dev/ttyUSB0",
        "a=serial:/dev/ttyUSB0@",
        "a=serial:@4800",
        "a=serial:/dev/ttyUSB0@fast",
        "a=serial:/dev/ttyUSB0@0",
        "a=serial:/dev/ttyUSB0@-1",
        "a=serial:/dev/ttyUSB0@99999999999",
        "a=listen:",
        "a=listen:10110",
        "a=listen:10110/",
        "a=listen:/10.0.0.1",
        "a=listen:0/10.0.0.1",
        "a=listen:port/10.0.0.1",
        "a=listen:65536/10.0.0.1",
        "a=listen:10110/nonsense",
        "a=listen:10110/192.168.1.0/33",
        "a=listen:10110/10.0.0.1,,10.0.0.2",
    ];
    for argument in cases {
        assert_refused(argument);
    }
}

#[test]
fn a_repeated_name_is_refused_and_named() {
    let error =
        parse(&strings(&["gps=log:/a", "x=log:/x", "gps=udp:0.0.0.0:1"])).expect_err("repeated");
    assert!(error.0.contains("gps"), "{}", error.0);
}

#[test]
fn a_name_that_is_a_place_of_a_server_is_refused() {
    let server = "phone=listen:10110/10.0.0.1";
    for place in ["phone-1", "phone-4"] {
        let other = format!("{place}=log:/x");
        for arguments in [[server, other.as_str()], [other.as_str(), server]] {
            let error = parse(&strings(&arguments)).expect_err("collision");
            assert!(error.0.contains(place), "{}", error.0);
        }
    }
    // There are four places, so this is another name.
    parse(&strings(&[server, "phone-5=log:/x"])).expect("no place of that name");
}

proptest! {
    #[test]
    fn any_arguments_never_panic_and_only_good_names_come_out(
        arguments in prop::collection::vec(
            prop_oneof![".{0,60}", "[a-z=:/@,.\\[\\] 0-9é-]{0,60}"],
            0..4,
        )
    ) {
        if let Ok(connections) = parse(&arguments) {
            for c in connections {
                prop_assert!((1..=32).contains(&c.name.len()));
                prop_assert!(
                    c.name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                );
            }
        }
    }
}

// SPEC-0065, criterion 1.
#[test]
fn every_kind_takes_a_gateway_format() {
    use ingest::n2k::stream::GatewayFormat as F;
    let cases = [
        ("a=tcp+ydraw:192.168.4.1:1457", F::YachtDevicesRaw),
        ("a=udp+actisense:0.0.0.0:60002", F::ActisenseAscii),
        ("a=serial+ikonvert:/dev/ttyUSB0@230400", F::Ikonvert),
        ("a=log+ydraw:/data/n2k.log", F::YachtDevicesRaw),
        ("a=listen+actisense:1457/192.168.1.0/24", F::ActisenseAscii),
    ];
    for (argument, format) in cases {
        let parsed = parse(&strings(&[argument])).expect(argument);
        assert_eq!(parsed[0].format, Some(format), "{argument}");
        let plain = argument.replace(['+'], "").replace("ydraw", "");
        let plain = plain.replace("actisense", "").replace("ikonvert", "");
        let plain = parse(&strings(&[&plain])).expect("the NMEA 0183 form");
        assert_eq!(plain[0].format, None);
        assert_eq!(plain[0].kind, parsed[0].kind, "{argument}");
    }
}

#[test]
fn a_bad_format_or_a_gateway_at_auto_speed_is_refused() {
    for argument in [
        "a=tcp+nmea:host:1",
        "a=tcp+:host:1",
        "a=+ydraw:host:1",
        "a=tcp+ydraw+ydraw:host:1",
        "a=serial+ydraw:/dev/ttyUSB0@auto",
    ] {
        let error = parse(&strings(&[argument])).expect_err(argument);
        assert!(error.0.contains(argument), "{}", error.0);
    }
}

// --- SPEC-0074: late connections --------------------------------------------------------------------

#[test]
fn late_is_read_beside_the_format_in_either_order() {
    let cases = [
        ("a=tcp+late=300:host:1", None, 300),
        (
            "a=udp+ydraw+late=1:0.0.0.0:1",
            Some(GatewayFormat::YachtDevicesRaw),
            1,
        ),
        (
            "a=tcp+late=600+ydraw:host:1",
            Some(GatewayFormat::YachtDevicesRaw),
            600,
        ),
        ("a=tcp:host:1", None, 0),
    ];
    for (argument, format, seconds) in cases {
        let got = parse(&strings(&[argument])).expect(argument);
        assert_eq!(got[0].format, format, "{argument}");
        assert_eq!(got[0].late, Duration::from_secs(seconds), "{argument}");
    }
}

#[test]
fn late_refuses_what_is_not_a_delay() {
    for argument in [
        "a=tcp+late=0:host:1",
        "a=tcp+late=601:host:1",
        "a=tcp+late=+5:host:1",
        "a=tcp+late=1.5:host:1",
        "a=tcp+late=:host:1",
        "a=tcp+late:host:1",
        "a=tcp+late=5+late=5:host:1",
        "a=tcp+ydraw+ydraw:host:1",
    ] {
        let error = parse(&strings(&[argument])).expect_err(argument);
        assert!(error.0.contains(argument), "{}", error.0);
    }
}

// SPEC-0074, criterion 8: the order of the names is the order of preference.
#[test]
fn late_connections_are_named_last() {
    let error = parse(&strings(&["feed=tcp+late=30:host:1", "own=tcp:host:2"])).expect_err("order");
    assert!(error.0.contains("own=tcp:host:2"), "{}", error.0);
    let good = [
        "own=tcp:host:2",
        "feed=tcp+late=30:host:1",
        "sat=tcp+late=5:host:3",
    ];
    assert!(parse(&strings(&good)).is_ok());
}

// --- SPEC-0075: assigned transducers ----------------------------------------------------------------

#[test]
fn transducer_arguments_are_given_to_their_connection() {
    let got = parse(&strings(&[
        "xdr:eng:C:TEMP2=environment.inside.refrigerator.temperature",
        "eng=tcp:host:1",
        "gps=tcp:host:2",
        "xdr:eng:U:=electrical.batteries.house.voltage",
        "xdr:eng:C:a:b=c=environment.water.temperature",
    ]))
    .expect("parses");
    let of: Vec<(char, &str, &str)> = got[0]
        .transducers
        .iter()
        .map(|a| (a.kind(), a.name(), a.path()))
        .collect();
    assert_eq!(
        of,
        [
            ('C', "TEMP2", "environment.inside.refrigerator.temperature"),
            ('U', "", "electrical.batteries.house.voltage"),
            ('C', "a:b=c", "environment.water.temperature"),
        ]
    );
    assert!(got[1].transducers.is_empty());
    assert_eq!(got.len(), 2);
}

#[test]
fn transducer_arguments_that_are_wrong_are_refused() {
    let base = ["eng=tcp:host:1", "n2k=tcp+ydraw:host:2"];
    let first = "xdr:eng:C:T=environment.water.temperature";
    for argument in [
        "xdr:nobody:C:T=environment.water.temperature",
        "xdr:n2k:C:T=environment.water.temperature",
        "xdr:eng:C:U=electrical.batteries.house.voltage",
        "xdr:eng:CC:U=environment.water.temperature",
        "xdr:eng:C=environment.water.temperature",
        "xdr:eng:C:U",
        "xdr:eng:C:T=environment.outside.temperature",
        "xdr:eng:C:U=environment.water.temperature",
    ] {
        let mut arguments = base.to_vec();
        arguments.extend([first, argument]);
        let error = parse(&strings(&arguments)).expect_err(argument);
        assert!(error.0.contains(argument), "{}", error.0);
    }
    let many: Vec<String> = (0..65)
        .map(|n| format!("xdr:eng:C:T{n}=environment.inside.z{n}.temperature"))
        .chain(["eng=tcp:host:1".to_owned()])
        .collect();
    assert!(parse(&many[1..]).is_ok());
    let error = parse(&many).expect_err("one too many");
    assert!(error.0.contains("T64"), "{}", error.0);
}
