//! Tests for SPEC-0077, criteria 1, 2, 4, 6 and 10: connection documents, the order of preference and
//! the reading of the files.

use std::time::Duration;

use proptest::prelude::*;

use super::*;

fn document(body: &str) -> String {
    format!("schema = 1\n{body}\n")
}

fn good(id: &str, body: &str) -> Connection {
    read(id, &document(body)).unwrap_or_else(|problems| panic!("{body}: {problems:?}"))
}

const UDP: &str = "kind = \"udp\"\nhost = \"0.0.0.0\"\nport = 10110";

#[test]
fn a_document_of_each_kind_reads_to_its_settings() {
    let tcp = good(
        "plotter",
        "kind = \"tcp\"\nhost = \"192.168.1.10\"\nport = 10110",
    );
    assert_eq!(tcp.kind, Kind::Tcp("192.168.1.10:10110".to_owned()));
    assert_eq!(
        (tcp.id.as_str(), tcp.label.as_str()),
        ("plotter", "plotter")
    );
    assert_eq!((tcp.priority, tcp.enabled), (100, true));
    assert_eq!((tcp.format, tcp.late), (None, Duration::ZERO));
    assert!(tcp.transducers.is_empty());
    assert_eq!(
        good("v6", "kind = \"tcp\"\nhost = \"fe80::1\"\nport = 1").kind,
        Kind::Tcp("[fe80::1]:1".to_owned())
    );
    assert_eq!(good("w", UDP).kind, Kind::Udp("0.0.0.0:10110".to_owned()));
    assert_eq!(
        good(
            "g",
            "kind = \"serial\"\npath = \"/dev/ttyUSB0\"\nspeed = 4800"
        )
        .kind,
        Kind::Serial("/dev/ttyUSB0".to_owned(), Baud::Fixed(4800))
    );
    assert_eq!(
        good("g", "kind = \"serial\"\npath = \"COM3\"").kind,
        Kind::Serial("COM3".to_owned(), Baud::Auto)
    );
    assert_eq!(
        good("t", "kind = \"log\"\nfile = \"/data/trip.log\"").kind,
        Kind::Log("/data/trip.log".into())
    );
    let server = good(
        "phone",
        "kind = \"listen\"\nport = 10110\nallow = [\"192.168.1.0/24\", \"::1\"]",
    );
    assert!(matches!(server.kind, Kind::Listen(10110, ref allow) if allow.has_ipv6()));
    assert_eq!(server.names(), ["phone-1", "phone-2", "phone-3", "phone-4"]);
    let all = good(
        "bus",
        &format!(
            "{UDP}\nname = \"Mast\"\nenabled = false\npriority = 7\nformat = \"ydraw\"\nlate = 600"
        ),
    );
    assert_eq!(
        (all.label.as_str(), all.priority, all.enabled),
        ("Mast", 7, false)
    );
    assert_eq!(all.format, Some(GatewayFormat::YachtDevicesRaw));
    assert_eq!(all.late, Duration::from_secs(600));
    for (format, expected) in [
        ("nmea0183", None),
        ("actisense", Some(GatewayFormat::ActisenseAscii)),
        ("ikonvert", Some(GatewayFormat::Ikonvert)),
        ("candump", Some(GatewayFormat::Candump)),
    ] {
        assert_eq!(
            good("a", &format!("{UDP}\nformat = \"{format}\"")).format,
            expected
        );
    }
    let bus = good(
        "a",
        &format!("{UDP}\nformat = \"candump\"\ninterface = \"can1\""),
    );
    assert_eq!(bus.interface.as_deref(), Some("can1"));
    let named = good(
        "eng",
        &format!(
            "{UDP}\n[[transducer]]\ntype = \"C\"\nname = \"T\"\npath = \"environment.inside.refrigerator.temperature\"\n\
             [[transducer]]\ntype = \"U\"\nname = \"\"\npath = \"electrical.batteries.house.voltage\""
        ),
    );
    assert_eq!(named.transducers.len(), 2);
    assert_eq!(
        (named.transducers[1].kind(), named.transducers[1].name()),
        ('U', "")
    );
}

