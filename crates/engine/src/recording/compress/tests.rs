//! Tests for SPEC-0102, criteria 2, 5 and 8.

use std::io::Read;
use std::path::{Path, PathBuf};

use super::*;

const NAME: &str = "20231114T221320Z.nmea";

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("compress-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("directory");
    path
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("folder")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_file_becomes_gzip_of_the_same_bytes() {
    let folder = directory("same");
    // Longer than any buffer, and not all alike.
    let bytes: Vec<u8> = (0..300_000u32).flat_map(u32::to_le_bytes).collect();
    std::fs::write(folder.join(NAME), &bytes).expect("written");
    let size = compress(&folder, NAME).expect("compressed");
    assert_eq!(names(&folder), [format!("{NAME}.gz")]);
    let packed = std::fs::read(folder.join(format!("{NAME}.gz"))).expect("read");
    assert_eq!(size, packed.len() as u64);
    let mut back = Vec::new();
    flate2::read::GzDecoder::new(&packed[..])
        .read_to_end(&mut back)
        .expect("gzip");
    assert!(back == bytes);
}

#[test]
fn a_failure_keeps_the_plain_file_and_leaves_no_part() {
    let folder = directory("fails");
    std::fs::write(folder.join(NAME), "one\n").expect("written");
    // A folder where the result should go.
    std::fs::create_dir(folder.join(format!("{NAME}.gz"))).expect("in the way");
    assert!(compress(&folder, NAME).is_err());
    assert_eq!(names(&folder), [NAME.to_owned(), format!("{NAME}.gz")]);
}

#[test]
fn what_a_kill_left_is_removed_and_nothing_else() {
    let folder = directory("tidy");
    let both = "20231114T221320Z-2.log";
    for name in [
        // Killed while it was written.
        NAME.to_owned(),
        format!("{NAME}.gz.part"),
        // Killed before the plain file was deleted.
        both.to_owned(),
        format!("{both}.gz"),
        // Not files of a recording.
        "notes.txt.gz.part".to_owned(),
        "notes.txt".to_owned(),
        "notes.txt.gz".to_owned(),
    ] {
        std::fs::write(folder.join(name), "x").expect("written");
    }
    tidy(&folder).expect("tidied");
    assert_eq!(
        names(&folder),
        [
            format!("{both}.gz"),
            NAME.to_owned(),
            "notes.txt".to_owned(),
            "notes.txt.gz".to_owned(),
            "notes.txt.gz.part".to_owned(),
        ]
    );
}
