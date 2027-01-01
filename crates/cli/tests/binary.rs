//! Tests for SPEC-0051, criterion 12 (and criterion 3, nothing started), and SPEC-0053, criterion 8:
//! the headless binary.

#![allow(clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use ingest::nmea0183::checksum;

const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";
const DPT: &str = "SDDPT,10.5,0.5";
const GGA: &str = "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,";

fn timed(seconds: u64, body: &str) -> String {
    let tag = format!("c:{seconds}");
    format!(
        "\\{tag}*{:02X}\\${body}*{:02X}\r\n",
        checksum(&tag),
        checksum(body)
    )
}

fn temp_log(name: &str, text: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("binary-{}-{name}.log", std::process::id()));
    std::fs::write(&path, text).expect("write the log");
    path
}

/// A data directory with one connection document for each entry.
fn data(name: &str, documents: &[(&str, String)]) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("binary-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("connections")).expect("directory");
    for (id, body) in documents {
        let file = directory.join("connections").join(format!("{id}.toml"));
        std::fs::write(file, format!("schema = 1\n{body}\n")).expect("document");
    }
    directory
}

fn log_document(log: &std::path::Path) -> String {
    format!("kind = \"log\"\nfile = {:?}", log.display().to_string())
}

/// The arguments of an engine with these documents.
fn with(name: &str, documents: &[(&str, String)]) -> Vec<String> {
    let directory = data(name, documents);
    vec!["--data-dir".to_owned(), directory.display().to_string()]
}

/// The arguments of an engine that replays this log as the connection `trip`.
fn replaying(name: &str, log: &std::path::Path) -> Vec<String> {
    with(name, &[("trip", log_document(log))])
}

/// The status of a child that ends within `limit`; one that does not is killed, and the test fails.
fn wait_within(child: &mut Child, limit: Duration) -> ExitStatus {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait().expect("wait") {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the binary did not exit within {limit:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Runs the binary to its end, or kills it after `limit`; gives the status, stdout and stderr.
fn run(arguments: &[String], limit: Duration) -> (ExitStatus, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_engine"));
    command.args(arguments);
    finish(&mut command, limit)
}

/// Runs a prepared engine as `run` does, so that one that never ends fails the test.
fn finish(command: &mut Command, limit: Duration) -> (ExitStatus, String, String) {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let drain = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = pipe.read_to_string(&mut text);
            text
        })
    };
    let out = drain(Box::new(child.stdout.take().expect("stdout")));
    let err = drain(Box::new(child.stderr.take().expect("stderr")));
    let status = wait_within(&mut child, limit);
    (
        status,
        out.join().expect("stdout"),
        err.join().expect("stderr"),
    )
}

/// The last thing printed about a path.
fn last<'a>(output: &'a str, path: &str) -> &'a str {
    output
        .lines()
        .rfind(|l| l.contains(path))
        .unwrap_or_else(|| panic!("no line for {path} in:\n{output}"))
}

#[test]
fn a_log_is_printed_with_path_value_unit_source_and_age_and_the_binary_exits() {
    let log = temp_log("live", &timed(1_700_000_000, RMC));
    let (status, output, errors) = run(&replaying("live", &log), Duration::from_secs(10));
    assert!(status.success(), "{errors}");

    let position = last(&output, "navigation.position");
    assert!(position.contains("48.1"), "{position}");
    assert!(position.contains("11.5"), "{position}");
    let speed = last(&output, "navigation.speedOverGround");
    // 22.4 knots in metres per second.
    assert!(speed.contains("11.5"), "{speed}");
    assert!(speed.contains("m/s"), "{speed}");
    for line in [position, speed] {
        assert!(line.contains("nmea0183:trip:GPRMC"), "{line}");
        assert!(line.contains("age"), "{line}");
        // A live value has no mark after its age.
        assert!(line.ends_with(" s"), "{line}");
    }
    let _ = std::fs::remove_file(log);
}

#[test]
fn a_value_that_went_stale_is_marked_stale() {
    // The position times out after 5 s; the replay runs at the recorded speed.
    let text = timed(1_700_000_000, RMC) + &timed(1_700_000_006, DPT);
    let log = temp_log("stale", &text);
    let (status, output, errors) = run(&replaying("stale", &log), Duration::from_secs(20));
    assert!(status.success(), "{errors}");
    let position = last(&output, "navigation.position");
    assert!(position.contains("stale"), "{position}");
    let depth = last(&output, "environment.depth.belowTransducer");
    assert!(depth.contains("nmea0183:trip:SDDPT"), "{depth}");
    // A live value has no mark after its age.
    assert!(depth.ends_with(" s"), "{depth}");
    let _ = std::fs::remove_file(log);
}

// SPEC-0077, criterion 12: the connection arguments are gone.
#[test]
fn an_old_connection_argument_is_named_and_the_binary_fails_without_output() {
    let log = temp_log("bad", &timed(1_700_000_000, RMC));
    let arguments = replaying("bad", &log);
    let connection = format!("trip=log:{}", log.display());
    let transducer = "xdr:trip:A:R=steering.rudderAngle".to_owned();
    for old in [connection, transducer] {
        let mut arguments = arguments.clone();
        arguments.push(old.clone());
        let (status, output, errors) = run(&arguments, Duration::from_secs(10));
        assert!(!status.success());
        assert!(errors.contains(&old), "{errors}");
        assert!(!output.contains("navigation."), "{output}");
    }
    let _ = std::fs::remove_file(log);
}

