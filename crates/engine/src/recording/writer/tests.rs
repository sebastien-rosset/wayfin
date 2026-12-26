//! Tests for SPEC-0095, criteria 7 to 10.

use std::path::{Path, PathBuf};
use std::time::Duration;

use std::sync::mpsc::{Receiver, SyncSender};

use super::*;
use crate::recording::compress::{Compressor, Done, Job};
use crate::recording::documents::{Detail, Recording};

const WALL: Duration = Duration::from_secs(1_700_000_000);

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("writer-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("directory");
    path
}

fn recording(id: &str, detail: Detail) -> Recording {
    Recording {
        id: id.to_owned(),
        label: id.to_owned(),
        enabled: true,
        connections: None,
        segment: Duration::from_secs(60),
        limit: 10_000_000,
        compress: false,
        detail,
    }
}

fn files(data: &Path, id: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = std::fs::read_dir(data.join("recorded").join(id))
        .map(|entries| {
            entries
                .map(|entry| {
                    let path = entry.expect("entry").path();
                    let name = path
                        .file_name()
                        .expect("name")
                        .to_string_lossy()
                        .into_owned();
                    (name, std::fs::read_to_string(path).expect("text"))
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

#[test]
fn each_recording_has_its_own_files() {
    let data = directory("own");
    let mut writer = Writer::new(&data);
    writer.configure(&[
        recording("a", Detail::Nmea0183),
        recording("b", Detail::Candump),
    ]);
    writer.write("a", WALL, secs(0), b"one", None);
    writer.write("b", WALL, secs(0), b"two", None);
    writer.flush();
    assert_eq!(
        files(&data, "a"),
        [("20231114T221320Z.nmea".to_owned(), "one\n".to_owned())]
    );
    assert_eq!(
        files(&data, "b"),
        [("20231114T221320Z.log".to_owned(), "two\n".to_owned())]
    );
}

#[test]
fn a_new_file_starts_after_the_segment_and_takes_the_header() {
    let data = directory("segment");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    for (at, line) in [(0, "one"), (59, "two"), (60, "three")] {
        writer.write(
            "a",
            WALL + secs(at),
            secs(at),
            line.as_bytes(),
            Some("head"),
        );
    }
    writer.flush();
    let found = files(&data, "a");
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].1, "head\none\ntwo\n");
    assert_eq!(found[1].1, "head\nthree\n");
}

#[test]
fn two_files_of_one_second_do_not_overwrite_each_other() {
    let data = directory("same");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    writer.write("a", WALL, secs(0), b"one", None);
    writer.write("a", WALL, secs(60), b"two", None);
    writer.flush();
    assert_eq!(files(&data, "a").len(), 2);
}

#[test]
fn the_oldest_files_go_at_the_limit_and_other_files_stay() {
    let data = directory("limit");
    let folder = data.join("recorded").join("a");
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join("notes.txt"), "mine").expect("a file of the crew");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    let line = vec![b'x'; 100_000];
    // 30 MB into a limit of 10 MB, all within one segment.
    for n in 0..300 {
        writer.write("a", WALL + secs(n / 10), secs(n / 10), &line, None);
    }
    writer.flush();
    let found = files(&data, "a");
    assert!(found.iter().any(|(name, _)| name == "notes.txt"));
    let size: usize = found
        .iter()
        .filter(|(name, _)| name.ends_with(".nmea"))
        .map(|(_, text)| text.len())
        .sum();
    assert!(size <= 10_000_000, "{size}");
    assert!(size > 5_000_000, "{size}");
    // The newest is kept.
    assert!(
        found
            .iter()
            .any(|(name, _)| name.starts_with("20231114T2213"))
    );
}

#[test]
fn a_disk_that_fails_is_counted_said_once_and_taken_up_again() {
    let data = directory("fail");
    // A file where the folder of the recordings should be.
    std::fs::write(data.join("recorded"), "").expect("in the way");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    writer.write("a", WALL, secs(0), b"one", None);
    writer.write("a", WALL, secs(1), b"two", None);
    assert_eq!(writer.lost(), 2);
    assert_eq!(writer.take_problems().len(), 1);
    std::fs::remove_file(data.join("recorded")).expect("out of the way");
    writer.write("a", WALL, secs(10), b"three", None);
    writer.flush();
    assert_eq!(files(&data, "a")[0].1, "three\n");
    assert_eq!(writer.lost(), 2);
    assert!(writer.take_problems().is_empty());
}

/// Makes the open file of a recording refuse what is written, as a full disk does.
fn break_disk(writer: &mut Writer, data: &Path, id: &str) {
    let open = writer
        .tracks
        .get_mut(id)
        .and_then(|t| t.open.as_mut())
        .expect("open");
    let path = data.join("recorded").join(id).join(&open.name);
    let read_only = std::fs::File::open(path).expect("the file");
    let (_, _) = std::mem::replace(&mut open.file, std::io::BufWriter::new(read_only)).into_parts();
}

#[test]
fn lines_held_when_a_flush_fails_are_counted_and_it_waits_before_trying_again() {
    let data = directory("flush");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    writer.write("a", WALL, secs(0), b"one", None);
    writer.flush();
    break_disk(&mut writer, &data, "a");
    writer.write("a", WALL, secs(1), b"two", None);
    writer.write("a", WALL, secs(2), b"three", None);
    writer.flush();
    assert_eq!(writer.lost(), 2);
    assert_eq!(writer.take_problems().len(), 1);
    writer.write("a", WALL, secs(3), b"four", None);
    assert_eq!(writer.lost(), 3);
    assert_eq!(files(&data, "a").len(), 1);
    writer.write("a", WALL + secs(10), secs(10), b"five", None);
    writer.flush();
    assert_eq!(files(&data, "a")[1].1, "five\n");
    assert!(writer.take_problems().is_empty());
}

#[test]
fn a_disabled_or_removed_recording_writes_nothing() {
    let data = directory("off");
    let mut writer = Writer::new(&data);
    let mut off = recording("a", Detail::Nmea0183);
    off.enabled = false;
    writer.configure(&[off]);
    writer.write("a", WALL, secs(0), b"one", None);
    writer.write("b", WALL, secs(0), b"one", None);
    writer.flush();
    assert!(files(&data, "a").is_empty());
    assert!(!data.join("recorded").join("b").exists());
}

#[test]
fn only_names_that_the_writer_makes_are_its_files() {
    assert_eq!(
        order("20231114T221320Z.csv"),
        Some(("20231114T221320Z".to_owned(), 1))
    );
    assert_eq!(
        order("20231114T221320Z-12.log"),
        Some(("20231114T221320Z".to_owned(), 12))
    );
    for name in [
        "20231114T221320Z.txt",
        "20231114T221320Z",
        "20231114X221320Z.nmea",
        "20231114T221320X.nmea",
        "2023111aT221320Z.nmea",
        "20231114T22132Z.nmea",
        "20231114T2213200Z.nmea",
        "20231114T221320Z-x.nmea",
        "notes.nmea",
    ] {
        assert_eq!(order(name), None, "{name}");
    }
}

#[test]
fn files_of_one_second_are_numbered_and_their_sizes_are_counted() {
    let data = directory("numbers");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    for at in [0, 60, 120] {
        writer.write("a", WALL, secs(at), b"four", Some("head"));
        writer.write("a", WALL, secs(at), b"four", Some("head"));
    }
    writer.flush();
    let names: Vec<String> = files(&data, "a").into_iter().map(|f| f.0).collect();
    assert_eq!(
        names,
        [
            "20231114T221320Z-2.nmea",
            "20231114T221320Z-3.nmea",
            "20231114T221320Z.nmea"
        ]
    );
    let track = &writer.tracks["a"];
    assert_eq!(track.open.as_ref().map(|o| o.size), Some(15));
    let closed: Vec<u64> = track.closed.iter().flatten().map(|c| c.1).collect();
    assert_eq!(closed, [15, 15]);
}

#[test]
fn a_file_takes_less_than_an_eighth_of_the_limit() {
    let data = directory("part");
    let mut writer = Writer::new(&data);
    let mut small = recording("a", Detail::Nmea0183);
    small.limit = 800;
    writer.configure(&[small]);
    // 10 bytes, then 89 more make 99, one under the part of 100.
    writer.write("a", WALL, secs(0), &[b'x'; 9], None);
    writer.write("a", WALL, secs(0), &[b'x'; 89], None);
    writer.flush();
    assert_eq!(files(&data, "a").len(), 1);
    writer.write("a", WALL, secs(0), &[b'x'; 99], None);
    writer.write("a", WALL, secs(0), &[b'x'; 98], None);
    writer.flush();
    assert_eq!(files(&data, "a").len(), 3);
}

/// Eight files of 10 bytes in a recording limited to 80.
fn eight_files(name: &str) -> (PathBuf, Writer, Recording) {
    let data = directory(name);
    let mut writer = Writer::new(&data);
    let mut small = recording("a", Detail::Nmea0183);
    small.limit = 80;
    writer.configure(std::slice::from_ref(&small));
    for n in 0..8 {
        writer.write("a", WALL + secs(n), secs(n), b"123456789", None);
    }
    writer.flush();
    (data, writer, small)
}

#[test]
fn files_that_fill_the_limit_exactly_are_kept_and_no_more() {
    let (data, mut writer, mut small) = eight_files("exact");
    assert_eq!(files(&data, "a").len(), 8);
    writer.write("a", WALL + secs(8), secs(8), b"123456789", None);
    writer.flush();
    assert_eq!(files(&data, "a").len(), 8);
    // A lower limit deletes as many as it takes.
    small.limit = 50;
    writer.configure(&[small]);
    writer.write("a", WALL + secs(9), secs(9), b"123456789", None);
    writer.flush();
    assert_eq!(files(&data, "a").len(), 5);
}

#[test]
fn a_file_the_crew_removed_is_no_failure_and_one_that_cannot_be_removed_is() {
    let (data, mut writer, _) = eight_files("removed");
    let folder = data.join("recorded").join("a");
    let oldest = folder.join(&files(&data, "a")[0].0);
    std::fs::remove_file(&oldest).expect("removed");
    writer.write("a", WALL + secs(8), secs(8), b"123456789", None);
    assert_eq!(writer.lost(), 0);
    assert!(writer.take_problems().is_empty());
    let next = folder.join(&files(&data, "a")[0].0);
    std::fs::remove_file(&next).expect("removed");
    std::fs::create_dir(&next).expect("in the way");
    writer.write("a", WALL + secs(9), secs(9), b"123456789", None);
    assert_eq!(writer.take_problems().len(), 1);
}

#[test]
fn a_recording_keeps_its_file_until_its_form_changes() {
    let data = directory("form");
    let mut writer = Writer::new(&data);
    let nmea = recording("a", Detail::Nmea0183);
    writer.configure(std::slice::from_ref(&nmea));
    writer.write("a", WALL, secs(0), b"one", None);
    writer.configure(std::slice::from_ref(&nmea));
    writer.write("a", WALL, secs(1), b"two", None);
    writer.configure(&[recording("a", Detail::Candump)]);
    writer.write("a", WALL, secs(2), b"three", None);
    writer.flush();
    let found: Vec<(String, String)> = files(&data, "a");
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, "20231114T221320Z.log");
    assert_eq!(found[1].1, "one\ntwo\n");
}

#[test]
fn it_tries_again_as_soon_as_the_wait_is_over() {
    let data = directory("wait");
    std::fs::write(data.join("recorded"), "").expect("in the way");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    writer.write("a", WALL, secs(0), b"one", None);
    std::fs::remove_file(data.join("recorded")).expect("out of the way");
    writer.write("a", WALL, secs(4), b"two", None);
    writer.write("a", WALL, secs(5), b"three", None);
    writer.flush();
    assert_eq!(files(&data, "a")[0].1, "three\n");
}

// Criterion 13: a computer with no clock battery starts in 1970 after a restart (#352).
#[test]
fn files_written_after_the_clock_went_back_are_not_the_first_to_go() {
    let data = directory("clock");
    let line = vec![b'x'; 1_000_000];
    let write = |wall: Duration, count: u64| {
        let mut writer = Writer::new(&data);
        writer.configure(&[recording("a", Detail::Nmea0183)]);
        for n in 0..count {
            // One file each: a new segment.
            writer.write("a", wall + secs(n * 60), secs(n * 60), &line, None);
        }
        writer.flush();
    };
    write(WALL, 5);
    // Restart, and the clock says 1970. Seven more files, into a limit of ten of them.
    write(secs(5), 7);
    let names: Vec<String> = files(&data, "a")
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    // The oldest ones, from before the restart, went first.
    assert!(
        !names.contains(&"20231114T221320Z.nmea".to_owned()),
        "{names:?}"
    );
    assert!(
        !names.iter().any(|name| name.starts_with("1970")),
        "{names:?}"
    );
    assert_eq!(names.len(), 9, "{names:?}");
}

/// Takes the first `count` names of the second of `WALL`, with folders, which are no files of a
/// recording.
fn take_names(data: &Path, count: u32) {
    let folder = data.join("recorded").join("a");
    for number in 1..=count {
        let name = match number {
            1 => "20231114T221320Z.nmea".to_owned(),
            n => format!("20231114T221320Z-{n}.nmea"),
        };
        std::fs::create_dir_all(folder.join(name)).expect("in the way");
    }
}

#[test]
fn a_thousand_taken_names_are_passed_over_and_one_more_is_given_up() {
    for (taken, written) in [(1000, true), (1001, false)] {
        let data = directory(&format!("taken-{taken}"));
        take_names(&data, taken);
        let mut writer = Writer::new(&data);
        writer.configure(&[recording("a", Detail::Nmea0183)]);
        writer.write("a", WALL, secs(0), b"one", None);
        writer.flush();
        assert_eq!(writer.lost() == 0, written, "{taken} taken");
    }
}

// Criterion 13: the next number after a high one, when that name is taken too.
#[test]
fn a_taken_name_after_a_high_number_is_passed_over() {
    let data = directory("high");
    let folder = data.join("recorded").join("a");
    std::fs::create_dir_all(folder.join("20231114T221320Z-1501.nmea")).expect("in the way");
    std::fs::write(folder.join("20231114T221320Z-1500.nmea"), "old\n").expect("a file");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    writer.write("a", secs(5), secs(0), b"one", None);
    writer.flush();
    assert_eq!(writer.lost(), 0);
    let new = folder.join("20231114T221320Z-1502.nmea");
    assert_eq!(std::fs::read_to_string(new).expect("the new file"), "one\n");
}

// SPEC-0102.

fn packing(id: &str) -> Recording {
    Recording {
        compress: true,
        ..recording(id, Detail::Nmea0183)
    }
}

fn names(data: &Path, id: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(data.join("recorded").join(id))
        .map(|entries| {
            entries
                .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn unpacked(data: &Path, id: &str, name: &str) -> String {
    let file = std::fs::File::open(data.join("recorded").join(id).join(name)).expect("file");
    let mut text = String::new();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(file), &mut text)
        .expect("gzip");
    text
}

/// Tends until nothing is left to compress.
fn settle(writer: &mut Writer) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        writer.tend();
        if !writer.compressing() {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "not in time");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A compressor that takes jobs and never finishes them, unless the test says so.
fn held(writer: &mut Writer) -> (Receiver<Job>, SyncSender<Done>) {
    let (jobs, taken) = std::sync::mpsc::sync_channel(8);
    let (finish, done) = std::sync::mpsc::sync_channel(8);
    writer.compressor = Some(Compressor { jobs, done });
    (taken, finish)
}

const FIRST: &str = "20231114T221320Z.nmea";
const SECOND: &str = "20231114T221420Z.nmea";

#[test]
fn a_closed_file_is_compressed_and_the_open_one_is_not() {
    let data = directory("packed");
    let mut writer = Writer::new(&data);
    writer.configure(&[packing("a")]);
    writer.write("a", WALL, secs(0), b"one", None);
    writer.write("a", WALL + secs(60), secs(60), b"two", None);
    writer.flush();
    settle(&mut writer);
    assert_eq!(
        names(&data, "a"),
        [format!("{FIRST}.gz"), SECOND.to_owned()]
    );
    assert_eq!(unpacked(&data, "a", &format!("{FIRST}.gz")), "one\n");
}

#[test]
fn nothing_is_compressed_when_it_is_off_and_what_was_stays() {
    let data = directory("plain");
    let folder = data.join("recorded").join("a");
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join("20220101T000000Z.nmea.gz"), "kept").expect("old");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    writer.write("a", WALL, secs(0), b"one", None);
    writer.write("a", WALL + secs(60), secs(60), b"two", None);
    writer.flush();
    settle(&mut writer);
    assert_eq!(
        names(&data, "a"),
        ["20220101T000000Z.nmea.gz", FIRST, SECOND]
    );
}

#[test]
fn files_left_plain_are_compressed_at_the_start_oldest_first() {
    let data = directory("left");
    let folder = data.join("recorded").join("a");
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join(SECOND), "two\n").expect("left");
    std::fs::write(folder.join(FIRST), "one\n").expect("left");
    let mut writer = Writer::new(&data);
    let (taken, _finish) = held(&mut writer);
    writer.configure(&[packing("a")]);
    writer.tend();
    writer.tend();
    let jobs: Vec<String> = taken.try_iter().map(|job| job.name).collect();
    // One at a time.
    assert_eq!(jobs, [FIRST]);
}

#[test]
fn a_compression_that_hangs_holds_up_no_line() {
    let data = directory("hangs");
    let mut writer = Writer::new(&data);
    let (taken, _finish) = held(&mut writer);
    writer.configure(&[packing("a")]);
    for n in 0..5 {
        writer.write("a", WALL + secs(n * 60), secs(n * 60), b"line", None);
        writer.tend();
    }
    writer.flush();
    assert_eq!(writer.lost(), 0);
    assert_eq!(names(&data, "a").len(), 5);
    assert_eq!(taken.try_iter().count(), 1);
}

#[test]
fn a_file_deleted_while_it_was_compressed_does_not_come_back() {
    let data = directory("gone");
    let mut writer = Writer::new(&data);
    let (taken, finish) = held(&mut writer);
    let mut small = packing("a");
    small.limit = 40;
    writer.configure(&[small]);
    writer.write("a", WALL, secs(0), b"123456789012345", None);
    writer.write("a", WALL + secs(60), secs(60), b"123456789012345", None);
    writer.tend();
    let job = taken.try_recv().expect("a job");
    // The limit takes the oldest, which is the one being compressed.
    writer.write("a", WALL + secs(120), secs(120), b"123456789012345", None);
    writer.flush();
    let folder = data.join("recorded").join("a");
    std::fs::write(folder.join(format!("{FIRST}.gz")), "packed").expect("finished late");
    finish.send(Done { job, result: Ok(6) }).expect("sent");
    writer.tend();
    assert!(!folder.join(format!("{FIRST}.gz")).exists());
}

#[test]
fn a_compression_that_fails_is_said_once_and_tried_at_the_next_close() {
    let data = directory("no-room");
    let folder = data.join("recorded").join("a");
    let in_the_way = folder.join(format!("{FIRST}.gz.part"));
    let mut writer = Writer::new(&data);
    writer.configure(&[packing("a")]);
    writer.write("a", WALL, secs(0), b"one", None);
    std::fs::create_dir(&in_the_way).expect("in the way");
    writer.write("a", WALL + secs(60), secs(60), b"two", None);
    writer.flush();
    settle(&mut writer);
    settle(&mut writer);
    assert_eq!(writer.take_problems().len(), 1);
    assert!(folder.join(FIRST).exists());
    writer.write("a", WALL + secs(120), secs(120), b"three", None);
    settle(&mut writer);
    assert!(writer.take_problems().is_empty());
    std::fs::remove_dir(&in_the_way).expect("out of the way");
    writer.write("a", WALL + secs(180), secs(180), b"four", None);
    writer.flush();
    settle(&mut writer);
    assert_eq!(unpacked(&data, "a", &format!("{FIRST}.gz")), "one\n");
    assert_eq!(
        names(&data, "a")
            .iter()
            .filter(|n| n.ends_with(".gz"))
            .count(),
        3
    );
}

#[test]
fn compressed_files_count_at_their_size_on_disk_and_go_oldest_first() {
    let data = directory("counted");
    let mut writer = Writer::new(&data);
    writer.configure(&[packing("a")]);
    // 1 MB each, which gzip makes a few kilobytes: far more than 10 MB of text stays.
    let line = vec![b'x'; 1_000_000];
    for n in 0..30 {
        writer.write("a", WALL + secs(n * 60), secs(n * 60), &line, None);
        writer.flush();
        settle(&mut writer);
    }
    assert_eq!(names(&data, "a").len(), 30);
    let mut small = packing("a");
    small.limit = 1_005_000;
    writer.configure(&[small]);
    writer.write("a", WALL + secs(30 * 60), secs(30 * 60), b"x", None);
    writer.flush();
    let left = names(&data, "a");
    assert!(left.len() < 30, "{left:?}");
    assert!(!left.contains(&format!("{FIRST}.gz")), "{left:?}");
}

#[test]
fn a_compressed_file_keeps_its_name_and_its_rank() {
    assert_eq!(
        order("20231114T221320Z-3.log.gz"),
        order("20231114T221320Z-3.log")
    );
    assert_eq!(
        order("20231114T221320Z.csv.gz"),
        order("20231114T221320Z.csv")
    );
    assert_eq!(order("20231114T221320Z.log.gz.part"), None);
    assert_eq!(order("20231114T221320Z.gz"), None);
    let data = directory("taken-gz");
    let folder = data.join("recorded").join("a");
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join(format!("{FIRST}.gz")), "old").expect("old");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    writer.write("a", WALL, secs(0), b"one", None);
    // And after the clock went back.
    writer.configure(&[]);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    writer.write("a", secs(5), secs(1), b"two", None);
    writer.flush();
    assert_eq!(
        names(&data, "a"),
        [
            "20231114T221320Z-2.nmea".to_owned(),
            "20231114T221320Z-3.nmea".to_owned(),
            format!("{FIRST}.gz"),
        ]
    );
}