// SPEC-0096 criterion 5, SPEC-0107 criterion 7.
#[test]
fn the_actisense_binary_format_reads_on_every_live_kind() {
    for body in [
        "kind = \"tcp\"\nhost = \"a\"\nport = 1",
        "kind = \"udp\"\nhost = \"0.0.0.0\"\nport = 1",
        "kind = \"serial\"\npath = \"/dev/x\"\nspeed = 115200",
        "kind = \"listen\"\nport = 1\nallow = [\"10.0.0.1\"]",
    ] {
        let connection = good("ngt", &format!("{body}\nformat = \"actisense-binary\""));
        assert_eq!(
            connection.format,
            Some(GatewayFormat::ActisenseBinary),
            "{body}"
        );
    }
}

// SPEC-0116 criterion 1.
#[test]
fn a_log_of_actisense_binary_frames_parses() {
    let connection = good(
        "ebl",
        "kind = \"log\"\nfile = \"a.ebl\"\nformat = \"actisense-binary\"",
    );
    assert_eq!(connection.format, Some(GatewayFormat::ActisenseBinary));
}

// SPEC-0117 criterion 1.
#[test]
fn a_socketcan_connection_parses_on_linux_and_is_refused_elsewhere() {
    let text = "kind = \"socketcan\"\ninterface = \"can0\"";
    if cfg!(target_os = "linux") {
        let connection = good("bus", text);
        assert_eq!(connection.kind, Kind::SocketCan("can0".to_owned()));
        assert_eq!(connection.format, Some(GatewayFormat::Candump));
        assert_eq!(connection.interface, None);
    } else {
        let problems = read("bus", &document(text)).expect_err("refused");
        assert!(problems.iter().any(|p| p.contains("Linux")), "{problems:?}");
    }
    for (more, field) in [
        ("", "interface"),
        ("\ninterface = \"can0\"\nformat = \"candump\"", "format"),
        ("\ninterface = \"can0\"\nport = 1", "port"),
        ("\ninterface = \"a name\"", "interface"),
    ] {
        let problems =
            read("bus", &document(&format!("kind = \"socketcan\"{more}"))).expect_err("refused");
        assert!(
            problems.iter().any(|p| p.starts_with(field)),
            "{more}: {problems:?}"
        );
    }
}

#[test]
fn each_wrong_document_is_refused_with_its_field() {
    let serial = "kind = \"serial\"\npath = \"/dev/x\"";
    let fridge =
        "[[transducer]]\ntype = \"C\"\nname = \"T\"\npath = \"environment.inside.temperature\"";
    let cases = [
        (
            format!("{UDP}\nformat = \"ydraw\"\ninterface = \"can0\""),
            "interface",
        ),
        (
            format!("{UDP}\nformat = \"candump\"\ninterface = \"a name\""),
            "interface",
        ),
        ("host = \"a\"\nport = 1".to_owned(), "kind"),
        ("kind = \"ftp\"".to_owned(), "kind"),
        ("kind = \"tcp\"\nport = 1".to_owned(), "host"),
        ("kind = \"tcp\"\nhost = \"a\"".to_owned(), "port"),
        ("kind = \"tcp\"\nhost = \"\"\nport = 1".to_owned(), "host"),
        ("kind = \"tcp\"\nhost = \"a\"\nport = 0".to_owned(), "port"),
        (
            "kind = \"tcp\"\nhost = \"a\"\nport = 65536".to_owned(),
            "port",
        ),
        ("kind = \"serial\"".to_owned(), "path"),
        (format!("{serial}\nspeed = 0"), "speed"),
        (format!("{serial}\nport = 1"), "port"),
        (format!("{serial}\nformat = \"ikonvert\""), "speed"),
        (format!("{serial}\nformat = \"candump\""), "speed"),
        ("kind = \"log\"".to_owned(), "file"),
        (format!("{UDP}\nformat = \"ngt1\""), "format"),
        (format!("{UDP}\nfile = \"a\""), "file"),
        ("kind = \"listen\"\nport = 1".to_owned(), "allow"),
        (
            "kind = \"listen\"\nport = 1\nallow = []".to_owned(),
            "allow",
        ),
        (
            "kind = \"listen\"\nport = 1\nallow = [\"nope\"]".to_owned(),
            "allow",
        ),
        (
            "kind = \"listen\"\nport = 1\nallow = [\"::1,::2\"]".to_owned(),
            "allow",
        ),
        (format!("{UDP}\nname = \"\""), "name"),
        (format!("{UDP}\nname = \"{}\"", "x".repeat(65)), "name"),
        (format!("{UDP}\npriority = 0"), "priority"),
        (format!("{UDP}\npriority = 1001"), "priority"),
        (format!("{UDP}\nlate = 601"), "late"),
        (format!("{UDP}\nlate = -1"), "late"),
        (format!("{UDP}\nformat = \"seatalk\""), "format"),
        (format!("{UDP}\nbaud = 1"), "baud"),
        (format!("{UDP}\nformat = \"ydraw\"\n{fridge}"), "transducer"),
        (format!("{UDP}\n{fridge}\n{fridge}"), "transducer.2.path"),
        (
            format!(
                "{UDP}\n{fridge}\n{}",
                fridge.replace("inside.temperature", "outside.temperature")
            ),
            "transducer.2.name",
        ),
        (
            format!("{UDP}\n{}", fridge.replace("\"C\"", "\"U\"")),
            "transducer.1.path",
        ),
        (
            format!("{UDP}\n{}", fridge.replace("\"C\"", "\"CC\"")),
            "transducer.1.type",
        ),
    ];
    for (body, named) in cases {
        let problems = read("a", &document(&body)).expect_err(&body);
        assert_eq!(problems.len(), 1, "{body}: {problems:?}");
        assert!(
            problems[0].starts_with(&format!("{named}: ")),
            "{body}: {problems:?}"
        );
    }
    for bad in ["", "a b", "é", "a.b", &"x".repeat(33)] {
        assert!(read(bad, &document(UDP)).is_err(), "{bad}");
    }
}

