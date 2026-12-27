//! SPEC-0168, criteria 1, 6 and 8, through `engine` and `engine-api` alone.

#![allow(clippy::expect_used)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use engine_api::{Engine, Key, LocalTimes as _, Value, ZoneRule};

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("offset-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("connections")).expect("directory");
    directory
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

fn connection(data: &std::path::Path, name: &str, more: &str) -> TcpListener {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    std::fs::write(
        data.join(format!("connections/{name}.toml")),
        format!("schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {port}\n{more}"),
    )
    .expect("document");
    listener
}

/// A position (129025), and a 129033 with no date or time and an offset of +180 minutes, as a
/// Yacht Devices gateway writes them.
const HEARD: &[u8] = b"12:00:00.000 R 09F80124 0F 4F 99 23 A3 83 BE 0E\r\n\
                       12:00:00.010 R 0DF80924 FF FF FF FF FF FF B4 00\r\n";

#[test]
fn a_client_reads_the_offset_and_nothing_else_follows_it() {
    let data = data("read");
    std::fs::write(
        data.join("display.toml"),
        "schema = 1\ntime_zone = \"utc\"\n",
    )
    .expect("settings");
    let heard = connection(&data, "bus", "format = \"ydraw\"\n");
    let written = connection(&data, "old", "relay = [\"position\"]\n");
    let engine = engine::start(&data).expect("it starts");
    let mut bus = accept(&heard);
    let mut old = accept(&written);
    old.set_read_timeout(Some(Duration::from_millis(100)))
        .expect("a timeout");
    let before = engine.read().date();

    let key = Key::own("environment.time.timezoneOffset").expect("a path");
    let mut out = Vec::new();
    let value = wait("the offset", || {
        bus.write_all(HEARD).expect("sent");
        engine.read().get(&key).map(|reading| reading.value)
    });
    assert_eq!(value, Value::Number(10_800.0));

    // What is written to the other connection: the position, and no time or zone.
    wait("a relayed position", || {
        bus.write_all(HEARD).expect("sent");
        let mut bytes = [0; 1024];
        if let Ok(count) = old.read(&mut bytes) {
            out.extend_from_slice(&bytes[..count]);
        }
        String::from_utf8_lossy(&out).contains("GLL").then_some(())
    });
    let out = String::from_utf8_lossy(&out);
    assert!(!out.contains("ZDA") && !out.contains("129033"), "{out}");

    let zone = engine.display_zone();
    assert_eq!((zone.rule, zone.offset), (ZoneRule::Utc, Some(0)));
    assert_eq!(engine.read().date().source, before.source);
    drop(engine);
    let _ = std::fs::remove_dir_all(data);
}
