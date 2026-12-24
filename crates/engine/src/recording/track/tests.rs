//! SPEC-0105: a track from the files of a summary recording.

#![allow(clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::time::Duration;

use flate2::Compression;
use flate2::write::GzEncoder;
use proptest::prelude::*;

use super::*;

const HEADER: &str =
    "time,navigation.position.latitude,navigation.position.longitude,navigation.speedOverGround\n";

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("track-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(path.join("recorded/default")).expect("directory");
    path
}

/// A row at this many seconds after 12:00:00.
fn row(second: u32) -> String {
    format!(
        "2026-12-24T12:{:02}:{:02}Z,{}.000000,-4.500000,3.0000\n",
        second / 60,
        second % 60,
        48
    )
}

fn without_position(second: u32) -> String {
    format!("2026-12-24T12:00:{second:02}Z,,,3.0000\n")
}

fn file(data: &std::path::Path, name: &str, rows: &[String]) {
    let text = format!("{HEADER}{}", rows.concat());
    std::fs::write(data.join("recorded/default").join(name), text).expect("write");
}

fn gz(text: &str) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(text.as_bytes()).expect("write");
    encoder.finish().expect("finish")
}

fn whole() -> TrackRequest {
    TrackRequest::default()
}

fn track(data: &std::path::Path, request: &TrackRequest) -> (String, TrackReport) {
    let mut out = Vec::new();
    let report = export(data, request, &mut out).expect("a track");
    (String::from_utf8(out).expect("UTF-8"), report)
}

fn refused(data: &std::path::Path, request: &TrackRequest) -> TrackError {
    let mut out = Vec::new();
    let error = export(data, request, &mut out).expect_err("no track");
    assert!(out.is_empty(), "{}", String::from_utf8_lossy(&out));
    error
}

/// The number of points in each segment.
fn segments(gpx: &str) -> Vec<usize> {
    gpx.split("<trkseg>")
        .skip(1)
        .map(|segment| segment.matches("<trkpt ").count())
        .collect()
}