fn reading(files: &[(&str, &str)]) -> Reading {
    files
        .iter()
        .map(|&(id, body)| (id.to_owned(), Ok(document(body))))
        .collect()
}

fn ids(update: &Update) -> Vec<&str> {
    update.connections.iter().map(|c| c.id.as_str()).collect()
}

#[test]
fn preference_is_by_priority_then_id_with_late_ones_last() {
    let connections = [
        good("b", UDP),
        good("a", UDP),
        good("sat", &format!("{UDP}\nlate = 60\npriority = 1")),
        good("c", &format!("{UDP}\npriority = 5")),
    ];
    let order: Vec<&str> = preference(&connections)
        .into_iter()
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(order, ["c", "a", "b", "sat"]);
}

#[test]
fn the_first_reading_is_applied_at_once() {
    let mut files = Files::default();
    let update = files.update(reading(&[("a", UDP), ("b", UDP)]));
    assert_eq!(ids(&update), ["a", "b"]);
    assert!(update.problems.is_empty());
}

// Criterion 6.
#[test]
fn a_file_is_applied_only_when_two_readings_agree() {
    let mut files = Files::default();
    files.update(reading(&[("a", UDP)]));
    let renamed = |label: &str| reading(&[("a", &format!("{UDP}\nname = \"{label}\""))]);
    for label in ["one", "two", "three"] {
        let update = files.update(renamed(label));
        assert_eq!(update.connections[0].label, "a", "{label}");
    }
    assert_eq!(files.update(renamed("three")).connections[0].label, "three");
    // A file that comes and one that goes are changes like any other.
    let both = reading(&[("b", UDP)]);
    assert_eq!(ids(&files.update(both.clone())), ["a"]);
    assert_eq!(ids(&files.update(both)), ["b"]);
}

// Criterion 10.
#[test]
fn a_file_that_becomes_wrong_leaves_the_connection_and_is_said_once() {
    let mut files = Files::default();
    files.update(reading(&[("a", UDP)]));
    let wrong = reading(&[("a", "kind = \"ftp\""), ("b", UDP)]);
    files.update(wrong.clone());
    let update = files.update(wrong.clone());
    assert_eq!(ids(&update), ["a", "b"]);
    assert_eq!(update.problems.len(), 1, "{:?}", update.problems);
    assert!(
        update.problems[0].starts_with("connections/a.toml: kind: "),
        "{:?}",
        update.problems
    );
    assert!(files.update(wrong).problems.is_empty());
    // A file that cannot be read is the same.
    let mut unreadable = reading(&[("b", UDP)]);
    unreadable.insert("a".to_owned(), Err("denied".to_owned()));
    files.update(unreadable.clone());
    let update = files.update(unreadable);
    assert_eq!(ids(&update), ["a", "b"]);
    assert_eq!(update.problems, ["connections/a.toml: denied"]);
}

