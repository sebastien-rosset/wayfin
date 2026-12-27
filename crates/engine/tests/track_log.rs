//! SPEC-0166, criteria 1, 2 and 5: an engine on a live connection saves where it has been.

#![allow(clippy::expect_used, clippy::panic)]

use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use engine_api::LibraryRead;

const RMC: &str = "$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";

fn sentence() -> String {
    let sum = RMC.bytes().skip(1).fold(0, |sum, byte| sum ^ byte);
    format!("{RMC}*{sum:02X}\r\n")
}

/// A data directory with a connection to `port` and these lines of `track.toml`.
fn data(name: &str, port: u16, settings: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("logged-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("connections")).expect("a directory");
    let connection = format!(
        "schema = 1\nkind = \"tcp\"\nformat = \"nmea0183\"\nhost = \"127.0.0.1\"\nport = {port}\n"
    );
    std::fs::write(directory.join("connections/gps.toml"), connection).expect("a connection");
    if !settings.is_empty() {
        let text = format!("schema = 1\n{settings}\n");
        std::fs::write(directory.join("track.toml"), text).expect("the settings");
    }
    directory
}

/// How many points the current track has after an engine heard a position for this long.
fn points_after(name: &str, settings: &str, long: Duration) -> (PathBuf, u64) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let directory = data(name, port, settings);
    let engine = engine::start(&directory).expect("an engine");
    let (mut stream, _) = listener.accept().expect("the engine connects");
    let until = Instant::now() + long;
    while Instant::now() < until {
        stream.write_all(sentence().as_bytes()).expect("sent");
        std::thread::sleep(Duration::from_millis(200));
    }
    drop(engine);
    let library = engine::library(&directory).expect("a library");
    let tracks = library.tracks().expect("tracks");
    let points = tracks.iter().map(|track| track.points).sum();
    (directory, points)
}

#[test]
fn a_point_is_saved_at_the_interval_of_the_settings() {
    let (directory, points) = points_after("one", "interval = 1", Duration::from_millis(2600));
    assert!((2..=4).contains(&points), "{points}");
    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn without_a_setting_the_interval_is_thirty_seconds() {
    let (directory, points) = points_after("thirty", "", Duration::from_millis(2600));
    assert_eq!(points, 1);
    let _ = std::fs::remove_dir_all(directory);
}
