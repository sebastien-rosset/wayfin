//! SPEC-0167, criterion 10: what was kept with a wrong computer clock reads back with the right
//! time once the satellites have said it.

#![allow(clippy::expect_used)]

use std::io::Write;
use std::net::TcpListener;
use std::time::{Duration, Instant};

use engine_api::{KeptValues, LibraryRead, ValuesRequest};

fn sentence(body: &str) -> String {
    let sum = body.bytes().fold(0u8, |sum, byte| sum ^ byte);
    format!("${body}*{sum:02X}\r\n")
}

/// 2100-06-01T12:00:00Z and later, far from the computer's clock.
fn zda(second: u32) -> String {
    sentence(&format!("GPZDA,1200{second:02}.00,01,06,2100,00,00"))
}

const IN_2100: i64 = 4_115_534_400_000;

#[test]
fn moments_and_points_get_the_right_time() {
    let data = std::env::temp_dir().join(format!("redate-values-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(data.join("connections")).expect("directory");
    std::fs::write(data.join("track.toml"), "schema = 1\ninterval = 1\n").expect("settings");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    std::fs::write(
        data.join("connections/gps.toml"),
        format!("schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {port}\n"),
    )
    .expect("document");
    let engine = engine::start(&data).expect("it starts");
    let mut stream = listener.accept().expect("a connection").0;
    let depth = sentence("SDDPT,10.5,0.5");
    let position = sentence("GPGGA,120000.00,4807.038,N,01131.000,E,1,08,0.9,0.0,M,0.0,M,,");
    let deadline = Instant::now() + Duration::from_secs(20);
    let times = || -> Vec<i64> {
        engine::values(&data)
            .values(&ValuesRequest::default())
            .expect("values")
            .moments
            .iter()
            .map(|m| m.time)
            .collect()
    };
    // Values alone first, so that moments start before points do.
    while times().is_empty() {
        stream.write_all(depth.as_bytes()).expect("written");
        std::thread::sleep(Duration::from_millis(100));
        assert!(Instant::now() < deadline, "no moment");
    }
    let points_so_far = || {
        let library = engine::library(&data).expect("library");
        library
            .tracks()
            .expect("tracks")
            .first()
            .map_or(0, |t| t.points)
    };
    while points_so_far() < 2 {
        stream.write_all(position.as_bytes()).expect("written");
        std::thread::sleep(Duration::from_millis(100));
        assert!(Instant::now() < deadline, "no moment");
    }
    assert!(times().iter().all(|t| *t < IN_2100));

    stream.write_all(zda(0).as_bytes()).expect("written");
    std::thread::sleep(Duration::from_secs(1));
    stream.write_all(zda(1).as_bytes()).expect("written");

    loop {
        let library = engine::library(&data).expect("library");
        let points: Vec<i64> = library
            .tracks()
            .expect("tracks")
            .iter()
            .flat_map(|t| library.track(&t.id).expect("track").data.segments)
            .flatten()
            .filter_map(|p| p.time)
            .collect();
        let near = |t: &i64| (*t - IN_2100).abs() < 60_000;
        let moments = times();
        if !points.is_empty() && points.iter().all(near) && moments.iter().all(near) {
            // Criterion 4 holds after the correction.
            assert!(
                points.iter().all(|point| moments.contains(point)),
                "{points:?} {moments:?}"
            );
            break;
        }
        assert!(Instant::now() < deadline, "{points:?} {:?}", times());
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(engine);
}
