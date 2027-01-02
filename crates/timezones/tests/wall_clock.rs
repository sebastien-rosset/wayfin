//! SPEC-0293 criteria 3 and 7: which instants a clock of a zone shows a time at.

#![allow(clippy::expect_used)]

use geodesy as _;
use timezones::{BUILT_IN, Shown, ZoneFile};

const ZONE: &str = "America/Los_Angeles";
const HOUR: i64 = 3600;

fn file() -> ZoneFile {
    ZoneFile::read(BUILT_IN).expect("the built-in file reads")
}

/// 2027-01-15T12:00, 2027-07-15T12:00, 2027-03-14T02:30 and 2027-11-07T01:30 as a clock shows
/// them, in seconds since 1970.
const WINTER: i64 = 1_800_014_400;
const SUMMER: i64 = 1_815_652_800;
const SKIPPED: i64 = 1_804_991_400;
const REPEATED: i64 = 1_825_551_000;

#[test]
fn each_side_of_a_change_has_its_offset() {
    let file = file();
    assert_eq!(file.shown(ZONE, WINTER), Some(Shown::Once(-28_800)));
    assert_eq!(file.shown(ZONE, SUMMER), Some(Shown::Once(-25_200)));
}

#[test]
fn a_skipped_and_a_repeated_time_give_both_offsets() {
    let file = file();
    assert_eq!(
        file.shown(ZONE, SKIPPED),
        Some(Shown::Never {
            before: -28_800,
            after: -25_200
        })
    );
    assert_eq!(
        file.shown(ZONE, REPEATED),
        Some(Shown::Twice {
            before: -25_200,
            after: -28_800
        })
    );
    // The first time after the gap, and the first that is not repeated.
    assert_eq!(
        file.shown(ZONE, SKIPPED + HOUR / 2),
        Some(Shown::Once(-25_200))
    );
    assert_eq!(
        file.shown(ZONE, REPEATED + HOUR / 2),
        Some(Shown::Once(-28_800))
    );
}

#[test]
fn an_unknown_zone_or_a_time_out_of_range_has_none() {
    let file = file();
    assert_eq!(file.shown("Nowhere/Else", WINTER), None);
    assert_eq!(file.shown(ZONE, i64::MAX), None);
    assert_eq!(file.shown(ZONE, i64::MIN), None);
}
