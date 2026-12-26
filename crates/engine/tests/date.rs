//! SPEC-0153 criteria 8, 10 and 11, through `engine` and `engine-api` alone.

#![allow(clippy::expect_used)]

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use engine_api::{DateSource, Engine, Freshness, Key};

/// 2100-06-01T12:00:00Z, later than any build and far from the computer's clock.
const THEN: i64 = 4_115_534_400_000;

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("date-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("connections")).expect("directory");
    directory
}

fn zda(second: u32) -> String {
    let body = format!("GPZDA,1200{second:02}.00,01,06,2100,00,00");
    let sum = body.bytes().fold(0u8, |sum, byte| sum ^ byte);
    format!("${body}*{sum:02X}\r\n")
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

#[test]
fn a_client_sees_the_date_change_to_satellite_time_and_recordings_follow() {
    let data = data("satellites");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    std::fs::write(
        data.join("connections/gps.toml"),
        format!("schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {port}\n"),
    )
    .expect("document");
    std::fs::create_dir_all(data.join("recordings")).expect("directory");
    std::fs::write(
        data.join("recordings/default.toml"),
        "schema = 1\ndetail = \"track\"\nformat = \"csv\"\ninterval = 1\n\
         paths = [\"navigation.datetime\"]\n",
    )
    .expect("document");
    let engine = engine::start(&data).expect("it starts");
    let before = engine.read().date();
    assert_eq!(before.source, DateSource::ComputerUnchecked);
    assert_eq!(before.computer_ahead, Some(0));

    let mut stream = accept(&listener);
    stream.write_all(zda(0).as_bytes()).expect("written");
    std::thread::sleep(Duration::from_secs(1));
    stream.write_all(zda(1).as_bytes()).expect("written");
    let view = wait("satellite time", || {
        let view = engine.read();
        (view.date().source == DateSource::Satellites).then_some(view)
    });
    let date = view.date();
    let millis = date.millis.expect("a date");
    assert!((THEN..THEN + 30_000).contains(&millis), "{millis}");
    assert!(date.computer_ahead.expect("a difference") < 0);
    // Criterion 11: freshness goes by the monotonic clock, not by the date.
    let key = Key::own("navigation.datetime").expect("a path");
    assert_eq!(view.get(&key).expect("read").freshness, Freshness::Fresh);

    // A recording's row carries the engine's date.
    let folder = data.join("recorded/default");
    let mut second = 2;
    wait("a row dated 2100", || {
        stream
            .write_all(zda(second % 60).as_bytes())
            .expect("written");
        second += 1;
        std::thread::sleep(Duration::from_millis(500));
        let files = std::fs::read_dir(&folder).ok()?;
        files
            .filter_map(|file| std::fs::read_to_string(file.ok()?.path()).ok())
            .any(|text| {
                text.lines()
                    .any(|line| line.starts_with("2100-06-01T12:00:"))
            })
            .then_some(())
    });
}