#[test]
fn each_row_with_a_position_is_a_point_with_its_time() {
    let data = directory("points");
    file(&data, "20261224T120000Z.csv", &[row(0), row(10), row(20)]);
    let (gpx, report) = track(&data, &whole());
    assert_eq!((report.points, report.problems.len()), (3, 0));
    assert_eq!(segments(&gpx), [3]);
    assert!(
        gpx.contains("<name>default 2026-12-24T12:00:00Z</name>"),
        "{gpx}"
    );
    assert!(
        gpx.contains(r#"<trkpt lat="48" lon="-4.5"><time>2026-12-24T12:00:10Z</time></trkpt>"#),
        "{gpx}"
    );
    assert!(gpx.ends_with("</trkseg></trk>\n</gpx>\n"), "{gpx}");
}

#[test]
fn a_gap_starts_a_new_segment() {
    let data = directory("gaps");
    file(
        &data,
        "20261224T120000Z.csv",
        &[
            row(0),
            row(10),
            // Not live.
            without_position(20),
            row(30),
            // Exactly the gap: no break. More than it: a break.
            row(50),
            row(71),
            // The clock was set back.
            row(60),
        ],
    );
    let (gpx, _) = track(&data, &whole());
    assert_eq!(segments(&gpx), [2, 2, 1, 1]);
}

#[test]
fn the_gap_is_twice_the_interval_of_the_recording_or_what_is_asked() {
    let data = directory("interval");
    file(&data, "20261224T120000Z.csv", &[row(0), row(60), row(181)]);
    assert_eq!(segments(&track(&data, &whole()).0), [1, 1, 1]);
    std::fs::create_dir_all(data.join("recordings")).expect("directory");
    std::fs::write(
        data.join("recordings/default.toml"),
        "schema = 1\ndetail = \"summary\"\nformat = \"csv\"\ninterval = 30\n",
    )
    .expect("write");
    assert_eq!(segments(&track(&data, &whole()).0), [2, 1]);
    let asked = TrackRequest {
        gap: Some(Duration::from_secs(121)),
        ..whole()
    };
    assert_eq!(segments(&track(&data, &asked).0), [3]);
}

#[test]
fn files_that_follow_on_are_one_segment_in_the_order_of_their_names() {
    let data = directory("files");
    file(&data, "20261224T120020Z.csv", &[row(20)]);
    file(&data, "20261224T120000Z.csv", &[row(0)]);
    file(&data, "20261224T120000Z-2.csv", &[row(10)]);
    file(&data, "notes.csv", &[row(30)]);
    let (gpx, _) = track(&data, &whole());
    assert_eq!(segments(&gpx), [3]);
}

#[test]
fn only_the_chosen_time_is_written_both_ends_included() {
    let data = directory("range");
    file(
        &data,
        "20261224T120000Z.csv",
        &[row(0), row(10), row(20), row(30)],
    );
    let at = |text| engine_api::utc_millis(text);
    let asked = TrackRequest {
        from: at("2026-12-24T12:00:10Z"),
        to: at("2026-12-24T12:00:20Z"),
        ..whole()
    };
    let (gpx, report) = track(&data, &asked);
    assert_eq!(report.points, 2);
    assert!(
        gpx.contains("12:00:10Z</time>") && gpx.contains("12:00:20Z</time>"),
        "{gpx}"
    );
    let later = TrackRequest {
        from: at("2027-01-01T00:00:00Z"),
        ..whole()
    };
    assert_eq!(refused(&data, &later), TrackError::NoPosition(Vec::new()));
}

#[test]
fn compressed_files_are_read_and_a_file_in_both_forms_once() {
    let data = directory("gz");
    let folder = data.join("recorded/default");
    let first = format!("{HEADER}{}{}", row(0), row(10));
    std::fs::write(folder.join("20261224T120000Z.csv.gz"), gz(&first)).expect("write");
    // A compression that was cut short.
    file(&data, "20261224T120000Z.csv", &[row(0), row(10)]);
    std::fs::write(folder.join("20261224T120100Z.csv.gz.part"), b"half").expect("write");
    file(&data, "20261224T120020Z.csv", &[row(20)]);
    let (gpx, report) = track(&data, &whole());
    assert_eq!((report.points, report.problems.len()), (3, 0), "{gpx}");
}

#[test]
fn a_line_that_is_not_complete_is_left_out_without_a_complaint() {
    let data = directory("torn");
    let torn = "2026-12-24T12:00:20Z,48.0";
    file(
        &data,
        "20261224T120000Z.csv",
        &[row(0), row(10), torn.to_owned()],
    );
    // A file that has only begun.
    std::fs::write(
        data.join("recorded/default/20261224T130000Z.csv"),
        "time,navi",
    )
    .expect("write");
    let (_, report) = track(&data, &whole());
    assert_eq!((report.points, report.problems.len()), (2, 0), "{report:?}");
}

#[test]
fn what_cannot_be_read_is_named_and_the_rest_is_written() {
    let data = directory("damaged");
    let folder = data.join("recorded/default");
    file(
        &data,
        "20261224T120000Z.csv",
        &[
            row(0),
            "no row at all\n".to_owned(),
            "yesterday,48,-4,1\n".to_owned(),
            "2026-12-24T12:00:05Z,948,-4,1\n".to_owned(),
            "2026-12-24T12:00:05Z,48,,1\n".to_owned(),
            format!("{}\n", "x".repeat(200_000)),
            row(10),
        ],
    );
    let mut cut = gz(&format!("{HEADER}{}", row(20)));
    cut.truncate(cut.len() - 12);
    std::fs::write(folder.join("20261224T120100Z.csv.gz"), cut).expect("write");
    std::fs::write(folder.join("20261224T120200Z.csv"), [0xff, 0xfe, b'\n']).expect("write");
    let (gpx, report) = track(&data, &whole());
    assert!(gpx.ends_with("</gpx>\n"), "{gpx}");
    assert!(gpx.contains("12:00:10Z</time>"), "{gpx}");
    for name in ["120000Z.csv", "120100Z.csv.gz", "120200Z.csv"] {
        assert!(
            report.problems.iter().any(|p| p.contains(name)),
            "{name}: {:?}",
            report.problems
        );
    }
    assert!(
        report.problems.len() <= 3,
        "one for each file: {:?}",
        report.problems
    );
}

#[test]
fn nothing_is_written_when_there_is_nothing_to_write() {
    let data = directory("nothing");
    let other = TrackRequest {
        recording: "season".to_owned(),
        ..whole()
    };
    assert_eq!(refused(&data, &other), TrackError::UnknownRecording);
    for bad in ["../default", "", "a/b"] {
        let request = TrackRequest {
            recording: bad.to_owned(),
            ..whole()
        };
        assert_eq!(
            refused(&data, &request),
            TrackError::UnknownRecording,
            "{bad}"
        );
    }
    assert_eq!(refused(&data, &whole()), TrackError::NoPosition(Vec::new()));
    std::fs::write(
        data.join("recorded/default/20261224T120000Z.csv"),
        "time,environment.depth.belowTransducer\n2026-12-24T12:00:00Z,3\n",
    )
    .expect("write");
    assert_eq!(refused(&data, &whole()), TrackError::NoPositionColumns);
}

#[test]
fn a_full_recording_is_not_a_summary() {
    let data = directory("full");
    std::fs::create_dir_all(data.join("recordings")).expect("directory");
    std::fs::write(
        data.join("recordings/all.toml"),
        "schema = 1\ndetail = \"full\"\nformat = \"nmea0183\"\n",
    )
    .expect("write");
    let request = TrackRequest {
        recording: "all".to_owned(),
        ..whole()
    };
    assert_eq!(refused(&data, &request), TrackError::NotSummary);
}

/// Deletes a file when the first byte is written.
struct Deleting(PathBuf, Vec<u8>);

impl std::io::Write for Deleting {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let _ = std::fs::remove_file(&self.0);
        self.1.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn points_are_written_as_they_are_read_and_a_file_that_goes_away_is_passed_over() {
    let data = directory("streamed");
    file(&data, "20261224T120000Z.csv", &[row(0)]);
    file(&data, "20261224T120010Z.csv", &[row(10)]);
    let mut out = Deleting(
        data.join("recorded/default/20261224T120010Z.csv"),
        Vec::new(),
    );
    let report = export(&data, &whole(), &mut out).expect("a track");
    assert_eq!((report.points, report.problems.len()), (1, 0));
}

proptest! {
    #[test]
    fn any_bytes_are_read_without_panicking(bytes in proptest::collection::vec(any::<u8>(), 0..2000)) {
        let mut text = HEADER.as_bytes().to_vec();
        text.extend(&bytes);
        fuzz(&text);
        fuzz(&bytes);
    }
}

#[test]
fn a_file_that_has_only_begun_is_no_lack_of_columns() {
    for begun in ["", "time,navi"] {
        let data = directory("begun");
        std::fs::write(data.join("recorded/default/20261224T120000Z.csv"), begun).expect("write");
        assert_eq!(
            refused(&data, &whole()),
            TrackError::NoPosition(Vec::new()),
            "{begun:?}"
        );
    }
}

#[test]
fn rows_of_a_file_without_a_position_break_the_segment() {
    let data = directory("columns");
    file(&data, "20261224T120000Z.csv", &[row(0)]);
    std::fs::write(
        data.join("recorded/default/20261224T120005Z.csv"),
        "time,environment.depth.belowTransducer\n2026-12-24T12:00:05Z,3\n",
    )
    .expect("write");
    file(&data, "20261224T120010Z.csv", &[row(10)]);
    assert_eq!(segments(&track(&data, &whole()).0), [1, 1]);
    // With no row, it says nothing about the position.
    std::fs::write(
        data.join("recorded/default/20261224T120005Z.csv"),
        "time,environment.depth.belowTransducer\n",
    )
    .expect("write");
    assert_eq!(segments(&track(&data, &whole()).0), [2]);
}

fn document(data: &std::path::Path, text: &str) {
    std::fs::create_dir_all(data.join("recordings")).expect("directory");
    std::fs::write(data.join("recordings/default.toml"), text).expect("write");
}

#[test]
fn a_wrong_document_refuses_the_export_unless_the_gap_is_given() {
    let data = directory("wrong");
    file(&data, "20261224T120000Z.csv", &[row(0), row(10)]);
    document(&data, "schema = 1\ndetail = \"summary\"\n");
    let error = refused(&data, &whole());
    let TrackError::Document(why) = &error else {
        panic!("{error:?}");
    };
    assert!(why.starts_with("recordings/default.toml: "), "{why}");
    let asked = TrackRequest {
        gap: Some(Duration::from_secs(20)),
        ..whole()
    };
    assert_eq!(track(&data, &asked).1.points, 2);
}

#[test]
fn files_of_a_summary_that_the_document_no_longer_describes_use_the_usual_gap() {
    let data = directory("changed");
    file(&data, "20261224T120000Z.csv", &[row(0), row(20), row(41)]);
    document(
        &data,
        "schema = 1\ndetail = \"full\"\nformat = \"nmea0183\"\n",
    );
    assert_eq!(segments(&track(&data, &whole()).0), [2, 1]);
    // A recording whose document is gone.
    let folder = data.join("recorded/season");
    std::fs::create_dir_all(&folder).expect("directory");
    std::fs::copy(
        data.join("recorded/default/20261224T120000Z.csv"),
        folder.join("20261224T120000Z.csv"),
    )
    .expect("copy");
    let season = TrackRequest {
        recording: "season".to_owned(),
        ..whole()
    };
    assert_eq!(segments(&track(&data, &season).0), [2, 1]);
}

#[test]
fn a_data_directory_that_is_not_there_is_said() {
    let data = directory("missing").join("nowhere");
    let error = refused(&data, &whole());
    assert!(matches!(&error, TrackError::Failed(_)), "{error:?}");
}

#[test]
fn an_output_that_fails_ends_the_track() {
    let data = directory("output");
    file(&data, "20261224T120000Z.csv", &[row(0)]);
    let mut full = [0u8; 8];
    let error = export(&data, &whole(), &mut &mut full[..]).expect_err("full");
    assert_eq!(error, TrackError::Output(std::io::ErrorKind::WriteZero));
}
