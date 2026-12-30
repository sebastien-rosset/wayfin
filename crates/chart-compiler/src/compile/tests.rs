//! SPEC-0187, criterion 6.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use chart::model::Staleness;
use database::chart::{Charts, Sources};

use super::*;
use crate::s57::tests::build::{catd, file};
use crate::s57::tests::update::{Change, base, change, rename};

mod s100;
mod s63;
mod signatures;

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
const THIRD: &str = "XX5TEST1/XX5TEST1.003";

fn good() -> Option<Vec<u8>> {
    Some(base().bytes())
}

fn first() -> Option<Vec<u8>> {
    Some(rename(1, 2, "one").bytes())
}

fn cancel_of(number: u32) -> Change {
    let mut cancelled = change(number, &[]);
    cancelled.edition = "0";
    cancelled
}

fn cancel(number: u32) -> Option<Vec<u8>> {
    Some(cancel_of(number).bytes())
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
    let dir = Dir::new();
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
    header.issued = (2026, 12, 20);
    let cell = chart::model::Cell::new(
        header,
        cell.nodes().to_vec(),
        cell.edges().to_vec(),
        cell.sounding_groups().to_vec(),
        cell.features().to_vec(),
    )
    .unwrap();
    charts.add(&cell, &Sources::new()).unwrap();
    drop(charts);
    let report = dir.compile(&[(BASE, good()), (FIRST, cancel(1))]);
    assert_eq!(outcomes(&report), one(Outcome::Cancelled));
    assert_eq!(dir.stored(), Some((9, 0, None)));
}

/// An update that the stored cell is not ready for: the one before it is not there.
#[test]
fn updates_without_their_base_mark_an_older_stored_cell() {
    let dir = Dir::new();
    let third = Some(rename(3, 4, "three").bytes());
    let report = dir.compile(&[(THIRD, third.clone())]);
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
    let report = dir.compile(&[(THIRD, third)]);
    assert_eq!(
        outcomes(&report),
        one(Outcome::UpdatesOnly { marked: true })
    );
    assert!(report.failed());
    assert_eq!(dir.stored(), Some((3, 1, Some(Staleness::Sequence))));
}

fn second() -> Option<Vec<u8>> {
    Some(rename(2, 3, "two").bytes())
}

/// The features and kept files of the stored cell.
fn content(dir: &Dir) -> String {
    let charts = Charts::open(&dir.data()).unwrap();
    let features: Vec<_> = (0..)
        .map_while(|place| charts.feature("XX5TEST1", place).unwrap())
        .collect();
    format!("{features:?} {:?}", charts.sources("XX5TEST1").unwrap())
}

/// Criterion 12.
#[test]
fn a_set_of_updates_alone_brings_the_stored_cell_up_to_date() {
    let whole = Dir::new();
    whole.compile(&[(BASE, good()), (FIRST, first()), (SECOND, second())]);
    let dir = Dir::new();
    dir.compile(&[(BASE, good())]);
    for (file, bytes, update) in [(FIRST, first(), 1), (SECOND, second(), 2)] {
        let report = dir.compile(&[(file, bytes)]);
        assert_eq!(outcomes(&report), one(Outcome::Replaced));
        assert!(!report.failed(), "{report:?}");
        assert_eq!(dir.stored(), Some((3, update, None)));
    }
    assert_eq!(content(&dir), content(&whole));
    // Both at once, to a cell that was marked behind for them.
    let dir = Dir::new();
    dir.compile(&[(BASE, good()), (FIRST, None)]);
    let report = dir.compile(&[(FIRST, first()), (SECOND, second())]);
    assert_eq!(outcomes(&report), one(Outcome::Replaced));
    assert!(!report.failed(), "{report:?}");
    assert_eq!(content(&dir), content(&whole));
    // An update that is already held, beside a new one, is passed over.
    let dir = Dir::new();
    dir.compile(&[(BASE, good()), (FIRST, first())]);
    let report = dir.compile(&[(FIRST, first()), (SECOND, second())]);
    assert_eq!(outcomes(&report), one(Outcome::Replaced));
    assert_eq!(content(&dir), content(&whole));
}

/// Criterion 12.
#[test]
fn updates_alone_are_applied_as_far_as_they_follow() {
    let dir = Dir::new();
    dir.compile(&[(BASE, good())]);
    let third = Some(rename(3, 4, "three").bytes());
    let report = dir.compile(&[(FIRST, first()), (THIRD, third.clone())]);
    assert_eq!(outcomes(&report), one(Outcome::Replaced));
    assert!(report.failed());
    assert_eq!(dir.stored(), Some((3, 1, Some(Staleness::Sequence))));
    // The update in between completes it, with the last one again.
    let report = dir.compile(&[(SECOND, second()), (THIRD, third)]);
    assert!(!report.failed(), "{report:?}");
    assert_eq!(dir.stored(), Some((3, 3, None)));
}

/// Criterion 12.
#[test]
fn an_update_alone_that_cannot_be_applied_changes_only_the_mark() {
    for (bad, why) in [
        (Some(b"not an update".to_vec()), Staleness::Damaged),
        (None, Staleness::Missing),
    ] {
        let dir = Dir::new();
        dir.compile(&[(BASE, good()), (FIRST, first())]);
        let before = content(&dir);
        let report = dir.compile(&[(SECOND, bad)]);
        assert_eq!(
            outcomes(&report),
            one(Outcome::UpdatesOnly { marked: true })
        );
        assert_eq!(
            report.cells[0].warnings.is_empty(),
            why == Staleness::Missing
        );
        assert_eq!(dir.stored(), Some((3, 1, Some(why))));
        assert_eq!(content(&dir), before);
    }
}

