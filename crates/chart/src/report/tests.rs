//! SPEC-0198, criterion 6.

use engine_api::ChartOutcome as O;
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
