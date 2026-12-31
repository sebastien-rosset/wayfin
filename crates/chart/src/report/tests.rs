//! SPEC-0198, criterion 6, and the lines about the permits of SPEC-0218, criterion 2.

use engine_api::ChartOutcome as O;
use engine_api::{ChartCertificate, ChartPermit, PermitImported, PermitState};
use proptest::prelude::*;

use super::*;

fn outcomes() -> Vec<O> {
    vec![
        O::Added,
        O::Replaced,
        O::Older { marked: true },
        O::Older { marked: false },
        O::Removed,
        O::Cancelled,
        O::Withdrawn,
        O::Refused {
            marked: true,
            why: "a\tb\nc\\d\r".into(),
        },
        O::Refused {
            marked: false,
            why: String::new(),
        },
        O::UpdatesOnly { marked: true },
    ]
}

#[test]
fn every_line_reads_back() {
    let behinds = [
        Staleness::Missing,
        Staleness::Sequence,
        Staleness::Checksum,
        Staleness::Damaged,
        Staleness::OtherCell,
        Staleness::NewEdition,
        Staleness::PermitExpired,
    ];
    let mut lines = vec![
        Line::Done,
        Line::NotASet("no catalogue".into()),
        Line::Store("damaged\n".into()),
    ];
    for (index, outcome) in outcomes().into_iter().enumerate() {
        lines.push(Line::Cell(ChartImported {
            name: format!("US\t{index}"),
            outcome,
            behind: behinds.get(index).map(|&why| Behind { next: 7, why }),
            warnings: vec!["one".into(), String::new()]
                .into_iter()
                .take(index % 3)
                .collect(),
        }));
    }
    lines.extend([
        Line::UserPermit("66B5CBFD".into()),
        Line::Credentials("s63.toml:\tnot TOML".into()),
        Line::NotAPermitFile("no list".into()),
        Line::Certificate(ChartCertificate {
            subject: "CN=a\tb".into(),
            expires: (2040, 12, 31),
            expired: true,
        }),
        Line::NotACertificate("not one".into()),
        Line::Record(PermitImported {
            cell: "XX\n5".into(),
            refused: None,
        }),
        Line::Record(PermitImported {
            cell: String::new(),
            refused: Some("its checksum is not this system's".into()),
        }),
    ]);
    for state in [
        PermitState::Valid,
        PermitState::Expiring,
        PermitState::Expired,
    ] {
        lines.push(Line::Permit(ChartPermit {
            cell: "XX5TEST1".into(),
            server: String::new(),
            expires: (2026, 12, 31),
            state,
        }));
    }
    for line in lines {
        let text = write(&line);
        assert!(!text.contains('\n'), "{text:?}");
        assert_eq!(read(&text), Some(line), "{text:?}");
    }
}

#[test]
fn what_is_not_a_line_is_not_read() {
    for text in [
        "",
        "done\tmore",
        "cell",
        "cell\tA\tadded",
        "cell\tA\tsunk\t0\t\t\t",
        "cell\tA\tadded\t0\t\t7\t",
        "cell\tA\tadded\t0\t\tx\tMissing",
        "cell\tA\tadded\t2\t\t\t",
        "cell\tA\tadded\t0\t\t\t\tbad\\",
    ] {
        assert_eq!(read(text), None, "{text:?}");
    }
}

proptest! {
    #[test]
    fn reading_any_line_does_not_panic(text in "(cell|done|set|store)?[\\t\\\\ntrA0-9a-z]{0,60}") {
        let _ = read(&text);
    }

    #[test]
    fn any_name_and_warning_read_back(name in any::<String>(), warning in any::<String>()) {
        let line = Line::Cell(ChartImported {
            name,
            outcome: O::Added,
            behind: None,
            warnings: vec![warning],
        });
        prop_assert_eq!(read(&write(&line)), Some(line));
    }
}

/// SPEC-0237: a raster chart's line reads back as it was written.
#[test]
fn a_raster_line_reads_back() {
    for scale in [Some(25_000), None] {
        let line = Line::Raster(engine_api::RasterChart {
            number: "1\t2".into(),
            name: "Sound\nand \\ reach".into(),
            scale,
            bounds: engine_api::Area {
                south: 47.9,
                north: 48.100_000_1,
                west: -123.1,
                east: -122.9,
            },
            min_zoom: 9,
            max_zoom: 14,
        });
        assert_eq!(read(&write(&line)), Some(line.clone()));
        assert_eq!(read(&format!("{}\t", write(&line))), None);
    }
    let refused = Line::NotARaster("no\tname".into());
    assert_eq!(read(&write(&refused)), Some(refused));
}
