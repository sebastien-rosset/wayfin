//! SPEC-0154: the date and time from NMEA 2000.

use super::*;

/// 2023-11-14 22:13:20.5 UTC.
const DAYS: f64 = 19_675.0;
const SECONDS: f64 = 80_000.5;
const MILLIS: i64 = 1_700_000_000_500;

fn timed(pgn: u32) -> Payload {
    let mut p = if pgn == 129_029 {
        gnss()
    } else {
        Payload::new(pgn)
    };
    p.set("date", DAYS).set("time", SECONDS);
    p
}

fn said(p: &Payload) -> Option<Report> {
    reports(p).remove("navigation.datetime")
}

fn value(millis: i64) -> Option<Report> {
    Some(Report::good(Value::Time(millis)))
}

#[test]
fn each_of_the_three_says_the_instant() {
    for pgn in [129_029, 126_992, 129_033] {
        assert_eq!(said(&timed(pgn)), value(MILLIS), "{pgn}");
    }
    let mut offset = timed(129_033);
    offset.set("localOffset", 120.0);
    assert_eq!(said(&offset), value(MILLIS));
}

#[test]
fn without_a_date_or_a_time_or_in_a_leap_second_there_is_no_entry() {
    for pgn in [129_029, 126_992, 129_033] {
        for (date, time) in [
            (None, Some(SECONDS)),
            (Some(DAYS), None),
            (Some(DAYS), Some(86_400.0)),
        ] {
            let mut p = if pgn == 129_029 {
                gnss()
            } else {
                Payload::new(pgn)
            };
            if let Some(date) = date {
                p.set("date", date);
            }
            if let Some(time) = time {
                p.set("time", time);
            }
            assert_eq!(said(&p), None, "{pgn} {date:?} {time:?}");
        }
    }
}

#[test]
fn a_fix_that_is_not_live_voids_the_time_of_its_device() {
    let mut lost = timed(129_029);
    lost.raw("method", 0);
    let mut mapper = Mapper::new(Origin::new("can0"));
    let fix = mapper.entries(&lost.message(), Monotonic::ZERO);
    let system = mapper.entries(&timed(126_992).message(), Monotonic::ZERO);
    for entries in [fix, system] {
        let time = entries
            .iter()
            .find(|e| e.key.path.as_str() == "navigation.datetime")
            .expect("an entry");
        assert_eq!(time.report, Report::NoValidData);
    }
}

#[test]
fn a_local_crystal_clock_is_not_used() {
    let mut p = timed(126_992);
    p.raw("source", 5);
    assert_eq!(said(&p), None);
    p.raw("source", 0);
    assert_eq!(said(&p), value(MILLIS));
}

#[test]
fn the_fix_comes_before_the_system_time_and_that_before_time_and_date() {
    let mut ranks: Vec<(u8, u32)> = ROWS
        .iter()
        .filter(|row| row.path == "navigation.datetime")
        .map(|row| (row.rank, row.pgn))
        .collect();
    ranks.sort_unstable();
    assert_eq!(ranks, [(1, 129_029), (2, 126_992), (3, 129_033)]);
}