#[test]
fn a_wrong_document_is_said_and_the_others_are_opened() {
    let log = temp_log("wrong", &timed(1_700_000_000, RMC));
    let arguments = with(
        "wrong",
        &[
            ("trip", log_document(&log)),
            ("nope", "kind = \"ftp\"".to_owned()),
        ],
    );
    let (status, output, errors) = run(&arguments, Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    assert_eq!(
        errors.matches("connections/nope.toml: kind: ").count(),
        1,
        "{errors}"
    );
    assert!(last(&output, "navigation.position").contains("nmea0183:trip:GPRMC"));
    let _ = std::fs::remove_file(log);
}

// Criterion 5.
#[test]
fn a_log_added_while_running_is_read_and_printed() {
    let log = temp_log("later", &timed(1_700_000_000, RMC));
    let directory = data("later", &[]);
    let file = directory.join("connections/trip.toml");
    let document = format!("schema = 1\n{}\n", log_document(&log));
    let added = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        std::fs::write(file, document).expect("document");
    });
    let arguments = ["--data-dir".to_owned(), directory.display().to_string()];
    let started = Instant::now();
    let (status, output, errors) = run(&arguments, Duration::from_secs(10));
    added.join().expect("written");
    assert!(status.success(), "{errors}");
    assert!(last(&output, "navigation.position").contains("nmea0183:trip:GPRMC"));
    // Seen at the second reading after it was written, and printed within the second after.
    assert!(
        started.elapsed() < Duration::from_secs(6),
        "{:?}",
        started.elapsed()
    );
    let _ = std::fs::remove_file(log);
}

#[test]
fn a_connection_added_while_running_is_opened() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = closed.local_addr().expect("address").port();
    drop(closed);
    let directory = data("added", &[]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(&directory)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let errors = BufReader::new(child.stderr.take().expect("stderr"));
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Some(Ok(line)) = errors.lines().next() {
            let _ = sender.send(line);
        }
    });
    // With no connection it runs and waits.
    std::thread::sleep(Duration::from_millis(500));
    assert!(child.try_wait().expect("wait").is_none());
    std::fs::write(
        directory.join("connections/gps.toml"),
        format!("schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {port}\n"),
    )
    .expect("document");
    let first = receiver.recv_timeout(Duration::from_secs(10));
    let _ = child.kill();
    let _ = child.wait();
    let first = first.expect("a line on the error output");
    assert!(
        first.starts_with("gps: disconnected: OpenFailed"),
        "{first}"
    );
}

#[test]
fn a_value_its_source_calls_void_is_not_printed_as_live() {
    let text = timed(1_700_000_000, RMC) + &timed(1_700_000_001, "GPRMC,123520,V,,,,,,,230394,,");
    let log = temp_log("void", &text);
    let (status, output, errors) = run(&replaying("void", &log), Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    let position = last(&output, "navigation.position");
    assert!(position.contains("no valid data"), "{position}");
    let _ = std::fs::remove_file(log);
}

#[test]
fn a_closed_output_ends_the_binary_without_a_panic() {
    let log = temp_log("closed", &timed(1_700_000_000, RMC));
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .args(replaying("closed", &log))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    drop(child.stdout.take());
    let status = wait_within(&mut child, Duration::from_secs(10));
    let mut errors = String::new();
    child
        .stderr
        .take()
        .expect("stderr")
        .read_to_string(&mut errors)
        .expect("read stderr");
    assert!(status.success(), "{errors}");
    assert!(!errors.contains("panicked"), "{errors}");
    let _ = std::fs::remove_file(log);
}

#[cfg(unix)]
#[test]
fn an_argument_that_is_not_text_is_refused_without_a_panic() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let mut command = Command::new(env!("CARGO_BIN_EXE_engine"));
    command.arg(OsStr::from_bytes(b"a=log:\xff"));
    let (status, _, errors) = finish(&mut command, Duration::from_secs(10));
    assert_eq!(status.code(), Some(1), "{errors}");
    assert!(errors.contains("a=log:"), "{errors}");
}

/// The name of the default data directory: the repository's.
#[cfg(target_os = "linux")]
fn directory_name() -> &'static str {
    let url = env!("CARGO_PKG_REPOSITORY");
    url.rsplit('/').next().expect("a name")
}