#[test]
fn the_places_of_a_server_keep_their_names_for_the_earlier_id() {
    let server = "kind = \"listen\"\nport = 1\nallow = [\"::1\"]";
    let mut files = Files::default();
    let update = files.update(reading(&[("phone", server), ("phone-1", UDP), ("z", UDP)]));
    assert_eq!(ids(&update), ["phone", "z"]);
    assert_eq!(update.problems.len(), 1);
    assert!(
        update.problems[0].contains("phone-1"),
        "{:?}",
        update.problems
    );
}

#[test]
fn documents_beyond_the_limit_are_not_applied() {
    let mut files = Files::default();
    let many: Reading = (0..MAX_DOCUMENTS + 2)
        .map(|i| (format!("c{i:03}"), Ok(document(UDP))))
        .collect();
    let update = files.update(many);
    assert_eq!(update.connections.len(), MAX_DOCUMENTS);
    assert_eq!(update.problems.len(), 2);
}

#[test]
fn a_directory_is_read_file_by_file() {
    let directory = std::env::temp_dir().join(format!("documents-{}", std::process::id()));
    let connections = directory.join(DIRECTORY);
    // No data directory is an error, and a data directory with no folder has no connections.
    assert!(read_directory(&directory).is_err());
    std::fs::create_dir_all(&directory).expect("directory");
    assert!(read_directory(&directory).expect("reading").is_empty());
    std::fs::create_dir_all(connections.join("folder.toml")).expect("directory");
    std::fs::write(connections.join("a.toml"), document(UDP)).expect("file");
    std::fs::write(connections.join("big.toml"), "#".repeat(65 * 1024)).expect("file");
    std::fs::write(connections.join("bytes.toml"), [0xff, 0xfe]).expect("file");
    std::fs::write(connections.join("notes.txt"), "x").expect("file");
    let reading = read_directory(&directory).expect("reading");
    let found: Vec<&str> = reading.keys().map(String::as_str).collect();
    assert_eq!(found, ["a", "big", "bytes", "folder"]);
    assert!(reading["a"].is_ok());
    for bad in ["big", "bytes", "folder"] {
        assert!(reading[bad].is_err(), "{bad}");
    }
    let _ = std::fs::remove_dir_all(directory);
}

proptest! {
    // Criterion 2.
    #[test]
    fn any_document_is_read_without_a_panic(id in ".{0,40}", text in ".*") {
        let _ = read(&id, &text);
    }

    #[test]
    fn any_host_and_list_are_read_without_a_panic(host in ".{0,40}", allow in ".{0,40}") {
        let _ = read("a", &format!("schema = 1\nkind = \"tcp\"\nhost = {host:?}\nport = 1\n"));
        let _ = read("a", &format!("schema = 1\nkind = \"listen\"\nport = 1\nallow = [{allow:?}]\n"));
    }
}

// --- SPEC-0147 criterion 4: course_output -------------------------------------------------------------

#[test]
fn a_course_output_is_read_for_a_tcp_client_and_a_serial_port() {
    use crate::inputs::course_output::CourseSentence::{Apb, Bearing, Xte};

    let tcp = "kind = \"tcp\"\nhost = \"h\"\nport = 1";
    assert!(good("a", tcp).course_output.is_empty());
    let chosen = good(
        "a",
        &format!("{tcp}\ncourse_output = [\"apb\", \"xte\", \"bearing\", \"apb\"]"),
    );
    assert_eq!(chosen.course_output, [Apb, Xte, Bearing]);
    let serial = "kind = \"serial\"\npath = \"COM3\"\ncourse_output = [\"xte\"]";
    assert_eq!(good("b", serial).course_output, [Xte]);
}

