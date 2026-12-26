//! SPEC-0156, criteria 1 to 4 and 6 to 10.

use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use ingest::record::tagged;

use super::*;

/// Rewrites what waits, which has 5 s.
fn finish(writer: &mut Writer) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while writer.redating() {
        assert!(std::time::Instant::now() < deadline, "not in time");
        writer.tend();
        std::thread::sleep(Duration::from_millis(1));
    }
    writer.flush();
}

/// A clock that started at 1970: what it showed `at` seconds into the run.
fn early(at: u64) -> Duration {
    secs(at)
}

/// The date, `at` seconds into the run: `WALL` at the start.
fn truth(at: u64) -> Duration {
    WALL + secs(at)
}

fn log(seconds: u64) -> String {
    format!("({seconds:010}.000000) gps 09F80102#01")
}

fn nmea(wall: Duration) -> String {
    String::from_utf8(tagged(wall, "gps", b"$GPGLL")).expect("text")
}

#[test]
fn what_was_written_before_the_date_was_known_takes_it() {
    let data = directory("redate");
    let mut writer = Writer::new(&data);
    writer.configure(&[
        recording("log", Detail::Candump),
        recording("nmea", Detail::Nmea0183),
        recording(
            "track",
            Detail::Track {
                interval: secs(10),
                paths: Vec::new(),
            },
        ),
    ]);
    writer.write("log", early(10), secs(10), log(10).as_bytes(), None);
    writer.write(
        "nmea",
        early(10),
        secs(10),
        nmea(early(10)).as_bytes(),
        None,
    );
    let row = b"1970-01-01T00:00:10Z,1";
    writer.write("track", early(10), secs(10), row, Some("time,a"));
    writer.redate(truth(20), secs(20));
    finish(&mut writer);
    // Criterion 1 and 2: the right time, under the right name.
    assert_eq!(
        files(&data, "log"),
        [(
            "20231114T221330Z.log".to_owned(),
            format!("{}\n", log(1_700_000_010))
        )]
    );
    assert_eq!(
        files(&data, "nmea"),
        [(
            "20231114T221330Z.nmea".to_owned(),
            format!("{}\n", nmea(truth(10)))
        )]
    );
    assert_eq!(
        files(&data, "track"),
        [(
            "20231114T221330Z.csv".to_owned(),
            "time,a\n2023-11-14T22:13:30Z,1\n".to_owned()
        )]
    );
    assert!(writer.take_problems().is_empty());
}

#[test]
fn later_lines_go_to_a_new_file_and_nothing_is_corrected_twice() {
    let data = directory("redate-later");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Candump)]);
    writer.write("a", early(10), secs(10), log(10).as_bytes(), None);
    writer.redate(truth(20), secs(20));
    finish(&mut writer);
    let later = log(1_700_000_030);
    writer.write("a", truth(30), secs(30), later.as_bytes(), None);
    // Criterion 10.
    writer.redate(truth(5000), secs(40));
    finish(&mut writer);
    assert_eq!(
        files(&data, "a"),
        [
            (
                "20231114T221330Z.log".to_owned(),
                format!("{}\n", log(1_700_000_010))
            ),
            ("20231114T221350Z.log".to_owned(), format!("{later}\n")),
        ]
    );
}

#[test]
fn a_clock_within_two_seconds_changes_nothing() {
    let data = directory("redate-close");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Candump)]);
    let line = log(1_700_000_012);
    writer.write("a", truth(12), secs(10), line.as_bytes(), None);
    writer.redate(truth(20), secs(20));
    finish(&mut writer);
    assert_eq!(
        files(&data, "a"),
        [("20231114T221332Z.log".to_owned(), format!("{line}\n"))]
    );
}

#[test]
fn a_clock_that_was_set_right_changes_only_what_came_before() {
    let data = directory("redate-step");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Candump)]);
    writer.write("a", early(10), secs(10), log(10).as_bytes(), None);
    let right = log(1_700_000_012);
    writer.write("a", truth(12), secs(12), right.as_bytes(), None);
    writer.redate(truth(20), secs(20));
    finish(&mut writer);
    let [(name, text)] = files(&data, "a").try_into().expect("one file");
    assert_eq!(name, "20231114T221330Z.log");
    assert_eq!(text, format!("{}\n{right}\n", log(1_700_000_010)));
}

#[test]
fn a_compressed_file_is_corrected_and_stays_compressed() {
    let data = directory("redate-gz");
    let mut writer = Writer::new(&data);
    let mut packed = recording("a", Detail::Candump);
    packed.compress = true;
    writer.configure(&[packed]);
    writer.write("a", early(10), secs(10), log(10).as_bytes(), None);
    // A new segment closes the file, which is then compressed.
    writer.write("a", early(100), secs(100), log(100).as_bytes(), None);
    let folder = data.join("recorded/a");
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while folder.join("19700101T000010Z.log").exists() || writer.compressing() {
        assert!(std::time::Instant::now() < deadline, "not compressed");
        writer.tend();
        std::thread::sleep(Duration::from_millis(1));
    }
    writer.redate(truth(110), secs(110));
    finish(&mut writer);
    let file = std::fs::File::open(folder.join("20231114T221330Z.log.gz")).expect("compressed");
    let mut text = String::new();
    GzDecoder::new(file)
        .read_to_string(&mut text)
        .expect("text");
    assert_eq!(text, format!("{}\n", log(1_700_000_010)));
    assert!(!folder.join("19700101T000010Z.log.gz").exists());
}

