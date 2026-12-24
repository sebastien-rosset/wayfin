//! SPEC-0105, criterion 5: a track of what an engine is recording.

#![allow(clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use engine_api::{TrackRequest, Tracks};
use ingest::nmea0183::checksum;

#[test]
fn a_recording_that_is_being_written_is_read() {
    let data = std::env::temp_dir().join(format!("engine-track-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(data.join("connections")).expect("directory");
    std::fs::create_dir_all(data.join("recordings")).expect("directory");
    let body = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";
    let log: String = (0..30)
        .map(|second| {
            let tag = format!("c:{}", 1_700_000_000 + second);
            format!(
                "\\{tag}*{:02X}\\${body}*{:02X}\r\n",
                checksum(&tag),
                checksum(body)
            )
        })
        .collect();
    let file = data.join("trip.log");
    std::fs::write(&file, log).expect("write");
    std::fs::write(
        data.join("connections/trip.toml"),
        format!(
            "schema = 1\nkind = \"log\"\nfile = {:?}\n",
            file.display().to_string()
        ),
    )
    .expect("document");
    std::fs::write(
        data.join("recordings/default.toml"),
        "schema = 1\ndetail = \"summary\"\nformat = \"csv\"\ninterval = 1\n",
    )
    .expect("document");

    let _engine = engine::start(&data).expect("starts");
    let tracks = engine::tracks(&data);
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let mut out = Vec::new();
        match tracks.export_track(&TrackRequest::default(), &mut out) {
            Ok(report) if report.points >= 2 => {
                assert_eq!(report.problems, Vec::<String>::new());
                let gpx = String::from_utf8(out).expect("UTF-8");
                assert!(gpx.contains(r#"lat="48.1173"#), "{gpx}");
                break;
            }
            _ => {}
        }
        assert!(Instant::now() < deadline, "no track");
        std::thread::sleep(Duration::from_millis(100));
    }
}
