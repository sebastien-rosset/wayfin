//! SPEC-0208, criteria 3 to 7: S-100 exchange sets.

use std::path::PathBuf;

use super::*;
use crate::s57::tests::build::{catd, file};
use crate::s57::tests::update::base;
use crate::s101::tests::Built;

const NAME: &str = "101XX00TEST1";
const BASE_57: &str = "XX5TEST1/XX5TEST1.000";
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

#[test]
fn a_withdrawal_holds_whatever_else_the_set_says() {
    // Criterion 6.
    let spelt = || Listed {
        extra: "<purpose>cancelled</purpose>",
        ..listed(BASE, None)
    };
    let barred = Listed {
        extra: "<dataProtection>true</dataProtection>",
        ..listed(BASE, cell("3.0"))
    };
    for other in [vec![barred], vec![listed(BASE, None)], vec![]] {
        let dir = Dir::new();
        compiled(&dir, &[listed(BASE, cell("3.0"))]);
        let mut files = vec![spelt()];
        files.extend(other);
        assert_eq!(only(&compiled(&dir, &files)), Outcome::Removed);
        assert_eq!(stored(&dir), None);
    }
}

#[test]
fn a_cancellation_of_another_cell_removes_nothing() {
    // Criterion 6: the file of one cell, listed as an update of another.
    let dir = Dir::new();
    compiled(&dir, &[listed(BASE, cell("3.0"))]);
    let other = "S-101/DATASET_FILES/101XX00OTHER.001";
    compiled(&dir, &[listed(other, cell("0.1"))]);
    assert_eq!(stored(&dir), Some((3, 0, None)));
}

#[test]
fn compressed_and_undated_cells_are_refused() {
    // Criterion 4.
    let dir = Dir::new();
    let compressed = Listed {
        extra: "<compressionFlag>true</compressionFlag>",
        ..listed(BASE, cell("3.0"))
    };
    assert_eq!(
        only(&compiled(&dir, &[compressed])),
        Outcome::Refused {
            why: Why::Compressed,
            marked: false
        }
    );
    let root = set(&dir, &[]);
    let xml = format!(
        "<S100_ExchangeCatalogue><S100_DatasetDiscoveryMetadata><fileName>{BASE}</fileName>\
         <purpose>cancellation</purpose><productSpecification><productIdentifier>S-101\
         </productIdentifier></productSpecification></S100_DatasetDiscoveryMetadata>\
         </S100_ExchangeCatalogue>"
    );
    std::fs::write(root.join("CATALOG.XML"), xml).unwrap();
    let report = compile(&root, &dir.data()).unwrap();
    assert_eq!(
        only(&report),
        Outcome::Refused {
            why: Why::Undated,
            marked: false
        }
    );
}

#[test]
fn a_combined_set_has_both_kinds_compiled() {
    // Criterion 3.
    let dir = Dir::new();
    let root = set(&dir, &[listed(BASE, cell("3.0"))]);
    let s57 = root.parent().unwrap().join("ENC_ROOT");
    std::fs::create_dir_all(s57.join("XX5TEST1")).unwrap();
    let listed_57 = catd(0, "XX5TEST1\\XX5TEST1.000", "");
    std::fs::write(s57.join("CATALOG.031"), file(&[listed_57])).unwrap();
    std::fs::write(s57.join(BASE_57), base().bytes()).unwrap();
    let report = compile(root.parent().unwrap(), &dir.data()).unwrap();
    let outcomes: Vec<Outcome> = report.cells.iter().map(|c| c.outcome).collect();
    assert_eq!(outcomes, [Outcome::Added, Outcome::Added], "{report:?}");
}

#[test]
fn a_support_file_named_by_uri_is_kept() {
    // Criterion 1, and the files of the cell.
    let mut built = Built::new();
    built.feature(
        1,
        "LandArea",
        &[("fileReference", 1, 0, "file::NOTE.TXT")],
        &[],
    );
    let dir = Dir::new();
    let root = set(&dir, &[listed(BASE, Some(built.bytes()))]);
    std::fs::create_dir_all(root.join("S-101/SUPPORT_FILES")).unwrap();
    std::fs::write(root.join("S-101/SUPPORT_FILES/NOTE.TXT"), b"note").unwrap();
    let catalogue = std::fs::read_to_string(root.join("CATALOG.XML"))
        .unwrap()
        .replace(
            "</S100_ExchangeCatalogue>",
            "<S100_SupportFileDiscoveryMetadata>\
             <fileName>file:/S-101/SUPPORT_FILES/NOTE.TXT</fileName>\
             </S100_SupportFileDiscoveryMetadata></S100_ExchangeCatalogue>",
        );
    std::fs::write(root.join("CATALOG.XML"), catalogue).unwrap();
    compile(&root, &dir.data()).unwrap();
    let kept = || {
        Charts::open(&dir.data())
            .unwrap()
            .file(NAME, "file::NOTE.TXT")
            .unwrap()
    };
    assert_eq!(kept().as_deref(), Some(&b"note"[..]));
    // Criterion 8: and compressed.
    let catalogue = std::fs::read_to_string(root.join("CATALOG.XML"))
        .unwrap()
        .replace(
            "NOTE.TXT</fileName>",
            "NOTE.TXT</fileName><compressionFlag>true</compressionFlag>",
        );
    std::fs::write(root.join("CATALOG.XML"), catalogue).unwrap();
    let packed = crate::s100::archive::tests::zipped("NOTE.TXT", b"new note", 8);
    std::fs::write(root.join("S-101/SUPPORT_FILES/NOTE.TXT"), packed).unwrap();
    compile(&root, &dir.data()).unwrap();
    assert_eq!(kept().as_deref(), Some(&b"new note"[..]));
    // The largest file that is kept, stored, so its archive is larger than it.
    let largest = vec![b'x'; database::chart::MAX_FILE];
    let packed = crate::s100::archive::tests::zipped("NOTE.TXT", &largest, 0);
    std::fs::write(root.join("S-101/SUPPORT_FILES/NOTE.TXT"), packed).unwrap();
    compile(&root, &dir.data()).unwrap();
    assert_eq!(kept(), Some(largest));
}

