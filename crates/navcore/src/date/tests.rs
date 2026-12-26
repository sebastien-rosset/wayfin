//! SPEC-0153 criteria 1 to 7, 12 and 13.

use engine_api::{DateSource, Monotonic};

use super::*;

/// The app was built on 2026-12-01.
const BUILT: i64 = 1_796_083_200_000;
/// Some time after that.
const TRUE_TIME: i64 = BUILT + 20 * DAY;
const DAY: i64 = 86_400_000;

fn at(millis: u64) -> Monotonic {
    Monotonic::from_millis(millis)
}

/// Two reports a second apart from one connection, the first at `start` on the monotonic clock.
fn pair(keeper: &mut DateKeeper, zda: bool, satellite: i64, start: u64, computer: i64) {
    let source = if zda { "zda" } else { "gps" };
    keeper.report(0, source, zda, satellite, at(start), Some(computer));
    keeper.report(
        0,
        source,
        zda,
        satellite + 1000,
        at(start + 1000),
        Some(computer + 1000),
    );
}

fn check(keeper: &DateKeeper, now: u64, computer: i64) -> (DateSource, Option<i64>) {
    let date = keeper.date(at(now), Some(computer));
    (date.source, date.millis)
}

#[test]
fn a_clock_before_the_build_and_no_satellites_is_unknown() {
    let keeper = DateKeeper::new(BUILT);
    assert_eq!(check(&keeper, 0, 5000), (DateSource::Unknown, None));
    assert_eq!(keeper.date(at(0), None).source, DateSource::Unknown);
}

#[test]
fn a_clock_after_the_build_is_used_unchecked() {
    let keeper = DateKeeper::new(BUILT);
    assert_eq!(
        check(&keeper, 0, TRUE_TIME),
        (DateSource::ComputerUnchecked, Some(TRUE_TIME))
    );
}

#[test]
fn satellites_replace_a_clock_at_1970_and_run_on() {
    let mut keeper = DateKeeper::new(BUILT);
    pair(&mut keeper, false, TRUE_TIME, 0, 5000);
    assert_eq!(
        check(&keeper, 61_000, 66_000),
        (DateSource::Satellites, Some(TRUE_TIME + 61_000))
    );
    let date = keeper.date(at(61_000), Some(66_000));
    assert_eq!(date.computer_ahead, Some(66_000 - TRUE_TIME - 61_000));
}

#[test]
fn a_clock_three_weeks_behind_is_replaced() {
    let mut keeper = DateKeeper::new(BUILT);
    let behind = TRUE_TIME - 21 * DAY + DAY * 2;
    pair(&mut keeper, false, TRUE_TIME, 0, behind);
    assert_eq!(
        check(&keeper, 1000, behind + 1000),
        (DateSource::Satellites, Some(TRUE_TIME + 1000))
    );
}

#[test]
fn a_clock_within_two_seconds_is_kept() {
    for off in [-2000, -700, 0, 2000] {
        let mut keeper = DateKeeper::new(BUILT);
        pair(&mut keeper, false, TRUE_TIME, 0, TRUE_TIME + off);
        assert_eq!(
            check(&keeper, 5000, TRUE_TIME + off + 5000),
            (DateSource::ComputerChecked, Some(TRUE_TIME + off + 5000)),
            "{off}"
        );
    }
    let mut keeper = DateKeeper::new(BUILT);
    pair(&mut keeper, false, TRUE_TIME, 0, TRUE_TIME + 2001);
    assert_eq!(check(&keeper, 1000, 0).0, DateSource::Satellites);
}

#[test]
fn a_clock_that_is_set_right_is_used_again() {
    let mut keeper = DateKeeper::new(BUILT);
    pair(&mut keeper, false, TRUE_TIME, 0, 0);
    keeper.report(
        0,
        "gps",
        false,
        TRUE_TIME + 2000,
        at(2000),
        Some(TRUE_TIME + 2100),
    );
    assert_eq!(
        check(&keeper, 2000, TRUE_TIME + 2100),
        (DateSource::ComputerChecked, Some(TRUE_TIME + 2100))
    );
}