#[test]
fn a_course_output_is_refused_where_it_cannot_be_written_or_is_not_a_sentence() {
    let on = "course_output = [\"xte\"]";
    let refused = [
        format!("{UDP}\n{on}"),
        format!("kind = \"log\"\nfile = \"f\"\n{on}"),
        format!("kind = \"tcp\"\nhost = \"h\"\nport = 1\nformat = \"actisense\"\n{on}"),
        "kind = \"tcp\"\nhost = \"h\"\nport = 1\ncourse_output = [\"gll\"]".to_owned(),
    ];
    for body in refused {
        let problems = read("a", &document(&body)).expect_err(&body);
        assert!(
            problems.iter().any(|p| p.starts_with("course_output")),
            "{body}: {problems:?}"
        );
    }
}

/// SPEC-0251, criterion 1.
#[cfg(target_os = "linux")]
#[test]
fn a_can_interface_takes_a_course_output_and_a_relay_and_no_alerts() {
    let can = "kind = \"socketcan\"\ninterface = \"can0\"";
    let text = format!("{can}\ncourse_output = [\"xte\", \"navigation\"]\nrelay = [\"depth\"]");
    let connection = good("bus", &text);
    assert_eq!(connection.course_output.len(), 2);
    assert_eq!(connection.relay.len(), 1);
    for (more, field) in [
        ("course_output = [\"apb\"]", "course_output"),
        ("alert_output = [\"alr\"]", "alert_output"),
        ("alert_output = [\"alert\"]", "alert_output"),
    ] {
        let problems = read("bus", &document(&format!("{can}\n{more}"))).expect_err(more);
        assert!(
            problems.iter().any(|p| p.starts_with(field)),
            "{more}: {problems:?}"
        );
    }
    let log = "kind = \"log\"\nfile = \"f\"\nformat = \"candump\"";
    for more in [
        "course_output = [\"xte\"]",
        "relay = [\"depth\"]",
        "alert_output = [\"alr\"]",
    ] {
        assert!(
            read("a", &document(&format!("{log}\n{more}"))).is_err(),
            "{more}"
        );
    }
}

/// SPEC-0252, criterion 1.
#[cfg(target_os = "linux")]
#[test]
fn an_engine_bus_is_read_only_and_engine_data_goes_to_nmea2000_alone() {
    let can = "kind = \"socketcan\"\ninterface = \"can1\"";
    let engine = format!("{can}\nengine_bus = true");
    assert!(good("e", &engine).engine_bus);
    assert!(!good("b", can).engine_bus);
    assert_eq!(
        good("b", &format!("{can}\nrelay = [\"engine\"]")).relay,
        [RelayKind::Engine]
    );
    for (text, field) in [
        (format!("{engine}\nrelay = [\"depth\"]"), "relay"),
        (
            format!("{engine}\ncourse_output = [\"xte\"]"),
            "course_output",
        ),
        (
            format!("{engine}\nalert_output = [\"alr\"]"),
            "alert_output",
        ),
        (
            "kind = \"tcp\"\nhost = \"h\"\nport = 1\nengine_bus = true".to_owned(),
            "engine_bus",
        ),
        (
            "kind = \"tcp\"\nhost = \"h\"\nport = 1\nrelay = [\"engine\"]".to_owned(),
            "relay",
        ),
    ] {
        let problems = read("a", &document(&text)).expect_err(&text);
        assert!(
            problems.iter().any(|p| p.starts_with(field)),
            "{text}: {problems:?}"
        );
    }
}

// --- SPEC-0157: UDP and server output --------------------------------------------------------------

#[test]
fn a_udp_connection_reads_where_it_sends_and_a_server_takes_a_course_output() {
    use crate::inputs::course_output::CourseSentence::Xte;

    assert_eq!(good("a", UDP).send_to, None);
    let body = format!("{UDP}\nsend_to = \"192.168.1.255:10110\"\ncourse_output = [\"xte\"]");
    let chosen = good("a", &body);
    assert_eq!(chosen.send_to, "192.168.1.255:10110".parse().ok());
    assert_eq!(chosen.course_output, [Xte]);
    let six = format!("{UDP}\nsend_to = \"[ff02::1]:2000\"");
    assert_eq!(good("b", &six).send_to, "[ff02::1]:2000".parse().ok());
    let server = "kind = \"listen\"\nport = 1\nallow = [\"::1\"]\ncourse_output = [\"xte\"]";
    assert_eq!(good("c", server).course_output, [Xte]);
}

