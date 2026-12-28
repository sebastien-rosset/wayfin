//! SPEC-0198, criterion 7: the compiler's report, from the compiler itself.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;

use chart::report::{Line, read};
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
