//! Tests for SPEC-0095, criteria 7 to 10.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::*;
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