#[test]
fn a_cancellation_with_records_and_a_withdrawal_of_nothing() {
    // Criteria 4 and 6: an edition 0 file that also changes records cancels nothing.
    let dir = Dir::new();
    compiled(&dir, &[listed(BASE, cell("3.0"))]);
    let mut built = Built::new();
    built.edition = "0.1";
    built.feature(1, "LandArea", &[], &[]);
    compiled(&dir, &[listed(UPDATE, Some(built.bytes()))]);
    assert!(stored(&dir).is_some());

    // A withdrawal of a cell that is not held says so; an update beside it is still looked at.
    let withdrawn = || Listed {
        extra: "<purpose>cancellation</purpose>",
        ..listed(BASE, None)
    };
    let empty = Dir::new();
    assert_eq!(only(&compiled(&empty, &[withdrawn()])), Outcome::Cancelled);
    let report = compiled(&empty, &[withdrawn(), listed(UPDATE, cell("3.1"))]);
    assert_eq!(only(&report), Outcome::UpdatesOnly { marked: false });

    // A file whose number is not three digits is no dataset of a cell.
    let report = compiled(&empty, &[listed("S-101/DATASET_FILES/X.abc", None)]);
    assert_eq!(
        only(&report),
        Outcome::Refused {
            why: Why::Product,
            marked: false
        }
    );
}

#[test]
fn a_compressed_cell_and_its_update_are_added() {
    // Criterion 8.
    use crate::s100::archive::tests::zipped;
    let compressed = |file, edition| Listed {
        extra: "<compressionFlag>true</compressionFlag>",
        ..listed(file, cell(edition).map(|bytes| zipped("x", &bytes, 8)))
    };
    let dir = Dir::new();
    let report = compiled(&dir, &[compressed(BASE, "3.0"), compressed(UPDATE, "3.1")]);
    assert_eq!(only(&report), Outcome::Added);
    assert_eq!(stored(&dir), Some((3, 1, None)));
    // An update that does not unpack is missing.
    let broken = Listed {
        extra: "<compressionFlag>true</compressionFlag>",
        ..listed(UPDATE, cell("3.1"))
    };
    let report = compiled(&dir, &[compressed(BASE, "4.0"), broken]);
    assert_eq!(only(&report), Outcome::Replaced);
    assert_eq!(stored(&dir), Some((4, 0, Some(Staleness::Missing))));
}

#[test]
fn a_compressed_cell_that_is_not_there_has_no_file() {
    // Criterion 4.
    let dir = Dir::new();
    let compressed = Listed {
        extra: "<compressionFlag>true</compressionFlag>",
        ..listed(BASE, None)
    };
    assert_eq!(
        only(&compiled(&dir, &[compressed])),
        Outcome::Refused {
            why: Why::NoFile,
            marked: false
        }
    );
}

#[test]
fn the_updates_of_a_cell_are_held_to_a_size_together() {
    // Criterion 10.
    use crate::s100::archive::tests::zipped;
    use crate::s100::signature::Judged;
    let dir = Dir::new();
    let packed = |name: &str, size| {
        std::fs::write(dir.0.join(name), zipped(name, &vec![b'x'; size], 8)).unwrap();
        super::super::Listed {
            file: name.to_owned(),
            checksum: None,
            compressed: true,
            judged: Judged::default(),
            opened: None,
        }
    };
    let plain = |name: &str, size| {
        std::fs::write(dir.0.join(name), vec![b'x'; size]).unwrap();
        super::super::Listed {
            file: name.to_owned(),
            checksum: None,
            compressed: false,
            judged: Judged::default(),
            opened: None,
        }
    };
    let sizes = |updates: &[super::super::Listed], most| -> Vec<Option<usize>> {
        read_updates(&dir.0, (1..).zip(updates), most)
            .into_iter()
            .map(|(_, bytes, _)| bytes.map(|b| b.len()))
            .collect()
    };
    for listed in [
        &packed as &dyn Fn(&str, usize) -> super::super::Listed,
        &plain,
    ] {
        let updates = [listed("a", 60), listed("b", 60), listed("c", 10)];
        assert_eq!(sizes(&updates, 130), [Some(60), Some(60), Some(10)]);
        assert_eq!(sizes(&updates, 120), [Some(60), Some(60), None]);
        // What is left after one that is not held may still hold a small one.
        assert_eq!(sizes(&updates, 100), [Some(60), None, Some(10)]);
    }
}