#[test]
fn a_destination_and_a_course_output_are_refused_where_they_make_no_sense() {
    let on = "course_output = [\"xte\"]";
    let to = "send_to = \"10.0.0.1:10110\"";
    let server = "kind = \"listen\"\nport = 1\nallow = [\"::1\"]";
    let refused = [
        (
            "send_to",
            format!("kind = \"tcp\"\nhost = \"h\"\nport = 1\n{to}"),
        ),
        ("send_to", format!("{server}\n{to}")),
        (
            "send_to",
            format!("{UDP}\nsend_to = \"autopilot.local:10110\""),
        ),
        ("send_to", format!("{UDP}\nsend_to = \"10.0.0.1\"")),
        ("send_to", format!("{UDP}\nsend_to = \"10.0.0.1:0\"")),
        ("course_output", format!("{UDP}\n{on}")),
        (
            "course_output",
            format!("{UDP}\n{to}\nformat = \"actisense-binary\"\n{on}"),
        ),
        (
            "course_output",
            format!("{server}\nformat = \"actisense-binary\"\n{on}"),
        ),
    ];
    for (field, body) in refused {
        let problems = read("a", &document(&body)).expect_err(&body);
        assert!(
            problems.iter().any(|p| p.starts_with(field)),
            "{body}: {problems:?}"
        );
    }
}

#[test]
fn a_gateway_of_actisense_binary_frames_takes_the_messages() {
    use crate::inputs::course_output::CourseSentence::{Navigation, Route, Xte};

    let gateway =
        "kind = \"serial\"\npath = \"COM3\"\nspeed = 115200\nformat = \"actisense-binary\"";
    let chosen = good(
        "ngt",
        &format!("{gateway}\ncourse_output = [\"xte\", \"navigation\", \"route\"]"),
    );
    assert_eq!(chosen.course_output, [Xte, Navigation, Route]);
    let tcp = "kind = \"tcp\"\nhost = \"h\"\nport = 1";
    for body in [
        format!("{gateway}\ncourse_output = [\"apb\"]"),
        format!("{tcp}\ncourse_output = [\"navigation\"]"),
        format!("{tcp}\ncourse_output = [\"route\"]"),
        format!("{tcp}\nformat = \"actisense\"\ncourse_output = [\"xte\"]"),
    ] {
        let problems = read("a", &document(&body)).expect_err(&body);
        assert!(
            problems.iter().any(|p| p.starts_with("course_output")),
            "{body}: {problems:?}"
        );
    }
}

// SPEC-0160 criterion 11.
#[test]
fn relay_is_read_where_it_can_be_written_and_refused_elsewhere() {
    use ingest::output::RelayKind::{Depth, Wind};

    let tcp = "kind = \"tcp\"\nhost = \"h\"\nport = 1";
    assert!(good("a", tcp).relay.is_empty());
    let body = format!("{tcp}\nrelay = [\"depth\", \"wind\", \"depth\"]");
    assert_eq!(good("a", &body).relay, [Depth, Wind]);
    let gateway = format!("{tcp}\nformat = \"actisense-binary\"\nrelay = [\"wind\"]");
    assert_eq!(good("a", &gateway).relay, [Wind]);
    // SPEC-0190: a gateway that takes frames is written to as well.
    let frames = format!("{tcp}\nformat = \"ydraw\"\nrelay = [\"wind\"]");
    assert_eq!(good("a", &frames).relay, [Wind]);
    for body in [
        format!("{UDP}\nrelay = [\"depth\"]"),
        "kind = \"log\"\nfile = \"f\"\nrelay = [\"depth\"]".to_owned(),
        format!("{tcp}\nformat = \"actisense\"\nrelay = [\"depth\"]"),
        format!("{tcp}\nrelay = [\"sonar\"]"),
    ] {
        let problems = read("a", &document(&body)).expect_err(&body);
        assert!(
            problems.iter().any(|p| p.starts_with("relay")),
            "{body}: {problems:?}"
        );
    }
}

