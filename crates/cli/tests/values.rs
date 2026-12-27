//! SPEC-0167: the `values` and `export` commands of the headless binary.

#![allow(clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use engine_api::{LibraryChange, LibraryRead, LoggedPoint, Position, Track};

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("cli-values-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(path.join("connections")).expect("directory");
    path
}

fn run(data: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(data)
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .expect("the binary runs")
}

fn out(data: &Path, arguments: &[&str]) -> String {
    let output = run(data, arguments);
    assert!(
        output.status.success(),
        "{arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("text")
}

fn refused(data: &Path, arguments: &[&str]) -> String {
    let output = run(data, arguments);
    assert!(!output.status.success(), "{arguments:?}");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_part_of_a_track_is_exported_as_gpx() {
    let data = directory("gpx");
    let mut library = engine::library(&data).expect("a library");
    let point = |time| LoggedPoint {
        position: Position::from_degrees(48.0, -4.0).expect("a position"),
        time: Some(time),
    };
    // 2026-12-24T00:00:00Z and the days around it.
    let day = 86_400_000;
    let midnight = 1_798_070_400_000;
    let track = Track {
        name: "Home".to_owned(),
        segments: vec![vec![
            point(midnight - 1000),
            point(midnight),
            point(midnight + day - 1),
            point(midnight + day),
        ]],
    };
    library.add_track(&track).expect("saved");
    let id = library.tracks().expect("tracks")[0].id.to_string();
    assert_eq!(out(&data, &["export", &id]).matches("<trkpt ").count(), 4);
    let part = ["export", "--from", "2026-12-24", "--to", "2026-12-24", &id];
    assert_eq!(out(&data, &part).matches("<trkpt ").count(), 2);
    let why = refused(&data, &["export", "--deltas", &id]);
    assert!(why.contains("did not make"), "{why}");
}

#[test]
fn nothing_kept_and_wrong_arguments_are_said() {
    let data = directory("none");
    assert_eq!(out(&data, &["values"]), "");
    assert!(refused(&data, &["export", "--deltas"]).contains("nothing to export"));
    assert!(refused(&data, &["export", "--vtk"]).contains("wrong arguments"));
    // One form at most.
    for forms in [["--deltas", "--vtk"], ["--vtk", "--deltas"]] {
        let [first, second] = forms;
        assert!(refused(&data, &["export", first, second]).contains("wrong arguments"));
    }
    assert!(refused(&data, &["values", "--from", "noon"]).contains("wrong arguments"));
    assert!(refused(&data, &["track"]).contains("not an argument"));
    assert!(!data.join("values.db").exists(), "a read makes no file");
}

#[test]
fn what_a_running_engine_keeps_is_printed_and_exported() {
    let data = directory("live");
    std::fs::write(data.join("track.toml"), "schema = 1\ninterval = 1\n").expect("settings");
    let port = std::net::UdpSocket::bind("127.0.0.1:0")
        .and_then(|socket| socket.local_addr())
        .expect("a port")
        .port();
    std::fs::write(
        data.join("connections/gps.toml"),
        format!("schema = 1\nkind = \"udp\"\nhost = \"127.0.0.1\"\nport = {port}\n"),
    )
    .expect("document");
    let mut engine = Command::new(env!("CARGO_BIN_EXE_engine"))
        .arg("--data-dir")
        .arg(&data)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the binary starts");
    let sender = std::net::UdpSocket::bind("127.0.0.1:0").expect("a socket");
    let body = "SDDPT,10.5,0.5";
    let line = format!("${body}*{:02X}\r\n", ingest::nmea0183::checksum(body));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let depth = "environment.depth.belowTransducer";
    let mut printed = String::new();
    while !printed.contains(depth) && std::time::Instant::now() < deadline {
        let _ = sender.send_to(line.as_bytes(), ("127.0.0.1", port));
        std::thread::sleep(std::time::Duration::from_millis(100));
        printed = out(&data, &["values", depth]);
    }
    let deltas = out(&data, &["export", "--deltas"]);
    engine.kill().expect("kill");
    let _ = engine.wait();
    assert!(printed.contains(" 10.5"), "{printed}");
    assert!(printed.lines().all(|l| l.contains(depth)), "{printed}");
    assert!(deltas.contains(r#""context":"vessels.self""#), "{deltas}");
    // Criterion 6: what was written reads back after a kill.
    assert!(out(&data, &["values"]).contains(depth));
}
