//! SPEC-0187, criterion 6.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use chart::model::Staleness;
use database::chart::Charts;

use super::*;
use crate::s57::tests::build::{catd, file};
use crate::s57::tests::update::{Change, base, change, rename};

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static MADE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "compile-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("data")).unwrap();
        Self(path)
    }

    fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    /// An exchange set of the files; one with no bytes is listed and not there.
    fn set(&self, files: &[(&str, Option<Vec<u8>>)]) -> PathBuf {
        let root = self.0.join("set/ENC_ROOT");
        let _ = std::fs::remove_dir_all(self.0.join("set"));
        std::fs::create_dir_all(root.join("XX5TEST1")).unwrap();
        let records: Vec<Vec<u8>> = files
            .iter()
            .enumerate()
            .map(|(index, (name, _))| catd(index, &name.replace('/', "\\"), ""))
            .collect();
        std::fs::write(root.join("CATALOG.031"), file(&records)).unwrap();
        for (name, bytes) in files {
            if let Some(bytes) = bytes {
                std::fs::write(root.join(name), bytes).unwrap();
            }
        }
        root
    }

    fn compile(&self, files: &[(&str, Option<Vec<u8>>)]) -> Report {
        compile(&self.set(files), &self.data()).unwrap()
    }

    /// The edition, update and why it is behind of the stored cell.
    fn stored(&self) -> Option<(u32, u32, Option<Staleness>)> {
        let header = Charts::open(&self.data()).unwrap().header("XX5TEST1");
        header
            .unwrap()
            .map(|h| (h.edition, h.update, h.behind.map(|b| b.why)))
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const BASE: &str = "XX5TEST1/XX5TEST1.000";
const FIRST: &str = "XX5TEST1/XX5TEST1.001";
const SECOND: &str = "XX5TEST1/XX5TEST1.002";

fn good() -> Option<Vec<u8>> {
    Some(base().bytes())
}

fn first() -> Option<Vec<u8>> {
    Some(rename(1, 2, "one").bytes())
}

fn cancel(number: u32) -> Option<Vec<u8>> {
    let mut cancelled: Change = change(number, &[]);
    cancelled.edition = "0";
    Some(cancelled.bytes())
}

fn outcomes(report: &Report) -> Vec<(&str, Outcome)> {
    report
        .cells
        .iter()
        .map(|e| (e.name.as_str(), e.outcome))
        .collect()
}

fn one(outcome: Outcome) -> [(&'static str, Outcome); 1] {
    [("XX5TEST1", outcome)]
}

#[test]
fn a_set_is_compiled_with_its_updates() {
    let dir = Dir::new();
    let report = dir.compile(&[(BASE, good()), (FIRST, first())]);
    assert_eq!(outcomes(&report), one(Outcome::Added));
    assert!(!report.failed());
    assert_eq!(dir.stored(), Some((3, 1, None)));
    // The folder above the root will do, too.
    let root = dir.set(&[(BASE, good()), (FIRST, first())]);
    let report = compile(root.parent().unwrap(), &dir.data()).unwrap();
    assert_eq!(outcomes(&report), one(Outcome::Replaced));
}

#[test]
fn a_listed_update_that_is_not_there_leaves_the_cell_behind() {
    let dir = Dir::new();
    let report = dir.compile(&[(BASE, good()), (FIRST, None)]);
    assert_eq!(outcomes(&report), one(Outcome::Added));
    assert_eq!(
        report.cells[0].behind.map(|b| b.why),
        Some(Staleness::Missing)
    );
    assert!(report.failed());
    assert_eq!(dir.stored(), Some((3, 0, Some(Staleness::Missing))));
}

#[test]
fn a_refused_cell_marks_the_stored_one() {
    let dir = Dir::new();
    let broken = Some(b"not a cell".to_vec());
    let report = dir.compile(&[(BASE, broken.clone())]);
    assert!(matches!(
        report.cells[0].outcome,
        Outcome::Refused {
            why: Why::Read(_),
            marked: false
        }
    ));
    assert!(report.failed());
    assert_eq!(dir.stored(), None);
    dir.compile(&[(BASE, good()), (FIRST, first())]);
    let report = dir.compile(&[(BASE, broken)]);
    assert!(matches!(
        report.cells[0].outcome,
        Outcome::Refused { marked: true, .. }
    ));
    assert_eq!(dir.stored(), Some((3, 1, Some(Staleness::Damaged))));
    // A base that is not there does the same.
    dir.compile(&[(BASE, good()), (FIRST, first())]);
    assert_eq!(dir.stored(), Some((3, 1, None)));
    let report = dir.compile(&[(BASE, None)]);
    assert_eq!(
        outcomes(&report),
        one(Outcome::Refused {
            why: Why::NoFile,
            marked: true
        })
    );
}

#[test]
fn a_refused_cell_does_not_take_away_the_news_of_a_new_edition() {
    let dir = Dir::new();
    let mut notice = change(1, &[]);
    notice.edition = "4";
    dir.compile(&[(BASE, good()), (FIRST, Some(notice.bytes()))]);
    assert_eq!(dir.stored(), Some((3, 0, Some(Staleness::NewEdition))));
    dir.compile(&[(BASE, None)]);
    assert_eq!(dir.stored(), Some((3, 0, Some(Staleness::NewEdition))));
}

#[test]
fn a_cancelled_cell_is_removed_unless_the_stored_one_is_later() {
    let dir = Dir::new();
    let report = dir.compile(&[(BASE, good()), (FIRST, cancel(1))]);
    assert_eq!(outcomes(&report), one(Outcome::Cancelled));
    assert!(!report.failed());
    dir.compile(&[(BASE, good())]);
    let report = dir.compile(&[(BASE, good()), (FIRST, cancel(1))]);
    assert_eq!(outcomes(&report), one(Outcome::Removed));
    assert_eq!(dir.stored(), None);
    let mut charts = Charts::open(&dir.data()).unwrap();
    let cell = crate::s57::read_cell(&base().bytes(), None, &[])
        .unwrap()
        .cell;
    let mut header = cell.header().clone();
    header.edition = 9;
    let cell = chart::model::Cell::new(
        header,
        cell.nodes().to_vec(),
        cell.edges().to_vec(),
        cell.sounding_groups().to_vec(),
        cell.features().to_vec(),
    )
    .unwrap();
    charts.add(&cell).unwrap();
    drop(charts);
    let report = dir.compile(&[(BASE, good()), (FIRST, cancel(1))]);
    assert_eq!(outcomes(&report), one(Outcome::Cancelled));
    assert_eq!(dir.stored(), Some((9, 0, None)));
}

#[test]
fn updates_without_their_base_mark_an_older_stored_cell() {
    let dir = Dir::new();
    let second = Some(rename(2, 3, "two").bytes());
    let report = dir.compile(&[(SECOND, second.clone())]);
    assert_eq!(
        outcomes(&report),
        one(Outcome::UpdatesOnly { marked: false })
    );
    dir.compile(&[(BASE, good()), (FIRST, first())]);
    let report = dir.compile(&[(FIRST, first())]);
    assert_eq!(
        outcomes(&report),
        one(Outcome::UpdatesOnly { marked: false })
    );
    assert_eq!(dir.stored(), Some((3, 1, None)));
    let report = dir.compile(&[(SECOND, second)]);
    assert_eq!(
        outcomes(&report),
        one(Outcome::UpdatesOnly { marked: true })
    );
    assert!(report.failed());
    assert_eq!(dir.stored(), Some((3, 1, Some(Staleness::Missing))));
}

#[test]
fn a_file_name_that_leads_out_of_the_set_is_not_read() {
    let dir = Dir::new();
    std::fs::write(dir.0.join("XX5TEST1.000"), base().bytes()).unwrap();
    let outside = dir.0.join("XX5TEST1.000");
    for name in ["../../XX5TEST1.000", outside.to_str().unwrap()] {
        let report = dir.compile(&[(name, None)]);
        assert_eq!(
            outcomes(&report),
            one(Outcome::Refused {
                why: Why::NoFile,
                marked: false
            }),
            "{name}"
        );
    }
    assert_eq!(dir.stored(), None);
}

#[test]
fn the_catalogue_that_lists_itself_is_no_cell() {
    let dir = Dir::new();
    let root = dir.set(&[("CATALOG.031", None), (BASE, good())]);
    let report = compile(&root, &dir.data()).unwrap();
    assert_eq!(outcomes(&report), one(Outcome::Added));
}

#[test]
fn a_folder_without_a_catalogue_is_refused() {
    let dir = Dir::new();
    assert!(matches!(
        compile(&dir.0, &dir.data()),
        Err(CompileError::NoCatalogue)
    ));
    std::fs::write(dir.0.join("CATALOG.031"), b"junk").unwrap();
    assert!(matches!(
        compile(&dir.0, &dir.data()),
        Err(CompileError::Catalogue(_))
    ));
}