// --- SPEC-0170 criterion 9: course_bearings --------------------------------------------------------

#[test]
fn the_bearings_of_a_course_output_are_magnetic_unless_it_says_true() {
    use crate::inputs::course_output::CourseBearings;

    let on = "kind = \"tcp\"\nhost = \"h\"\nport = 1\ncourse_output = [\"apb\"]";
    assert_eq!(good("a", on).course_bearings, CourseBearings::Magnetic);
    for (name, want) in [
        ("magnetic", CourseBearings::Magnetic),
        ("true", CourseBearings::True),
    ] {
        let body = format!("{on}\ncourse_bearings = \"{name}\"");
        assert_eq!(good("a", &body).course_bearings, want);
    }
}

#[test]
fn bearings_are_refused_when_unknown_or_with_nothing_to_send() {
    let tcp = "kind = \"tcp\"\nhost = \"h\"\nport = 1";
    for body in [
        format!("{tcp}\ncourse_output = [\"apb\"]\ncourse_bearings = \"grid\""),
        format!("{tcp}\ncourse_bearings = \"true\""),
    ] {
        let problems = read("a", &document(&body)).expect_err(&body);
        assert!(
            problems.iter().any(|p| p.starts_with("course_bearings")),
            "{body}: {problems:?}"
        );
    }
}

// --- SPEC-0189 criterion 12: alert_output --------------------------------------------------------------

#[test]
fn alert_output_is_read_where_its_format_can_be_written() {
    use ingest::output::AlertFormat::{Alert, Alf, Alr};
    let tcp = "kind = \"tcp\"\nhost = \"h\"\nport = 1";
    assert!(good("a", tcp).alert_output.is_empty());
    let chosen = good(
        "a",
        &format!("{tcp}\nalert_output = [\"alr\", \"alf\", \"alr\"]"),
    );
    assert_eq!(chosen.alert_output, [Alr, Alf]);
    let gateway = format!("{tcp}\nformat = \"actisense-binary\"\nalert_output = [\"alert\"]");
    assert_eq!(good("b", &gateway).alert_output, [Alert]);
}

#[test]
fn alert_output_is_refused_where_it_cannot_be_written_or_is_not_a_format() {
    let tcp = "kind = \"tcp\"\nhost = \"h\"\nport = 1";
    for body in [
        format!("{tcp}\nalert_output = [\"alarm\"]"),
        format!("{tcp}\nalert_output = [\"alert\"]"),
        format!("{tcp}\nformat = \"actisense-binary\"\nalert_output = [\"alr\"]"),
        format!("{tcp}\nformat = \"ydraw\"\nalert_output = [\"alert\"]"),
        format!("{tcp}\nformat = \"ydraw\"\nalert_output = [\"alr\"]"),
        format!("{UDP}\nalert_output = [\"alr\"]"),
        "kind = \"log\"\nfile = \"x\"\nalert_output = [\"alr\"]".to_owned(),
    ] {
        let problems = read("a", &document(&body)).expect_err(&body);
        assert!(
            problems.iter().any(|p| p.starts_with("alert_output")),
            "{body}: {problems:?}"
        );
    }
}

// SPEC-0025, criterion 18: the document of a gateway needs no speed, and the port is opened to
// detect it for that format.
#[test]
fn a_serial_gateway_document_without_a_speed_detects_it() {
    for (word, format) in [
        ("ydraw", GatewayFormat::YachtDevicesRaw),
        ("actisense", GatewayFormat::ActisenseAscii),
        ("actisense-binary", GatewayFormat::ActisenseBinary),
    ] {
        let body = format!("kind = \"serial\"\npath = \"/dev/x\"\nformat = \"{word}\"");
        let found = good("a", &body);
        let Kind::Serial(_, baud) = found.kind else {
            panic!("a serial port: {word}");
        };
        let config = crate::inputs::serial_config(found.format, baud);
        assert_eq!(config.baud, transport::BaudMode::Auto { hint: None });
        assert_eq!(config.detector.expects, Some(format), "{word}");
    }
}