/// One file a minute, from the minute `from` to before `to`.
fn minutes(writer: &mut Writer, from: u64, to: u64) {
    for n in from..to {
        writer.write("a", WALL + secs(n * 60), secs(n * 60), b"line", None);
    }
    writer.flush();
}

const THIRD: &str = "20231114T221520Z.nmea";

#[test]
fn a_closed_file_that_is_gone_is_forgotten() {
    let data = directory("forgotten");
    let mut writer = Writer::new(&data);
    writer.configure(&[packing("a")]);
    minutes(&mut writer, 0, 3);
    let folder = data.join("recorded").join("a");
    // The crew moved the oldest off the card.
    std::fs::remove_file(folder.join(FIRST)).expect("removed");
    settle(&mut writer);
    assert_eq!(
        names(&data, "a"),
        [format!("{SECOND}.gz"), THIRD.to_owned()]
    );
    assert!(writer.take_problems().is_empty());
}

#[test]
fn a_file_that_cannot_be_compressed_does_not_hold_up_the_others() {
    let data = directory("bad-file");
    let folder = data.join("recorded").join("a");
    let mut writer = Writer::new(&data);
    writer.configure(&[packing("a")]);
    minutes(&mut writer, 0, 1);
    std::fs::create_dir(folder.join(format!("{FIRST}.gz.part"))).expect("in the way");
    for n in 1..5 {
        minutes(&mut writer, n, n + 1);
        settle(&mut writer);
    }
    let found = names(&data, "a");
    assert!(found.contains(&FIRST.to_owned()), "{found:?}");
    assert!(found.contains(&format!("{SECOND}.gz")), "{found:?}");
    assert!(found.contains(&format!("{THIRD}.gz")), "{found:?}");
    // Still the same failure: said once.
    assert_eq!(writer.take_problems().len(), 1);
}