#[test]
fn one_report_or_two_that_do_not_agree_change_nothing() {
    let mut keeper = DateKeeper::new(BUILT);
    keeper.report(0, "gps", false, TRUE_TIME, at(0), Some(0));
    assert_eq!(check(&keeper, 0, 0).0, DateSource::Unknown);
    // Another connection does not confirm it, nor does the same instant said again.
    keeper.report(1, "gps", false, TRUE_TIME + 1000, at(1000), Some(1000));
    keeper.report(0, "gps", false, TRUE_TIME, at(1000), Some(1000));
    assert_eq!(check(&keeper, 1000, 1000).0, DateSource::Unknown);
    // 4.5 s apart by the receiver, 2 s apart by the monotonic clock: the repeat did not replace it.
    keeper.report(0, "gps", false, TRUE_TIME + 4500, at(2000), Some(2000));
    assert_eq!(check(&keeper, 2000, 2000).0, DateSource::Unknown);
    // These agree with each other.
    keeper.report(0, "gps", false, TRUE_TIME + 5500, at(3000), Some(3000));
    assert_eq!(check(&keeper, 3000, 3000).0, DateSource::Satellites);
}

#[test]
fn a_time_before_the_build_changes_nothing() {
    let mut keeper = DateKeeper::new(BUILT);
    // A week number that has wrapped: 1024 weeks early.
    pair(&mut keeper, false, TRUE_TIME - 7168 * DAY, 0, 0);
    assert_eq!(check(&keeper, 1000, 1000).0, DateSource::Unknown);
}

#[test]
fn a_zda_is_used_until_another_kind_was_accepted() {
    let mut keeper = DateKeeper::new(BUILT);
    pair(&mut keeper, true, TRUE_TIME, 0, 0);
    assert_eq!(
        check(&keeper, 1000, 1000),
        (DateSource::Satellites, Some(TRUE_TIME + 1000))
    );
    pair(&mut keeper, false, TRUE_TIME + DAY, 2000, 0);
    pair(&mut keeper, true, TRUE_TIME + 9 * DAY, 4000, 0);
    assert_eq!(
        check(&keeper, 5000, 0),
        (DateSource::Satellites, Some(TRUE_TIME + DAY + 3000))
    );
}

/// One report of `source` on connection 0.
fn said(keeper: &mut DateKeeper, source: &str, satellite: i64, start: u64) {
    keeper.report(0, source, false, satellite, at(start), Some(0));
}

#[test]
fn devices_that_share_a_connection_do_not_block_each_other() {
    let mut keeper = DateKeeper::new(BUILT);
    said(&mut keeper, "gps", TRUE_TIME, 0);
    said(&mut keeper, "display", TRUE_TIME + 3_600_000, 100);
    // The same instant again, as a second message of the GPS says it.
    said(&mut keeper, "gps", TRUE_TIME, 200);
    said(&mut keeper, "gps", TRUE_TIME + 1000, 1000);
    assert_eq!(
        check(&keeper, 1000, 0),
        (DateSource::Satellites, Some(TRUE_TIME + 1000))
    );
}

#[test]
fn the_date_stays_with_its_source_while_it_is_heard() {
    let mut keeper = DateKeeper::new(BUILT);
    said(&mut keeper, "gps", TRUE_TIME, 0);
    said(&mut keeper, "gps", TRUE_TIME + 1000, 1000);
    said(&mut keeper, "display", TRUE_TIME + DAY, 1100);
    said(&mut keeper, "display", TRUE_TIME + DAY + 1000, 2100);
    assert_eq!(check(&keeper, 2100, 0).1, Some(TRUE_TIME + 2100));
    // The GPS has been silent for more than 10 s.
    said(&mut keeper, "display", TRUE_TIME + DAY + 11_000, 12_100);
    assert_eq!(check(&keeper, 12_100, 0).1, Some(TRUE_TIME + DAY + 11_000));
}

#[test]
fn a_connection_that_is_gone_confirms_nothing() {
    let mut keeper = DateKeeper::new(BUILT);
    said(&mut keeper, "gps", TRUE_TIME, 0);
    keeper.forget(0);
    said(&mut keeper, "gps", TRUE_TIME + 1000, 1000);
    assert_eq!(check(&keeper, 1000, 0).0, DateSource::Unknown);
}