#[test]
fn files_of_an_earlier_run_are_not_changed() {
    let data = directory("redate-earlier");
    let folder = data.join("recorded/a");
    std::fs::create_dir_all(&folder).expect("folder");
    let old = folder.join("19700101T000001Z.log");
    std::fs::write(&old, "(0000000001.000000) gps 09F80102#01\n").expect("old");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Candump)]);
    writer.write("a", early(10), secs(10), log(10).as_bytes(), None);
    writer.redate(truth(20), secs(20));
    finish(&mut writer);
    assert_eq!(
        std::fs::read_to_string(old).expect("kept"),
        "(0000000001.000000) gps 09F80102#01\n"
    );
    assert_eq!(files(&data, "a").len(), 2);
}

#[test]
fn what_a_kill_left_of_a_correction_is_removed_at_the_next_start() {
    let data = directory("redate-kill");
    let folder = data.join("recorded/a");
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join("20231114T221330Z.log"), "whole\n").expect("file");
    std::fs::write(folder.join("20231114T221330Z.log.part"), "ha").expect("half");
    let mut packed = GzEncoder::new(Vec::new(), Compression::default());
    packed.write_all(b"whole\n").expect("packed");
    let packed = packed.finish().expect("packed");
    std::fs::write(folder.join("20231114T221340Z.log.gz"), packed).expect("file");
    std::fs::write(folder.join("20231114T221340Z.log.gz.part"), "ha").expect("half");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Candump)]);
    writer.tend();
    assert!(!folder.join("20231114T221330Z.log.part").exists());
    assert!(!folder.join("20231114T221340Z.log.gz.part").exists());
    assert!(folder.join("20231114T221330Z.log").exists());
    assert!(folder.join("20231114T221340Z.log.gz").exists());
}

#[test]
fn a_file_that_cannot_be_rewritten_keeps_its_lines_and_is_told() {
    let data = directory("redate-full");
    let mut writer = Writer::new(&data);
    writer.configure(&[
        recording("a", Detail::Candump),
        recording("b", Detail::Candump),
    ]);
    writer.write("a", early(10), secs(10), log(10).as_bytes(), None);
    writer.write("b", early(10), secs(10), log(10).as_bytes(), None);
    // Where the new text of `a` would go.
    std::fs::create_dir(data.join("recorded/a/20231114T221330Z.log.part")).expect("in the way");
    writer.redate(truth(20), secs(20));
    finish(&mut writer);
    let kept = std::fs::read_to_string(data.join("recorded/a/20231114T221330Z.log"));
    assert_eq!(kept.expect("kept"), format!("{}\n", log(10)));
    assert_eq!(files(&data, "b")[0].1, format!("{}\n", log(1_700_000_010)));
    let problems = writer.take_problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    writer.write("a", truth(30), secs(30), b"more", None);
    assert_eq!(writer.lost(), 0);
}

#[test]
fn a_file_that_a_write_failed_in_is_still_corrected() {
    let data = directory("redate-failed-write");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Candump)]);
    writer.write("a", early(10), secs(10), log(10).as_bytes(), None);
    writer.flush();
    break_disk(&mut writer, &data, "a");
    // Longer than what is held, so the write itself fails.
    writer.write("a", early(11), secs(11), &[b'x'; 100_000], None);
    assert_eq!(writer.lost(), 1);
    writer.redate(truth(20), secs(20));
    finish(&mut writer);
    assert_eq!(
        files(&data, "a"),
        [(
            "20231114T221330Z.log".to_owned(),
            format!("{}\n", log(1_700_000_010))
        )]
    );
}

// Criterion 5: a device's tag block, whatever time it says.
#[test]
fn a_line_with_a_time_of_its_own_is_left() {
    let data = directory("redate-own");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    let theirs = nmea(early(10));
    writer.write("a", early(10), secs(10), nmea(early(10)).as_bytes(), None);
    writer.write_theirs("a", early(10), secs(10), theirs.as_bytes());
    writer.redate(truth(20), secs(20));
    finish(&mut writer);
    assert_eq!(
        files(&data, "a")[0].1,
        format!("{}\n{theirs}\n", nmea(truth(10)))
    );
}

#[test]
fn a_name_held_by_a_clock_that_was_ahead_is_corrected_too() {
    let data = directory("redate-ahead");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Candump)]);
    // The clock is a day ahead, then set right before the next segment.
    let ahead = truth(10) + secs(86_400);
    writer.write("a", ahead, secs(10), log(1_700_086_410).as_bytes(), None);
    let right = log(1_700_000_100);
    writer.write("a", truth(100), secs(100), right.as_bytes(), None);
    writer.redate(truth(110), secs(110));
    finish(&mut writer);
    assert_eq!(
        files(&data, "a"),
        [
            (
                "20231114T221330Z.log".to_owned(),
                format!("{}\n", log(1_700_000_010))
            ),
            ("20231114T221500Z.log".to_owned(), format!("{right}\n")),
        ]
    );
}

#[test]
fn a_corrected_file_stays_newer_than_those_of_an_earlier_run() {
    let data = directory("redate-floor");
    let folder = data.join("recorded/a");
    std::fs::create_dir_all(&folder).expect("folder");
    // Named by an earlier run whose clock was far ahead.
    std::fs::write(folder.join("20400101T000000Z.log"), "old\n").expect("old");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Candump)]);
    writer.write("a", early(10), secs(10), log(10).as_bytes(), None);
    writer.redate(truth(20), secs(20));
    finish(&mut writer);
    assert_eq!(
        files(&data, "a")[0],
        (
            "20400101T000000Z-2.log".to_owned(),
            format!("{}\n", log(1_700_000_010))
        )
    );
}