// SPEC-0076, criterion 10.
#[cfg(target_os = "linux")]
#[test]
fn without_data_dir_the_directory_of_the_user_is_read() {
    let base = data("default-read", &[]).join("share");
    let connections = base.join(directory_name()).join("connections");
    std::fs::create_dir_all(&connections).expect("directory");
    let log = temp_log("default-read", &timed(1_700_000_000, RMC));
    let document = format!("schema = 1\n{}\n", log_document(&log));
    std::fs::write(connections.join("trip.toml"), document).expect("document");

    let mut command = Command::new(env!("CARGO_BIN_EXE_engine"));
    command.env("XDG_DATA_HOME", &base);
    let (status, output, errors) = finish(&mut command, Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    assert!(
        errors.contains(&base.join(directory_name()).display().to_string()),
        "{errors}"
    );
    assert!(output.contains("navigation.position"), "{output}");
}

// SPEC-0076, criterion 10.
#[cfg(target_os = "linux")]
#[test]
fn a_default_directory_that_is_not_there_is_made() {
    let home = data("default-made", &[]);
    let expected = home.join(".local/share").join(directory_name());
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .env_remove("XDG_DATA_HOME")
        .env("HOME", &home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the binary starts");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !expected.is_dir() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let running = child.try_wait().expect("wait").is_none();
    let _ = child.kill();
    let _ = child.wait();
    assert!(expected.is_dir(), "{}", expected.display());
    assert!(running, "with no connection it waits for one");
}

// SPEC-0076, criterion 10.
#[cfg(target_os = "linux")]
#[test]
fn with_no_directory_to_use_data_dir_is_asked_for() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_engine"));
    command.env_clear();
    let (status, output, errors) = finish(&mut command, Duration::from_secs(10));
    assert_eq!(status.code(), Some(1), "{errors}");
    assert!(errors.contains("--data-dir"), "{errors}");
    assert!(output.is_empty(), "{output}");
}

#[test]
fn values_are_printed_once_a_second_and_at_the_end() {
    let text = timed(1_700_000_000, RMC) + &timed(1_700_000_002, DPT);
    let log = temp_log("rate", &text);
    let (status, output, errors) = run(&replaying("rate", &log), Duration::from_secs(20));
    assert!(status.success(), "{errors}");
    let printed = output
        .lines()
        .filter(|l| l.starts_with("navigation.position "))
        .count();
    // Two seconds of replay: one or two prints on the way, and the last one.
    assert!((2..=4).contains(&printed), "{printed} times:\n{output}");
    let _ = std::fs::remove_file(log);
}

#[test]
fn a_connection_that_is_down_is_said_on_the_error_output() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = closed.local_addr().expect("address");
    drop(closed);
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .args(with(
            "down",
            &[(
                "gps",
                format!(
                    "kind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {}",
                    address.port()
                ),
            )],
        ))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let errors = BufReader::new(child.stderr.take().expect("stderr"));
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Some(Ok(line)) = errors.lines().next() {
            let _ = sender.send(line);
        }
    });
    let first = receiver.recv_timeout(Duration::from_secs(10));
    let _ = child.kill();
    let _ = child.wait();
    let first = first.expect("a line on the error output");
    assert!(
        first.starts_with("gps: disconnected: OpenFailed"),
        "{first}"
    );
}

