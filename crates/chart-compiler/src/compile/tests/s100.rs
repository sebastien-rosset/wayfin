//! SPEC-0208, criteria 3 to 7: S-100 exchange sets.

use std::path::PathBuf;

use super::*;
use crate::s101::tests::Built;

const NAME: &str = "101XX00TEST1";
const BASE: &str = "S-101/DATASET_FILES/101XX00TEST1.000";
const UPDATE: &str = "S-101/DATASET_FILES/101XX00TEST1.001";

/// A dataset as listed, with its file if it is there.
struct Listed {
    file: &'static str,
    product: &'static str,
    extra: &'static str,
    bytes: Option<Vec<u8>>,
}

fn listed(file: &'static str, bytes: Option<Vec<u8>>) -> Listed {
    Listed {
        file,
        product: "S-101",
        extra: "",
        bytes,
    }
}

/// A cell of the edition and update.
fn cell(edition: &'static str) -> Option<Vec<u8>> {
    let mut built = Built::new();
    built.edition = edition;
    Some(built.bytes())
}

fn set(dir: &Dir, files: &[Listed]) -> PathBuf {
    let root = dir.0.join("set/S100_ROOT");
    let _ = std::fs::remove_dir_all(dir.0.join("set"));
    std::fs::create_dir_all(root.join("S-101/DATASET_FILES")).unwrap();
    let datasets: String = files
        .iter()
        .map(|f| {
            format!(
                "<S100_DatasetDiscoveryMetadata><fileName>{}</fileName>\
                 <issueDate>2026-04-01</issueDate><productSpecification><productIdentifier>{}\
                 </productIdentifier></productSpecification>{}</S100_DatasetDiscoveryMetadata>",
                f.file, f.product, f.extra
            )
        })
        .collect();
    let xml = format!("<S100_ExchangeCatalogue>{datasets}</S100_ExchangeCatalogue>");
    std::fs::write(root.join("CATALOG.XML"), xml).unwrap();
    for file in files {
        if let Some(bytes) = &file.bytes {
            std::fs::write(root.join(file.file), bytes).unwrap();
        }
    }
    root
}

fn compiled(dir: &Dir, files: &[Listed]) -> Report {
    compile(&set(dir, files), &dir.data()).unwrap()
}

fn stored(dir: &Dir) -> Option<(u32, u32, Option<Staleness>)> {
    Charts::open(&dir.data())
        .unwrap()
        .header(NAME)
        .unwrap()
        .map(|h| (h.edition, h.update, h.behind.map(|b| b.why)))
}

fn only(report: &Report) -> Outcome {
    assert_eq!(report.cells.len(), 1, "{report:?}");
    report.cells[0].outcome
}

#[test]
fn a_cell_is_added_with_its_updates_and_later_brought_up_to_date() {
    // Criterion 3.
    let dir = Dir::new();
    let report = compiled(&dir, &[listed(BASE, cell("3.0"))]);
    assert_eq!(only(&report), Outcome::Added);
    assert_eq!(report.cells[0].name, NAME);
    assert_eq!(stored(&dir), Some((3, 0, None)));
    // The folder above the root will do, and a set may hold the update alone.
    let root = set(&dir, &[listed(UPDATE, cell("3.1"))]);
    let report = compile(root.parent().unwrap(), &dir.data()).unwrap();
    assert_eq!(only(&report), Outcome::Replaced);
    assert_eq!(stored(&dir), Some((3, 1, None)));
    let report = compiled(
        &dir,
        &[listed(BASE, cell("4.0")), listed(UPDATE, cell("4.1"))],
    );
    assert_eq!(only(&report), Outcome::Replaced);
    assert_eq!(stored(&dir), Some((4, 1, None)));
}

#[test]
fn what_cannot_be_read_is_refused_or_leaves_the_cell_behind() {
    // Criteria 4 and 5.
    let dir = Dir::new();
    compiled(&dir, &[listed(BASE, cell("3.0"))]);
    let encrypted = |file| Listed {
        extra: "<dataProtection>true</dataProtection>",
        ..listed(file, cell("3.1"))
    };
    let report = compiled(&dir, &[listed(BASE, cell("3.0")), encrypted(UPDATE)]);
    assert_eq!(only(&report), Outcome::Replaced);
    assert_eq!(stored(&dir), Some((3, 0, Some(Staleness::Missing))));
    let report = compiled(&dir, &[encrypted(BASE)]);
    assert_eq!(
        only(&report),
        Outcome::Refused {
            why: Why::Protected,
            marked: true
        }
    );
    let report = compiled(
        &dir,
        &[Listed {
            product: "S-102",
            ..listed("S-102/DATASET_FILES/102XX00TEST.h5", None)
        }],
    );
    assert_eq!(
        only(&report),
        Outcome::Refused {
            why: Why::Product,
            marked: false
        }
    );
}

#[test]
fn a_withdrawn_cell_is_removed_with_or_without_a_file() {
    // Criterion 6.
    let withdrawn = Listed {
        extra: "<purpose>cancellation</purpose>",
        ..listed(BASE, None)
    };
    for files in [vec![withdrawn], vec![listed(UPDATE, cell("0.1"))]] {
        let dir = Dir::new();
        compiled(&dir, &[listed(BASE, cell("3.0"))]);
        assert_eq!(only(&compiled(&dir, &files)), Outcome::Removed);
        assert_eq!(stored(&dir), None);
    }
}
