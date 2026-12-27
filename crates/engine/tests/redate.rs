//! SPEC-0156 criteria 1 and 2, through `engine` and `engine-api` alone: a computer whose clock is far
//! from the date records, hears the satellites, and what it recorded before reads back with the
//! right time.

#![allow(clippy::expect_used)]

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("redate-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("connections")).expect("directory");
    std::fs::create_dir_all(directory.join("recordings")).expect("directory");
    directory
}

fn sentence(body: &str) -> String {
    let sum = body.bytes().fold(0u8, |sum, byte| sum ^ byte);
    format!("${body}*{sum:02X}\r\n")
}

/// 2100-06-01, far from the computer's clock.
fn zda(second: u32) -> String {
    sentence(&format!("GPZDA,1200{second:02}.00,01,06,2100,00,00"))
}

fn wait<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < deadline, "not in time: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn accept(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).expect("nonblocking");
    let stream = wait("a connection", || listener.accept().ok()).0;
    stream.set_nonblocking(false).expect("blocking");
    stream
}

/// The names and texts of the files of a recording.
fn recorded(data: &Path, id: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = std::fs::read_dir(data.join("recorded").join(id))
        .into_iter()
        .flatten()
        .filter_map(|file| {
            let file = file.ok()?;
            let name = file.file_name().to_string_lossy().into_owned();
            Some((name, std::fs::read_to_string(file.path()).ok()?))
        })
        .collect();
    found.sort();
    found
}

#[test]
fn what_was_recorded_with_a_wrong_clock_reads_back_with_the_right_time() {
    let data = data("wrong");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    std::fs::write(
        data.join("connections/gps.toml"),
        format!("schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {port}\n"),
    )
    .expect("document");
    std::fs::write(
        data.join("recordings/all.toml"),
        "schema = 1\nformat = \"nmea0183\"\ncompress = false\n",
    )
    .expect("document");
    let engine = engine::start(&data).expect("it starts");
    let mut stream = accept(&listener);

    // A position, which says no date.
    let position = sentence("GPGGA,120000.00,4807.038,N,01131.000,E,1,08,0.9,0.0,M,0.0,M,,");
    wait("a line", || {
        stream.write_all(position.as_bytes()).expect("written");
        std::thread::sleep(Duration::from_millis(100));
        recorded(&data, "all")
            .iter()
            .any(|(_, text)| text.contains("GPGGA"))
            .then_some(())
    });

    stream.write_all(zda(0).as_bytes()).expect("written");
    std::thread::sleep(Duration::from_secs(1));
    stream.write_all(zda(1).as_bytes()).expect("written");

    wait("every file is dated 2100", || {
        let files = recorded(&data, "all");
        (!files.is_empty() && files.iter().all(|(name, _)| name.starts_with("21000601T")))
            .then_some(())
    });
    wait("every line is dated 2100", || {
        // 2100-06-01T12:00:00Z is 4115534400 s after 1970.
        recorded(&data, "all")
            .iter()
            .flat_map(|(_, text)| text.lines().map(str::to_owned).collect::<Vec<_>>())
            .all(|line| line.starts_with("\\s:gps,c:41155"))
            .then_some(())
    });
    drop(engine);
}