/// Criterion 12: what stopped the updates is said as for a whole set.
#[test]
fn a_damaged_update_after_good_ones_is_named() {
    let dir = Dir::new();
    dir.compile(&[(BASE, good())]);
    let bad = Some(b"not an update".to_vec());
    let report = dir.compile(&[(FIRST, first()), (SECOND, bad)]);
    assert_eq!(outcomes(&report), one(Outcome::Replaced));
    assert!(!report.cells[0].warnings.is_empty());
    assert_eq!(dir.stored(), Some((3, 1, Some(Staleness::Damaged))));
}

/// Criterion 12.
#[test]
fn a_new_edition_beside_an_update_of_this_one_marks_the_updated_cell() {
    let dir = Dir::new();
    dir.compile(&[(BASE, good())]);
    let mut notice = rename(2, 3, "two");
    notice.edition = "4";
    let report = dir.compile(&[(FIRST, first()), (SECOND, Some(notice.bytes()))]);
    assert_eq!(outcomes(&report), one(Outcome::Replaced));
    assert!(report.failed());
    assert_eq!(dir.stored(), Some((3, 1, Some(Staleness::NewEdition))));
}

/// Criterion 12: damaged kept files mark their cell and do not stop the set.
#[test]
fn damaged_kept_files_leave_the_cell_marked() {
    for sql in [
        "UPDATE source SET bytes = x'00'",
        "DELETE FROM source",
        "UPDATE source SET bytes = (SELECT bytes FROM source WHERE number = 1) WHERE number = 0",
    ] {
        let dir = Dir::new();
        dir.compile(&[(BASE, good()), (FIRST, first())]);
        rusqlite::Connection::open(dir.data().join(database::chart::FILE))
            .unwrap()
            .execute_batch(sql)
            .unwrap();
        let report = dir.compile(&[(SECOND, second())]);
        assert_eq!(
            outcomes(&report),
            one(Outcome::UpdatesOnly { marked: true }),
            "{sql}"
        );
        assert_eq!(dir.stored(), Some((3, 1, Some(Staleness::Damaged))));
    }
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

#[test]
fn updates_of_a_new_edition_alone_mark_the_stored_cell() {
    let dir = Dir::new();
    dir.compile(&[(BASE, good()), (FIRST, first())]);
    let mut newer = rename(1, 2, "four");
    newer.edition = "4";
    let report = dir.compile(&[(FIRST, Some(newer.bytes()))]);
    assert_eq!(
        outcomes(&report),
        one(Outcome::UpdatesOnly { marked: true })
    );
    assert_eq!(dir.stored(), Some((3, 1, Some(Staleness::NewEdition))));
}

#[test]
fn updates_of_an_earlier_edition_alone_mark_nothing() {
    let dir = Dir::new();
    dir.compile(&[(BASE, good())]);
    let mut older = rename(1, 2, "two");
    older.edition = "2";
    let report = dir.compile(&[(FIRST, Some(older.bytes()))]);
    assert_eq!(
        outcomes(&report),
        one(Outcome::UpdatesOnly { marked: false })
    );
    assert_eq!(dir.stored(), Some((3, 0, None)));
}

#[test]
fn a_cancellation_alone_removes_the_cell() {
    let dir = Dir::new();
    dir.compile(&[(BASE, good())]);
    let report = dir.compile(&[(FIRST, cancel(1))]);
    assert_eq!(outcomes(&report), one(Outcome::Removed));
    assert_eq!(dir.stored(), None);
}

#[test]
fn a_mark_from_updates_alone_stays_until_they_are_held() {
    let dir = Dir::new();
    dir.compile(&[(BASE, good()), (FIRST, first())]);
    let third = Some(rename(3, 4, "three").bytes());
    dir.compile(&[(THIRD, third.clone())]);
    let report = dir.compile(&[(BASE, good()), (FIRST, first())]);
    assert_eq!(dir.stored(), Some((3, 1, Some(Staleness::Sequence))));
    assert!(report.failed(), "{report:?}");
    let report = dir.compile(&[
        (BASE, good()),
        (FIRST, first()),
        (SECOND, second()),
        (THIRD, third),
    ]);
    assert_eq!(dir.stored(), Some((3, 3, None)));
    assert!(!report.failed());
}

#[test]
fn another_agency_cannot_cancel_a_cell() {
    let dir = Dir::new();
    dir.compile(&[(BASE, good())]);
    let mut other: Change = cancel_of(1);
    other.agency = 540;
    for files in [
        vec![(FIRST, Some(other.bytes()))],
        vec![(BASE, None), (FIRST, Some(other.bytes()))],
    ] {
        dir.compile(&files);
        assert_eq!(dir.stored().map(|s| (s.0, s.1)), Some((3, 0)));
    }
}

/// Criterion 11: a set from before a cancellation does not bring the cell back.
#[test]
fn an_older_set_does_not_bring_a_cancelled_cell_back() {
    for stored_first in [true, false] {
        let dir = Dir::new();
        if stored_first {
            dir.compile(&[(BASE, good())]);
        }
        dir.compile(&[(BASE, good()), (FIRST, cancel(1))]);
        let report = dir.compile(&[(BASE, good()), (FIRST, first())]);
        assert_eq!(outcomes(&report), one(Outcome::Withdrawn), "{stored_first}");
        assert!(!report.failed());
        assert_eq!(dir.stored(), None);
    }
}

#[test]
fn a_cancellation_without_its_base_is_remembered_too() {
    let dir = Dir::new();
    dir.compile(&[(FIRST, cancel(1))]);
    let report = dir.compile(&[(BASE, good())]);
    assert_eq!(outcomes(&report), one(Outcome::Withdrawn));
    assert_eq!(dir.stored(), None);
}
