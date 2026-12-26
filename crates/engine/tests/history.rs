//! SPEC-0161, criterion 9: a client of a running engine asks what was and what is expected.

#![allow(clippy::expect_used, clippy::panic)]

use std::io::Write as _;
use std::net::TcpListener;
use std::time::{Duration, Instant};

use engine_api::{Engine, History, Known, Monotonic, Path, Tracked, Value};
use ingest::nmea0183::checksum;

#[test]
fn a_client_asks_about_the_past_and_the_future() {
    let data = std::env::temp_dir().join(format!("engine-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(data.join("connections")).expect("directory");
    let server = TcpListener::bind("127.0.0.1:0").expect("a listener");
    let address = server.local_addr().expect("an address");
    std::fs::write(
        data.join("connections/gps.toml"),
        format!(
            "schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {}\n",
            address.port()
        ),
    )
    .expect("document");
    let engine = engine::start(&data).expect("starts");
    let (mut peer, _) = server.accept().expect("the engine connects");

    let body = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,000.0,230394,003.1,W";
    let line = format!("${body}*{:02X}\r\n", checksum(body));
    let speed = Path::new("navigation.speedOverGround").expect("a path");
    let all = |engine: &engine::Handle| {
        let end = engine.read().now();
        (
            engine.track(Tracked::OwnVessel, Monotonic::ZERO, end),
            engine.values(&speed, Monotonic::ZERO, end),
            end,
        )
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    let (track, values, now) = loop {
        peer.write_all(line.as_bytes()).expect("written");
        let (track, values, now) = all(&engine);
        if !track.is_empty() && !values.is_empty() {
            break (track, values, now);
        }
        assert!(Instant::now() < deadline, "nothing recorded");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(matches!(
        values.first().map(|sample| &sample.value),
        Some(Value::Number(speed)) if (*speed - 11.52).abs() < 0.01
    ));
    let first = track.first().expect("a point");
    assert_eq!(
        engine.known(Tracked::OwnVessel, first.at),
        Known::Recorded(first.clone())
    );
    peer.write_all(line.as_bytes()).expect("written");
    let soon = now.plus(Duration::from_secs(60));
    let Known::Predicted(predicted) = engine.known(Tracked::OwnVessel, soon) else {
        panic!("no prediction");
    };
    assert!(predicted.position.latitude_degrees() > first.position.latitude_degrees());
    assert_eq!(engine.known(Tracked::Target(1), soon), Known::Nothing);
}