#[test]
fn a_failure_after_the_earlier_one_was_overcome_is_said_again() {
    let data = directory("again");
    let folder = data.join("recorded").join("a");
    let mut writer = Writer::new(&data);
    writer.configure(&[packing("a")]);
    minutes(&mut writer, 0, 1);
    let first = folder.join(format!("{FIRST}.gz.part"));
    std::fs::create_dir(&first).expect("in the way");
    minutes(&mut writer, 1, 2);
    settle(&mut writer);
    assert_eq!(writer.take_problems().len(), 1);
    std::fs::remove_dir(&first).expect("out of the way");
    minutes(&mut writer, 2, 3);
    settle(&mut writer);
    assert!(folder.join(format!("{FIRST}.gz")).exists());
    std::fs::create_dir(folder.join(format!("{THIRD}.gz.part"))).expect("in the way");
    minutes(&mut writer, 3, 4);
    settle(&mut writer);
    assert_eq!(writer.take_problems().len(), 1);
}

#[test]
fn a_compressed_file_that_fits_is_kept_before_its_result_is_taken() {
    let data = directory("fits");
    let folder = data.join("recorded").join("a");
    let mut writer = Writer::new(&data);
    let (taken, finish) = held(&mut writer);
    let mut small = packing("a");
    small.limit = 40;
    writer.configure(&[small]);
    writer.write("a", WALL, secs(0), b"123456789012345", None);
    writer.write("a", WALL + secs(60), secs(60), b"123456789012345", None);
    writer.tend();
    let job = taken.try_recv().expect("a job");
    // The thread has finished; its result still waits.
    std::fs::write(folder.join(format!("{FIRST}.gz")), "packed").expect("packed");
    std::fs::remove_file(folder.join(FIRST)).expect("removed");
    writer.write("a", WALL + secs(120), secs(120), b"123456789012345", None);
    writer.flush();
    finish.send(Done { job, result: Ok(6) }).expect("sent");
    writer.tend();
    assert!(folder.join(format!("{FIRST}.gz")).exists());
    assert_eq!(names(&data, "a").len(), 3);
}