#[test]
fn the_method_of_a_fix_is_printed_as_its_word_with_source_and_age_and_no_unit() {
    let log = temp_log("method", &timed(1_700_000_000, GGA));
    let (status, output, errors) = run(&replaying("method", &log), Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    let line = last(&output, "navigation.gnss.methodQuality");
    // The whole line but the age: nothing stands between the word and the source.
    let start = "navigation.gnss.methodQuality GNSS Fix from nmea0183:trip:GPGGA age ";
    let age = line.strip_prefix(start);
    let age = age.unwrap_or_else(|| panic!("{line}"));
    let seconds = age.strip_suffix(" s").and_then(|s| s.parse::<f64>().ok());
    assert!(seconds.is_some(), "{line}");
    let _ = std::fs::remove_file(log);
}

// SPEC-0029: the crew can see that a sender writes sentences longer than the standard.
#[test]
fn a_sender_of_over_long_sentences_is_said_once_on_the_error_output() {
    let long = format!("GPTXT,01,01,01,{}", "x".repeat(80));
    let text = format!("{}{}", timed(1, &long), timed(2, &long));
    let log = temp_log("long", &text);
    let (status, _, errors) = run(&replaying("long", &log), Duration::from_secs(20));
    assert!(status.success(), "{errors}");
    let said = "trip: sends sentences longer than the standard";
    assert_eq!(errors.matches(said).count(), 1, "{errors}");
}

// SPEC-0065, criterion 7.
#[test]
fn a_gateway_log_is_printed_with_its_nmea2000_source() {
    let log = temp_log("n2k", "17:33:21.108 R 09F80123 80 74 D2 1A 00 17 5B CA\r\n");
    let bus = format!(
        "{}
format = \"ydraw\"",
        log_document(&log)
    );
    let arguments = with("bus", &[("bus", bus)]);
    let (status, output, errors) = run(&arguments, Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    let position = last(&output, "navigation.position");
    assert!(position.contains("45.0"), "{position}");
    assert!(position.contains("nmea2000:bus:35:129025"), "{position}");
}

// SPEC-0096, criterion 5: the engine reads a live binary connection, also when a datagram ends inside a
// frame.
#[test]
fn an_ngt1_connection_is_read_across_datagrams() {
    let free = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind");
    let port = free.local_addr().expect("address").port();
    drop(free);
    // A 129025 position from address 127.
    let body: [u8; 19] = [
        2, 0x01, 0xF8, 0x01, 0xFF, 0x7F, 0xAF, 0x3A, 0x0A, 0x09, 8, 0xE7, 0x15, 0xB3, 0x22, 0xC3,
        0x18, 0x59, 0x0D,
    ];
    let mut frame = vec![0x93, 19];
    frame.extend_from_slice(&body);
    frame.push(
        frame
            .iter()
            .fold(0u8, |sum, b| sum.wrapping_add(*b))
            .wrapping_neg(),
    );
    let stream = [&[0x10, 0x02][..], &frame, &[0x10, 0x03]].concat();
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .args(with(
            "binary",
            &[(
                "ngt",
                format!("kind = \"udp\"\nhost = \"127.0.0.1\"\nport = {port}\nformat = \"actisense-binary\""),
            )],
        ))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the binary starts");
    let output = BufReader::new(child.stdout.take().expect("stdout"));
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in output.lines().map_while(Result::ok) {
            if line.contains("nmea2000:ngt:127:129025") {
                let _ = sender.send(line);
                break;
            }
        }
    });
    let out = std::net::UdpSocket::bind("127.0.0.1:0").expect("bind");
    let mut found = None;
    for _ in 0..50 {
        for part in [&stream[..9], &stream[9..]] {
            out.send_to(part, ("127.0.0.1", port)).expect("send");
        }
        if let Ok(line) = receiver.recv_timeout(Duration::from_millis(200)) {
            found = Some(line);
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let line = found.expect("a position");
    assert!(line.contains("58.2"), "{line}");
}

// SPEC-0116, criteria 1 and 4: a binary log is replayed through the engine.
#[test]
fn an_actisense_binary_log_is_read() {
    // A 129025 position from address 127.
    let mut frame = vec![
        0x93, 19, 2, 0x01, 0xF8, 0x01, 0xFF, 0x7F, 0xAF, 0x3A, 0x0A, 0x09, 8, 0xE7, 0x15, 0xB3,
        0x22, 0xC3, 0x18, 0x59, 0x0D,
    ];
    frame.push(
        frame
            .iter()
            .fold(0u8, |sum, b| sum.wrapping_add(*b))
            .wrapping_neg(),
    );
    let log = std::env::temp_dir().join(format!("binary-{}-actisense.ebl", std::process::id()));
    std::fs::write(&log, [&[0x10, 0x02][..], &frame, &[0x10, 0x03]].concat()).expect("a log");
    let document = format!("{}\nformat = \"actisense-binary\"", log_document(&log));
    let arguments = with("ebl", &[("ebl", document)]);
    let (status, output, errors) = run(&arguments, Duration::from_secs(10));
    let _ = std::fs::remove_file(&log);
    assert!(status.success(), "{errors}");
    let position = last(&output, "navigation.position");
    assert!(position.contains("nmea2000:ebl:127:129025"), "{position}");
}

// --- SPEC-0066, criterion 14: AIS targets ----------------------------------------------------------

/// The payload of an AIS message made of fields: each a value and its length in bits.
fn armored(fields: &[(i64, u32)]) -> String {
    let mut bits: Vec<bool> = fields
        .iter()
        .flat_map(|&(value, length)| (0..length).rev().map(move |i| value >> i & 1 == 1))
        .collect();
    while !bits.len().is_multiple_of(6) {
        bits.push(false);
    }
    bits.chunks(6)
        .map(|six| {
            six.iter()
                .fold(0u8, |value, bit| value << 1 | u8::from(*bit))
        })
        .map(|value| char::from(value + if value < 40 { 48 } else { 56 }))
        .collect()
}

/// A type 1 at this place, making 10 knots to the east, with every other field not available.
fn position_report(mmsi: i64, latitude: f64, longitude: f64) -> String {
    let raw = |degrees: f64| (degrees * 600_000.0).round() as i64;
    armored(&[
        (1, 6),
        (0, 2),
        (mmsi, 30),
        (0, 4),
        (-128, 8),
        (100, 10),
        (0, 1),
        (raw(longitude), 28),
        (raw(latitude), 27),
        (900, 12),
        (511, 9),
        (7, 6),
        (0, 25),
    ])
}

fn ais(body: &str) -> String {
    format!("!{body}*{:02X}", checksum(body))
}

fn timed_ais(seconds: u64, payload: &str) -> String {
    let tag = format!("c:{seconds}");
    let body = format!("AIVDM,1,1,,A,{payload},0");
    format!("\\{tag}*{:02X}\\{}\r\n", checksum(&tag), ais(&body))
}

#[test]
fn an_ais_log_is_printed_with_a_line_for_each_target() {
    let text = timed_ais(1_700_000_000, &position_report(211_000_001, 53.5, 9.9))
        + &timed_ais(1_700_000_000, &position_report(211_000_002, 91.0, 181.0));
    let log = temp_log("ais", &text);
    let (status, output, errors) = run(&replaying("ais", &log), Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    let line = last(&output, "target 211000001");
    // 10 knots, 90 degrees.
    let start = "target 211000001 class A position 53.500000 9.900000 deg speed 5.1444 m/s \
                 course 1.5708 rad from nmea0183:trip:AIVDM age ";
    let age = line
        .strip_prefix(start)
        .and_then(|rest| rest.strip_suffix(" s"));
    let age = age.unwrap_or_else(|| panic!("{line}"));
    assert!(age.parse::<f64>().is_ok(), "{line}");
    let line = last(&output, "target 211000002");
    assert!(
        line.starts_with("target 211000002 class A no position"),
        "{line}"
    );
    let _ = std::fs::remove_file(log);
}

// SPEC-0072, criterion 4: a 129809 (name of a class B vessel) and a 129039 of one ship.
#[test]
fn a_gateway_log_with_ais_is_printed_with_its_target() {
    // 129809: message 24, MMSI 211000001, "TERN". 129039: MMSI 211000001 at 45 N 122 W, 5 m/s.
    let mut name = vec![0x18, 0xc1, 0x9a, 0x93, 0x0c];
    name.extend(b"TERN@@@@@@@@@@@@@@@@");
    name.extend([0xe0, 0x00]);
    let mut position = vec![0x12, 0xc1, 0x9a, 0x93, 0x0c];
    position.extend((-1_220_000_000_i32).to_le_bytes());
    position.extend(450_000_000_i32.to_le_bytes());
    position.push(30 << 2 | 1);
    position.extend(15_000_u16.to_le_bytes());
    position.extend(500_u16.to_le_bytes());
    position.extend([0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0x00, 0xff]);
    let text = fast_packet(0x11F8_0F2B_u32, &position) + &fast_packet(0x11FB_112B, &name);
    let log = temp_log("n2kais", &text);
    let bus = format!(
        "{}
format = \"ydraw\"",
        log_document(&log)
    );
    let arguments = with("busais", &[("bus", bus)]);
    let (status, output, errors) = run(&arguments, Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    let line = last(&output, "target 211000001");
    assert!(
        line.contains("class B TERN position 45.000000 -122.000000"),
        "{line}"
    );
    assert!(line.contains("nmea2000:bus:43:129039"), "{line}");
    let _ = std::fs::remove_file(log);
}

/// The Yacht Devices lines of one fast packet.
fn fast_packet(id: u32, data: &[u8]) -> String {
    let mut frames = vec![[0xff_u8; 8]];
    frames[0][0] = 0;
    frames[0][1] = data.len() as u8;
    let (first, rest) = data.split_at(data.len().min(6));
    frames[0][2..2 + first.len()].copy_from_slice(first);
    for (number, chunk) in rest.chunks(7).enumerate() {
        let mut frame = [0xff_u8; 8];
        frame[0] = number as u8 + 1;
        frame[1..1 + chunk.len()].copy_from_slice(chunk);
        frames.push(frame);
    }
    frames
        .iter()
        .map(|frame| {
            let bytes: Vec<String> = frame.iter().map(|b| format!("{b:02X}")).collect();
            format!("17:33:21.108 R {id:08X} {}\r\n", bytes.join(" "))
        })
        .collect()
}

// SPEC-0087, criterion 7: the same frames as a `candump` log give the same values.
#[test]
fn a_candump_log_gives_what_the_same_yacht_devices_lines_give() {
    // A position in one frame and, in several, an AIS position of another ship.
    let mut report = vec![0x12, 0xc1, 0x9a, 0x93, 0x0c];
    report.extend((-1_220_000_000_i32).to_le_bytes());
    report.extend(450_000_000_i32.to_le_bytes());
    report.push(30 << 2 | 1);
    report.extend(15_000_u16.to_le_bytes());
    report.extend(500_u16.to_le_bytes());
    report.extend([0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0x00, 0xff]);
    let ydraw = format!(
        "17:33:21.108 R 09F80123 80 74 D2 1A 00 17 5B CA\r\n{}",
        fast_packet(0x11F8_0F2B_u32, &report)
    );
    let candump: String = ydraw
        .lines()
        .map(|line| {
            let mut words = line.split(' ').skip(2);
            let id = words.next().expect("an identifier");
            let data: String = words.collect();
            format!("(1676903040.000000) can0 {id}#{data}\n")
        })
        .collect();

    let printed = |name: &str, format: &str, text: &str| {
        let log = temp_log(name, text);
        let bus = format!("{}\nformat = \"{format}\"", log_document(&log));
        let arguments = with(name, &[("bus", bus)]);
        let (status, output, errors) = run(&arguments, Duration::from_secs(10));
        assert!(status.success(), "{errors}");
        let _ = std::fs::remove_file(log);
        // Without the age, which is the time of the run.
        ["navigation.position", "target 211000001"].map(|path| {
            let line = last(&output, path);
            line.split(" age ").next().unwrap_or(line).to_owned()
        })
    };
    let from_candump = printed("candump", "candump", &candump);
    assert!(from_candump[0].contains("45.0"), "{from_candump:?}");
    assert!(
        from_candump[0].contains("nmea2000:bus:35:129025"),
        "{from_candump:?}"
    );
    assert_eq!(from_candump, printed("ydrawsame", "ydraw", &ydraw));
}

// SPEC-0076, criterion 7.
#[test]
fn the_target_with_the_saved_mmsi_is_printed_as_the_own_vessel() {
    let text = timed_ais(1_700_000_000, &position_report(211_000_001, 53.5, 9.9));
    let log = temp_log("ownmmsi", &text);
    let arguments = replaying("ownfile", &log);
    std::fs::write(
        PathBuf::from(&arguments[1]).join("vessel.toml"),
        "schema = 1\nmmsi = \"211000001\"\n",
    )
    .expect("file");
    let (status, output, errors) = run(&arguments, Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    let line = last(&output, "target 211000001");
    assert!(line.contains("(own vessel)"), "{line}");
    let _ = std::fs::remove_file(log);
}

// SPEC-0076, criterion 8: a setting is given in the files only.
#[test]
fn a_setting_on_the_command_line_is_refused() {
    let log = temp_log("set", &timed(1_700_000_000, RMC));
    let mut arguments = replaying("set", &log);
    arguments.extend(["--set".to_owned(), "vessel.mmsi=211000001".to_owned()]);
    let (status, output, errors) = run(&arguments, Duration::from_secs(10));
    assert_eq!(status.code(), Some(1), "{errors}");
    assert!(errors.contains("not an argument: --set"), "{errors}");
    assert!(output.is_empty(), "{output}");
    let _ = std::fs::remove_file(log);
}

// SPEC-0069, criterion 14.
#[test]
fn a_received_course_is_printed_with_its_sender() {
    let rmb = "GPRMB,A,0.30,R,WPT0,WPT1,4807.04,N,12217.34,W,2.5,075.0,3.2,V,A";
    let log = temp_log("course", &timed(1_700_000_000, rmb));
    let (status, output, errors) = run(&replaying("course", &log), Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    let line = last(&output, "received course");
    let start = "received course from nmea0183:trip:GP to WPT1 at 48.117333 -122.289000 deg";
    assert!(line.starts_with(start), "{line}");
    let _ = std::fs::remove_file(log);
}

// SPEC-0075, criterion 8.
#[test]
fn an_assigned_transducer_is_printed() {
    let text = timed(1, "IIXDR,C,4,C,T,U,12.5,V,BATT");
    let log = temp_log("xdr", &text);
    let eng = format!(
        "{}\n[[transducer]]\ntype = \"C\"\nname = \"T\"\npath = \"environment.inside.refrigerator.temperature\"\n\
         [[transducer]]\ntype = \"U\"\nname = \"BATT\"\npath = \"electrical.batteries.house.voltage\"",
        log_document(&log)
    );
    let arguments = with("xdr", &[("eng", eng)]);
    let (status, output, errors) = run(&arguments, Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    let fridge = last(&output, "environment.inside.refrigerator.temperature");
    assert!(
        fridge.contains(" 277.1500 K from nmea0183:eng:IIXDR "),
        "{fridge}"
    );
    let battery = last(&output, "electrical.batteries.house.voltage");
    assert!(
        battery.contains(" 12.5000 V from nmea0183:eng:IIXDR "),
        "{battery}"
    );
}

// SPEC-0076, criterion 8.
#[test]
fn the_data_directory_is_given_once_and_with_its_path() {
    let directory = data("once", &[]).display().to_string();
    for (arguments, said) in [
        (vec!["--data-dir"], "--data-dir needs a directory"),
        (
            vec!["--data-dir", &directory, "--data-dir", &directory],
            "not an argument: --data-dir",
        ),
    ] {
        let arguments: Vec<String> = arguments.into_iter().map(str::to_owned).collect();
        let (status, output, errors) = run(&arguments, Duration::from_secs(10));
        assert_eq!(status.code(), Some(1), "{errors}");
        assert!(errors.contains(said), "{errors}");
        assert!(output.is_empty(), "{output}");
    }
}

/// The lines that a running binary writes to one of its outputs.
fn lines(pipe: impl Read + Send + 'static) -> Receiver<String> {
    let (sender, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            let _ = sender.send(line);
        }
    });
    lines
}

/// Writes a position to each of these until a line that holds `wanted` is printed.
fn until(peers: &mut [&mut TcpStream], printed: &Receiver<String>, wanted: &str) -> String {
    let line = format!("${RMC}*{:02X}\r\n", checksum(RMC));
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        for peer in peers.iter_mut() {
            peer.write_all(line.as_bytes()).expect("written");
        }
        while let Ok(said) = printed.try_recv() {
            if said.contains(wanted) {
                return said;
            }
        }
        assert!(Instant::now() < deadline, "not printed: {wanted}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

// SPEC-0104, criteria 8 and 9.
#[test]
fn an_alert_is_printed_and_acknowledged_by_a_typed_command() {
    for typed in [true, false] {
        let listeners = [(); 2].map(|()| TcpListener::bind("127.0.0.1:0").expect("bind"));
        let documents: Vec<(&str, String)> = ["a", "b"]
            .into_iter()
            .zip(&listeners)
            .map(|(id, listener)| {
                let port = listener.local_addr().expect("address").port();
                let body = format!("kind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {port}");
                (id, body)
            })
            .collect();
        let name = if typed { "typed" } else { "closed" };
        let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
            .args(with(name, &documents))
            .arg("--interactive")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the binary starts");
        let [mut a, mut b] = listeners.map(|l| l.accept().expect("a connection").0);
        let printed = lines(child.stdout.take().expect("stdout"));
        let errors = lines(child.stderr.take().expect("stderr"));
        let mut input = child.stdin.take().expect("stdin");
        if !typed {
            drop(input);
            until(&mut [&mut a, &mut b], &printed, "from nmea0183:a:GPRMC");
            until(
                &mut [&mut b],
                &printed,
                "alert 1 raised: caution source.replaced",
            );
            // It goes on printing with its input closed.
            until(&mut [&mut b], &printed, "navigation.position");
            until(&mut [&mut b], &printed, "navigation.position");
        } else {
            until(&mut [&mut a, &mut b], &printed, "from nmea0183:a:GPRMC");
            until(
                &mut [&mut b],
                &printed,
                "alert 1: caution source.replaced source nmea0183:a:GPRMC, active",
            );
            writeln!(input, "ack 999").expect("typed");
            until(&mut [&mut b], &errors, "ack 999: no such alert");
            writeln!(input, "hello").expect("typed");
            until(&mut [&mut b], &errors, "the commands are ack N, silence N");
            writeln!(input, "silence 1").expect("typed");
            until(&mut [&mut b], &printed, "active, silenced by cli");
            writeln!(input, "ack 1").expect("typed");
            until(&mut [&mut b], &printed, "active, acknowledged by cli");
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

// SPEC-0104: without the option the tool leaves its input alone, so that it can run in the
// background of a terminal.
#[test]
fn without_the_option_nothing_typed_is_read() {
    let text = timed(1_700_000_000, RMC) + &timed(1_700_000_002, RMC);
    let log = temp_log("untyped", &text);
    let mut arguments = replaying("untyped", &log);
    arguments.push("--interactive".to_owned());
    for (arguments, answered) in [(&arguments[..2], false), (&arguments[..], true)] {
        // At the speed of the recording, so that it runs long enough to look at its input.
        let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the binary starts");
        let errors = lines(child.stderr.take().expect("stderr"));
        let _printed = lines(child.stdout.take().expect("stdout"));
        let mut input = child.stdin.take().expect("stdin");
        let _ = writeln!(input, "hello");
        let status = wait_within(&mut child, Duration::from_secs(10));
        assert!(status.success());
        let said: Vec<String> = errors.iter().collect();
        assert_eq!(
            said.iter().any(|line| line.contains("not a command")),
            answered,
            "{said:?}"
        );
    }
    let _ = std::fs::remove_file(log);
}

// SPEC-0106, criterion 14.
#[test]
fn the_anchor_watch_is_set_printed_and_stopped_by_typed_commands() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    let body = format!("kind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {port}");
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .args(with("anchor", &[("gps", body)]))
        .arg("--interactive")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let mut peer = listener.accept().expect("a connection").0;
    let printed = lines(child.stdout.take().expect("stdout"));
    let errors = lines(child.stderr.take().expect("stderr"));
    let mut input = child.stdin.take().expect("stdin");
    until(&mut [&mut peer], &printed, "navigation.position");
    writeln!(input, "anchor 40").expect("typed");
    until(&mut [&mut peer], &errors, "the anchor is at the antenna");
    until(&mut [&mut peer], &printed, "radius 40 m, distance 0 m");
    writeln!(input, "anchor off").expect("typed");
    writeln!(input, "anchor off").expect("typed");
    until(&mut [&mut peer], &errors, "there is no anchor watch");
    let _ = child.kill();
    let _ = child.wait();
}

// SPEC-0114, criterion 11.
#[test]
fn the_man_overboard_button_and_end_are_typed_commands() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    let body = format!("kind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {port}");
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .args(with("mob", &[("gps", body)]))
        .arg("--interactive")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let mut peer = listener.accept().expect("a connection").0;
    let printed = lines(child.stdout.take().expect("stdout"));
    let errors = lines(child.stderr.take().expect("stderr"));
    let mut input = child.stdin.take().expect("stdin");
    until(&mut [&mut peer], &printed, "navigation.position");
    writeln!(input, "mob").expect("typed");
    until(&mut [&mut peer], &printed, "mob");
    writeln!(input, "end 1").expect("typed");
    writeln!(input, "end 1").expect("typed");
    until(&mut [&mut peer], &errors, "it has ended");
    let _ = child.kill();
    let _ = child.wait();
}

// SPEC-0109, criterion 11: the tool prints the call with its alert.
#[test]
fn a_replayed_distress_call_is_printed_with_its_alert() {
    let lines = [
        "CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,E",
        "CDDSE,1,1,A,3380400790,00,45894494",
        "CDDSC,12,3380400790,12,06,00,1423108312,2021,3380400790,,S,",
    ];
    let text: String = lines
        .iter()
        .zip(0..)
        .map(|(body, n)| timed(1_700_000_000 + n, body))
        .collect();
    let log = temp_log("dsc", &text);
    let (status, output, errors) = run(&replaying("dsc", &log), Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    let alert = last(&output, "dsc.distress");
    for word in [
        "emergency",
        "338040079",
        "disabled and adrift",
        "cancelled",
        "expansion added",
        "ended",
    ] {
        assert!(alert.contains(word), "{word}");
    }
    let _ = std::fs::remove_file(log);
}

// SPEC-0109, criterion 15: the tool says that a position is not in WGS 84.
#[test]
fn a_distress_call_in_another_datum_is_printed_with_the_datum() {
    let text: String = [
        "CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,E",
        "CDDSE,1,1,A,3380400790,00,45894494,01,020901",
    ]
    .iter()
    .zip(0..)
    .map(|(body, n)| timed(1_700_000_000 + n, body))
    .collect();
    let log = temp_log("dsc-datum", &text);
    let (status, output, errors) = run(&replaying("dsc-datum", &log), Duration::from_secs(10));
    assert!(status.success(), "{errors}");
    let alert = last(&output, "dsc.distress");
    assert!(alert.contains("datum WGS 72, not WGS 84"), "{alert}");
    let _ = std::fs::remove_file(log);
}

/// The arguments of an engine whose Signal K settings are these lines.
fn signal_k_with(name: &str, settings: &str) -> Vec<String> {
    let arguments = with(name, &[]);
    let directory = std::path::Path::new(&arguments[1]);
    std::fs::write(
        directory.join("signalk.toml"),
        format!("schema = 1\n{settings}\n"),
    )
    .expect("the settings");
    arguments
}

/// The engine with these arguments, and the lines it says until one starts with `until`.
fn say_until(arguments: &[String], until: &str) -> (Child, Vec<String>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .args(arguments)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the binary");
    let errors = BufReader::new(child.stderr.take().expect("stderr"));
    let mut said = Vec::new();
    for line in errors.lines().map_while(Result::ok) {
        let last = line.contains(until);
        said.push(line);
        if last {
            break;
        }
    }
    (child, said)
}

/// SPEC-0165, criteria 1 and 5: the settings of the data directory start the server.
#[test]
fn signal_k_is_served_when_the_settings_ask_for_it() {
    let arguments = signal_k_with("signalk", "address = \"127.0.0.1:0\"\ncourse = true");
    let (mut child, said) = say_until(&arguments, "Signal K on http://");
    let address = said
        .last()
        .and_then(|line| line.strip_prefix("Signal K on http://"))
        .and_then(|rest| rest.strip_suffix("/signalk"))
        .expect("says where it serves");
    let mut stream = TcpStream::connect(address).expect("connected");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a timeout");
    write!(stream, "GET /signalk HTTP/1.1\r\nHost: {address}\r\n\r\n").expect("sent");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("an answer");
    let _ = child.kill();
    let _ = child.wait();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.contains("signalk-ws"), "{answer}");
}

/// SPEC-0165, criterion 8: nothing of a log that is played into the engine is served.
#[test]
fn signal_k_serves_nothing_of_a_replayed_log() {
    let text: String = (0..60)
        .map(|second| timed(1_700_000_000 + second, RMC))
        .collect();
    let log = temp_log("signalk-replay", &text);
    let directory = data("signalk-replay", &[("trip", log_document(&log))]);
    std::fs::write(
        directory.join("signalk.toml"),
        "schema = 1\naddress = \"127.0.0.1:0\"\nrelay = [\"position\", \"cog-sog\"]\n",
    )
    .expect("the settings");
    let mut child = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(&directory)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the binary");
    let errors = BufReader::new(child.stderr.take().expect("stderr"));
    let address = errors
        .lines()
        .map_while(Result::ok)
        .find_map(|line| {
            let rest = line.strip_prefix("Signal K on http://")?;
            Some(rest.strip_suffix("/signalk")?.to_owned())
        })
        .expect("says where it serves");
    // A position that is printed is in the store.
    // The pipe stays open until the answer is read: the engine ends once it cannot print.
    let mut output = BufReader::new(child.stdout.take().expect("stdout")).lines();
    let read = output
        .by_ref()
        .map_while(Result::ok)
        .any(|line| line.contains("navigation.position"));
    let mut stream = TcpStream::connect(&address).expect("connected");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a timeout");
    write!(
        stream,
        "GET /signalk/v1/api/vessels/self HTTP/1.1\r\nHost: {address}\r\n\r\n"
    )
    .expect("sent");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("an answer");
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(log);
    assert!(read, "the log was not read");
    assert!(!answer.contains("latitude"), "{answer}");
    assert!(!answer.contains("speedOverGround"), "{answer}");
}

/// SPEC-0165, criterion 2: a port that cannot be opened is said, and the app goes on.
#[test]
fn a_signal_k_port_that_is_taken_does_not_stop_the_app() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = taken.local_addr().expect("an address");
    let arguments = signal_k_with("signalk-taken", &format!("address = \"{address}\""));
    let (mut child, said) = say_until(&arguments, "signalk.address");
    std::thread::sleep(Duration::from_millis(500));
    let running = child.try_wait().expect("wait").is_none();
    let _ = child.kill();
    let _ = child.wait();
    assert!(
        said.iter().any(|line| line.contains("signalk.address")),
        "{said:?}"
    );
    assert!(running, "{said:?}");
}

/// SPEC-0165, criteria 1 and 2: the command line says nothing about it.
#[test]
fn signal_k_has_no_command_line_option() {
    let mut arguments = with("signalk-argument", &[]);
    arguments.extend(["--signalk".to_owned(), "127.0.0.1:0".to_owned()]);
    let (status, _, errors) = run(&arguments, Duration::from_secs(20));
    assert!(!status.success());
    assert!(!errors.contains("Signal K on"), "{errors}");
}

/// SPEC-0166: the tracks of the library are listed, exported and deleted.
#[test]
fn tracks_are_listed_and_exported() {
    let arguments = with("tracks", &[]);
    let with_command = |command: &[&str]| {
        let mut all = arguments.clone();
        all.extend(command.iter().map(|word| (*word).to_owned()));
        run(&all, Duration::from_secs(20))
    };
    let mut library = engine::library(std::path::Path::new(&arguments[1])).expect("a library");
    let point = engine_api::LoggedPoint {
        position: engine_api::Position::from_degrees(48.0, -4.0).expect("a position"),
        time: Some(1_798_329_600_000),
    };
    let track = engine_api::Track {
        name: "Home".to_owned(),
        segments: vec![vec![point]],
    };
    engine_api::LibraryChange::add_track(&mut library, &track).expect("saved");
    let (status, listed, _) = with_command(&["tracks"]);
    assert!(status.success());
    assert!(
        listed
            .trim_end()
            .ends_with("1 point 2026-12-27T00:00:00.000Z Home"),
        "{listed}"
    );
    let id = listed.split(' ').next().expect("an id").to_owned();
    let (status, gpx, _) = with_command(&["export", &id]);
    assert!(status.success() && gpx.contains("<trkpt"), "{gpx}");
    assert!(with_command(&["delete", &id]).0.success());
    assert_eq!(with_command(&["tracks"]).1, "");
}

// SPEC-0238, criterion 9: the command replays a log, whatever the boat's connections are.
#[test]
fn the_replay_command_prints_what_the_log_says() {
    let log = temp_log(
        "replayed",
        &timed(
            1,
            "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W",
        ),
    );
    let mut arguments = with("replay-command", &[]);
    arguments.extend(["replay".to_owned(), log.display().to_string()]);
    let (status, out, err) = run(&arguments, Duration::from_secs(30));
    assert!(status.success(), "{err}");
    assert!(out.contains("navigation.position"), "{out}");
}

// SPEC-0238, criteria 6 and 9.
#[test]
fn the_replay_command_takes_a_speed_and_nothing_else() {
    let log = temp_log("speed", &timed(1, RMC));
    let replay = |name: &str, options: &[&str]| {
        let mut arguments = with(name, &[]);
        arguments.extend(["replay".to_owned(), log.display().to_string()]);
        arguments.extend(options.iter().map(|&option| option.to_owned()));
        run(&arguments, Duration::from_secs(30))
    };
    let (status, _, errors) = replay("replay-faster", &["--speed", "10"]);
    assert!(status.success(), "{errors}");
    let (status, _, errors) = replay("replay-unknown", &["--pace", "10"]);
    assert!(!status.success());
    assert!(errors.contains("--speed"), "{errors}");
}
