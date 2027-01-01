//! SPEC-0198, criterion 7: the compiler's report, from the compiler itself.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;

use chart::report::{Line, read};
use chart_compiler::compile::{CompileError, compile_each};
use engine_api::ChartOutcome;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// The first file of that ending under the folder.
fn find(folder: &Path, ending: &str) -> Option<PathBuf> {
    let mut entries: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    entries.into_iter().find_map(|path| {
        if path.is_dir() {
            find(&path, ending)
        } else {
            path.to_str()?.ends_with(ending).then_some(path)
        }
    })
}

fn report(set: &Path, data: &Path) -> Vec<Line> {
    let output = Command::new(env!("CARGO_BIN_EXE_chart-compiler"))
        .args(["compile", "--report"])
        .args([set, data])
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| read(line).unwrap())
        .collect()
}

#[test]
fn the_compiler_reports_each_cell_and_that_it_finished() {
    let dir = Dir(std::env::temp_dir().join(format!("report-{}", std::process::id())));
    let noaa = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/noaa/enc-wa");
    let (set, data) = (dir.0.join("set"), dir.0.join("data"));
    copy(&noaa.join("US2PACWY"), &set);
    let lines = report(&set, &data);
    assert_eq!(lines.last(), Some(&Line::Done));
    assert!(lines.len() > 1);
    let Some(Line::Cell(first)) = lines.first() else {
        panic!("no cell: {lines:?}");
    };
    assert_eq!(first.outcome, ChartOutcome::Added);

    // A base file that is not what the catalogue says is refused.
    let base = find(&set, ".000").unwrap();
    let mut bytes = std::fs::read(&base).unwrap();
    bytes.extend([0]);
    std::fs::write(&base, bytes).unwrap();
    let lines = report(&set, &data);
    assert_eq!(lines.last(), Some(&Line::Done));
    assert!(
        lines.iter().any(|line| matches!(line, Line::Cell(cell)
            if matches!(&cell.outcome, ChartOutcome::Refused { marked: true, why } if !why.is_empty()))),
        "{lines:?}"
    );

    // A folder with no catalogue is not a set.
    let empty = dir.0.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(matches!(
        report(&empty, &data).as_slice(),
        [Line::NotASet(_)]
    ));
}

/// A ZIP file of a folder, its files stored.
fn zip(folder: &Path, to: &Path) {
    fn gather(folder: &Path, under: &str, files: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            let name = format!("{under}{}", entry.file_name().to_str().unwrap());
            if entry.path().is_dir() {
                gather(&entry.path(), &format!("{name}/"), files);
            } else {
                files.push((name, std::fs::read(entry.path()).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    gather(folder, "", &mut files);
    let (mut content, mut directory) = (Vec::new(), Vec::new());
    for (name, bytes) in &files {
        let mut crc = flate2::Crc::new();
        crc.update(bytes);
        // Flags, method, time and date; checksum and the two sizes; the lengths of the names.
        let mut common = vec![0; 8];
        for long in [crc.sum(), bytes.len() as u32, bytes.len() as u32] {
            common.extend(long.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());
        common.extend([0, 0]);
        directory.extend(b"PK\x01\x02\x14\0\x14\0");
        directory.extend(&common);
        directory.extend([0; 10]);
        directory.extend((content.len() as u32).to_le_bytes());
        directory.extend(name.as_bytes());
        content.extend(b"PK\x03\x04\x14\0");
        content.extend(&common);
        content.extend(name.as_bytes());
        content.extend(bytes);
    }
    let count = (files.len() as u16).to_le_bytes();
    let (size, offset) = (directory.len() as u32, content.len() as u32);
    content.extend(directory);
    content.extend(b"PK\x05\x06\0\0\0\0");
    content.extend(count);
    content.extend(count);
    content.extend(size.to_le_bytes());
    content.extend(offset.to_le_bytes());
    content.extend([0, 0]);
    std::fs::write(to, content).unwrap();
}

// SPEC-0269, criterion 1
#[test]
fn a_zip_of_a_set_compiles_as_the_folder_does() {
    let dir = Dir(std::env::temp_dir().join(format!("zipped-set-{}", std::process::id())));
    let noaa = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third-party-data/noaa/enc-wa");
    let (set, data, file) = (dir.0.join("set"), dir.0.join("data"), dir.0.join("set.zip"));
    copy(&noaa.join("US2PACWY"), &set);
    zip(&set, &file);
    let lines = report(&file, &data);
    assert_eq!(lines.last(), Some(&Line::Done));
    assert_eq!(lines, report(&set, &dir.0.join("folder-data")));
    let left = std::fs::read_dir(&data).unwrap().filter(|entry| {
        let name = entry.as_ref().unwrap().file_name();
        name.to_string_lossy().starts_with("unpacking")
    });
    assert_eq!(left.count(), 0);
}

/// SPEC-0269, criterion 7: what a killed compiler left unpacked is removed, and a set that cannot
/// be unpacked here is not said to be no set.
#[test]
fn what_was_left_unpacked_is_removed() {
    let data = std::env::temp_dir().join(format!("unpack-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let left = data.join("unpacking-1");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(left.join("cell"), b"x").unwrap();
    let archive = data.join("set.zip");
    std::fs::write(&archive, b"not an archive").unwrap();
    let refused = compile_each(&archive, &data, &mut |_| {});
    assert!(
        matches!(refused, Err(CompileError::Archive(_))),
        "{refused:?}"
    );
    assert!(!left.exists());
    std::fs::write(data.join(format!("unpacking-{}", std::process::id())), b"").unwrap();
    let unpacked = compile_each(&archive, &data, &mut |_| {});
    assert!(
        matches!(unpacked, Err(CompileError::Unpack(_))),
        "{unpacked:?}"
    );
    std::fs::remove_dir_all(&data).unwrap();
}