#[test]
fn what_a_kill_left_is_tidied_when_the_recording_runs_again() {
    let data = directory("killed");
    let folder = data.join("recorded").join("a");
    std::fs::create_dir_all(&folder).expect("folder");
    std::fs::write(folder.join(FIRST), "one\n").expect("left");
    std::fs::write(folder.join(format!("{FIRST}.gz")), "whole").expect("left");
    std::fs::write(folder.join(format!("{SECOND}.gz.part")), "half").expect("left");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    writer.tend();
    assert_eq!(names(&data, "a"), [format!("{FIRST}.gz")]);
}

#[test]
fn a_folder_read_again_leaves_what_is_being_compressed() {
    let data = directory("reread");
    let folder = data.join("recorded").join("a");
    let mut writer = Writer::new(&data);
    let (taken, finish) = held(&mut writer);
    writer.configure(&[packing("a")]);
    minutes(&mut writer, 0, 2);
    writer.tend();
    let job = taken.try_recv().expect("a job");
    let part = folder.join(format!("{FIRST}.gz.part"));
    std::fs::write(&part, "half").expect("being written");
    break_disk(&mut writer, &data, "a");
    writer.write("a", WALL + secs(61), secs(61), b"lost", None);
    writer.flush();
    // After the wait the folder is read again.
    writer.write("a", WALL + secs(70), secs(70), b"line", None);
    assert!(part.exists());
    // It finished while the folder was not yet known to hold it.
    std::fs::rename(&part, folder.join(format!("{FIRST}.gz"))).expect("renamed");
    std::fs::remove_file(folder.join(FIRST)).expect("removed");
    writer.tracks.get_mut("a").expect("track").closed = None;
    writer
        .tracks
        .get_mut("a")
        .expect("track")
        .load()
        .expect("read");
    finish.send(Done { job, result: Ok(4) }).expect("sent");
    writer.tend();
    assert!(folder.join(format!("{FIRST}.gz")).exists());
}

#[test]
fn compression_turned_on_or_off_applies_to_a_running_recording() {
    let data = directory("turned");
    let mut writer = Writer::new(&data);
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    minutes(&mut writer, 0, 2);
    writer.configure(&[packing("a")]);
    settle(&mut writer);
    assert_eq!(
        names(&data, "a"),
        [format!("{FIRST}.gz"), SECOND.to_owned()]
    );
    writer.configure(&[recording("a", Detail::Nmea0183)]);
    minutes(&mut writer, 2, 3);
    settle(&mut writer);
    assert_eq!(
        names(&data, "a"),
        [format!("{FIRST}.gz"), SECOND.to_owned(), THIRD.to_owned()]
    );
}

#[test]
fn a_compressor_that_ended_is_started_again() {
    let data = directory("ended");
    let mut writer = Writer::new(&data);
    let (taken, finish) = held(&mut writer);
    writer.configure(&[packing("a")]);
    minutes(&mut writer, 0, 2);
    writer.tend();
    drop((taken, finish));
    settle(&mut writer);
    assert_eq!(
        names(&data, "a"),
        [format!("{FIRST}.gz"), SECOND.to_owned()]
    );
}

mod redate;
