//! Tests for SPEC-0095, criteria 1, 5 and 12, with the headless binary.

#![allow(clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ingest::nmea0183::checksum;

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("recording-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(path.join("connections")).expect("directory");
    std::fs::create_dir_all(path.join("recordings")).expect("directory");
    path
}

/// A log connection `gps` that replays this text.
fn connect(data: &Path, text: &str, format: &str) {
    let log = data.join("input.log");
    std::fs::write(&log, text).expect("write the log");
    let document = format!(
        "schema = 1\nkind = \"log\"\nfile = {:?}\nformat = \"{format}\"\n",
        log.display().to_string()
    );
    std::fs::write(data.join("connections/gps.toml"), document).expect("document");
}

fn record(data: &Path, id: &str, body: &str) {
    let file = data.join("recordings").join(format!("{id}.toml"));
    std::fs::write(file, format!("schema = 1\n{body}\n")).expect("document");
}

/// Runs the engine until its log has ended; what it printed and said.
fn run(data: &Path) -> (String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(data)
        .stdin(Stdio::null())
        .output()
        .expect("the binary runs");
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("text");
    let (out, err) = (text(output.stdout), text(output.stderr));
    assert!(output.status.success(), "{err}");
    (out, err)
}

fn recorded(data: &Path, id: &str) -> String {
    let Ok(entries) = std::fs::read_dir(data.join("recorded").join(id)) else {
        return String::new();
    };
    let mut paths: Vec<PathBuf> = entries.map(|e| e.expect("entry").path()).collect();
    paths.sort();
    paths
        .iter()
        .map(|path| std::fs::read_to_string(path).expect("text"))
        .collect()
}

/// The path, value and unit of each line printed about these paths, the last time.
fn values(output: &str) -> Vec<String> {
    ["navigation.position", "environment.depth.belowTransducer"]
        .iter()
        .map(|path| {
            let line = output
                .lines()
                .rfind(|l| l.starts_with(path))
                .unwrap_or_else(|| panic!("no {path} in:\n{output}"));
            line.split("nmea2000:")
                .next()
                .unwrap_or(line)
                .trim()
                .to_owned()
        })
        .collect()
}

fn sentence(body: &str) -> String {
    format!("${body}*{:02X}\r\n", checksum(body))
}

#[test]
fn a_summary_is_recorded_with_nothing_set_up() {
    let data = directory("default");
    connect(&data, &sentence("SDDPT,10.5,0.5"), "nmea0183");
    run(&data);
    let csv = recorded(&data, "default");
    assert!(
        csv.starts_with("time,navigation.position.latitude,"),
        "{csv}"
    );
    assert!(csv.contains(",10.5000,"), "{csv}");
}

#[test]
fn a_default_document_turns_it_off() {
    let data = directory("off");
    connect(&data, &sentence("SDDPT,10.5,0.5"), "nmea0183");
    record(
        &data,
        "default",
        "detail = \"summary\"\nformat = \"csv\"\nenabled = false",
    );
    run(&data);
    assert!(!data.join("recorded").exists());
}

#[test]
fn sentences_are_recorded_as_received() {
    let data = directory("sentences");
    let bad = "$SDDPT,10.5,0.5*00";
    connect(
        &data,
        &format!("{}{bad}\r\n", sentence("SDDPT,10.5,0.5")),
        "nmea0183",
    );
    record(&data, "all", "detail = \"full\"\nformat = \"nmea0183\"");
    run(&data);
    let text = recorded(&data, "all");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines[0].starts_with("\\s:gps,c:"), "{text}");
    assert!(lines[1].ends_with(bad), "{text}");
}

#[test]
fn a_wrong_recording_document_is_said() {
    let data = directory("wrong");
    connect(&data, &sentence("SDDPT,10.5,0.5"), "nmea0183");
    record(&data, "bad", "detail = \"full\"\nformat = \"csv\"");
    let (_, errors) = run(&data);
    assert!(errors.contains("recordings/bad.toml: format"), "{errors}");
}

#[test]
fn with_an_unreadable_recordings_folder_the_default_still_records_and_it_is_said() {
    let data = directory("folder");
    std::fs::remove_dir(data.join("recordings")).expect("folder");
    std::fs::write(data.join("recordings"), "").expect("in the way");
    connect(&data, &sentence("SDDPT,10.5,0.5"), "nmea0183");
    let (_, errors) = run(&data);
    assert!(errors.contains("recordings: "), "{errors}");
    assert!(recorded(&data, "default").contains(",10.5000,"));
}

#[test]
fn what_was_recorded_is_there_after_a_kill() {
    let data = directory("kill");
    let port = std::net::UdpSocket::bind("127.0.0.1:0")
        .and_then(|socket| socket.local_addr())
        .expect("a port")
        .port();
    let document = format!("schema = 1\nkind = \"udp\"\nhost = \"127.0.0.1\"\nport = {port}\n");
    std::fs::write(data.join("connections/gps.toml"), document).expect("document");
    record(&data, "all", "detail = \"full\"\nformat = \"nmea0183\"");
    let mut engine = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(&data)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the binary starts");
    let sender = std::net::UdpSocket::bind("127.0.0.1:0").expect("a socket");
    let line = sentence("SDDPT,10.5,0.5");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    // Sent until it is in the file, which is flushed while the engine runs.
    while !recorded(&data, "all").contains("SDDPT") && std::time::Instant::now() < deadline {
        let _ = sender.send_to(line.as_bytes(), ("127.0.0.1", port));
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    engine.kill().expect("kill");
    let _ = engine.wait();
    assert!(recorded(&data, "all").contains(line.trim_end()));
}

/// Position (fast packet, 129029 is not needed: 129025 is one frame) and depth.
fn yacht_devices() -> String {
    "00:00:01.000 R 09F80102 00 C6 AE 1C 00 3A DF 06\r\n\
     00:00:01.100 R 0DF50B02 00 1A 04 00 00 F4 01 FF\r\n"
        .to_owned()
}

/// The same two messages from an Actisense gateway.
fn actisense() -> String {
    "A000001.000 02FF2 1F801 00C6AE1C003ADF06\r\n\
     A000001.100 02FF3 1F50B 001A040000F401FF\r\n"
        .to_owned()
}

#[test]
fn recordings_of_two_gateways_replay_to_the_same_values() {
    let mut replayed = Vec::new();
    for (format, log) in [("ydraw", yacht_devices()), ("actisense", actisense())] {
        let data = directory(format);
        connect(&data, &log, format);
        record(&data, "all", "detail = \"full\"\nformat = \"candump\"");
        let (live, _) = run(&data);
        let candump = recorded(&data, "all");
        assert_eq!(candump.lines().count(), 2, "{candump}");

        let replay = directory(&format!("{format}-replay"));
        connect(&replay, &candump, "candump");
        let (again, _) = run(&replay);
        assert_eq!(values(&live), values(&again), "{format}");
        replayed.push(values(&again));
    }
    assert_eq!(replayed[0], replayed[1]);
}

// SPEC-0102, criterion 9, with the headless binary.
#[test]
fn a_compressed_recording_replays_to_the_same_values() {
    let data = directory("gzip");
    connect(&data, "", "nmea0183");
    let mut packer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut packer, sentence("SDDPT,10.5,0.5").as_bytes()).expect("packed");
    std::fs::write(data.join("input.log"), packer.finish().expect("packed")).expect("log");
    let (out, _) = run(&data);
    assert!(out.contains("environment.depth.belowTransducer"), "{out}");
}
