//! SPEC-0167, criteria 1 to 5, 10, 12 and 13, through `engine` and `engine-api` alone.

#![allow(clippy::expect_used)]

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine_api::{Exported, KeptValues, LibraryRead, Moment, Times, ValuesError, ValuesRequest};

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("kept-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("connections")).expect("directory");
    std::fs::write(directory.join("track.toml"), "schema = 1\ninterval = 1\n").expect("settings");
    directory
}

fn sentence(body: &str) -> String {
    let sum = body.bytes().fold(0u8, |sum, byte| sum ^ byte);
    format!("${body}*{sum:02X}\r\n")
}

fn wait<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < deadline, "not in time: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn connect(data: &Path) -> TcpListener {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.set_nonblocking(true).expect("nonblocking");
    let port = listener.local_addr().expect("address").port();
    std::fs::write(
        data.join("connections/gps.toml"),
        format!("schema = 1\nkind = \"tcp\"\nhost = \"127.0.0.1\"\nport = {port}\n"),
    )
    .expect("document");
    listener
}

fn accept(listener: &TcpListener) -> TcpStream {
    let stream = wait("a connection", || listener.accept().ok()).0;
    stream.set_nonblocking(false).expect("blocking");
    stream
}

fn moments(data: &Path) -> Vec<Moment> {
    engine::values(data)
        .values(&ValuesRequest::default())
        .expect("values")
        .moments
}

fn has(moment: &Moment, path: &str) -> bool {
    moment.values.iter().any(|v| v.path.as_str() == path)
}

const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";

#[test]
fn live_values_are_kept_with_the_track_and_exported() {
    let data = data("live");
    let listener = connect(&data);
    let engine = engine::start(&data).expect("it starts");
    let mut stream = accept(&listener);

    // Depth alone first: values are kept while there is no position.
    wait("a moment without a position", || {
        stream
            .write_all(sentence("SDDPT,10.5,0.5").as_bytes())
            .expect("written");
        moments(&data)
            .iter()
            .any(|m| has(m, "environment.depth.belowTransducer"))
            .then_some(())
    });
    assert!(!has(&moments(&data)[0], "navigation.position"));

    // A position arrives, and with it paths that were not there before.
    wait("two moments with a position", || {
        stream.write_all(sentence(RMC).as_bytes()).expect("written");
        let found = moments(&data);
        (found
            .iter()
            .filter(|m| has(m, "navigation.position"))
            .count()
            >= 2)
            .then_some(())
    });
    drop(engine);

    let found = moments(&data);
    assert!(
        found.windows(2).all(|pair| pair[0].time < pair[1].time),
        "one a time"
    );
    let library = engine::library(&data).expect("library");
    let track = &library.tracks().expect("tracks")[0];
    assert!(track.recorded);
    let points = library.track(&track.id).expect("track").data.segments;
    for point in points.iter().flatten() {
        let time = point.time.expect("a time");
        assert!(
            found.iter().any(|m| m.time == time),
            "a moment for each point"
        );
    }

    let values = engine::values(&data);
    let mut deltas = Vec::new();
    let lines = values
        .export_deltas(&Exported::Times(Times::default()), &mut deltas)
        .expect("deltas");
    let deltas = String::from_utf8(deltas).expect("text");
    assert_eq!(lines as usize, found.len());
    assert_eq!(deltas.lines().count(), found.len());
    let last = deltas.lines().last().expect("a line");
    assert!(
        last.starts_with(r#"{"context":"vessels.self","updates":[{"#),
        "{last}"
    );
    assert!(last.contains(r#""$source":"nmea0183:gps:"#), "{last}");
    assert!(
        last.contains(r#""path":"navigation.speedOverGround""#),
        "{last}"
    );

    let mut of_track = Vec::new();
    values
        .export_deltas(
            &Exported::Track(track.id.clone(), Times::default()),
            &mut of_track,
        )
        .expect("deltas of the track");
    let from_first = found
        .iter()
        .filter(|m| Some(m.time) >= track.from && Some(m.time) <= track.to)
        .count();
    assert_eq!(
        String::from_utf8(of_track).expect("text").lines().count(),
        from_first
    );

    let mut vtk = Vec::new();
    let points = values
        .export_vtk(&track.id, Times::default(), &mut vtk)
        .expect("vtk");
    assert!(points >= 2);
    assert!(usize::from(u16::from_le_bytes([vtk[0], vtk[1]])) > 10);
}

#[test]
fn a_replayed_log_adds_nothing() {
    let data = data("replay");
    let log: String = (0..5).map(|_| sentence(RMC)).collect();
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
    let engine = engine::start(&data).expect("it starts");
    std::thread::sleep(Duration::from_secs(2));
    drop(engine);
    assert_eq!(moments(&data), []);
}

#[test]
fn a_track_that_a_client_added_has_no_values_of_its_own() {
    use engine_api::{LibraryChange, LoggedPoint, Position, Track};
    let data = data("added");
    let mut library = engine::library(&data).expect("library");
    let point = LoggedPoint {
        position: Position::from_degrees(1.0, 2.0).expect("a position"),
        time: Some(1),
    };
    let added = library
        .add_track(&Track {
            name: "theirs".to_owned(),
            segments: vec![vec![point]],
        })
        .expect("added");
    assert!(!library.tracks().expect("tracks")[0].recorded);
    let values = engine::values(&data);
    let asked = Exported::Track(added.id.clone(), Times::default());
    assert_eq!(
        values.export_deltas(&asked, &mut Vec::new()),
        Err(ValuesError::NotMadeByBoat(added.id))
    );
}
