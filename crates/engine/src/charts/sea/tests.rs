#![allow(clippy::expect_used)]

use std::path::PathBuf;

use database::tides::{Kept, Term, Tides as Store};
use engine_api::{ChartQueryError, Position, TideKind, TideStation};
use route::water::Tides;

use super::Sea;
use crate::tides::harmonics;

const HOUR: i64 = 3_600_000;

/// A directory with one station whose only constituent is `name`.
fn kept(test: &str, name: &str) -> (PathBuf, Vec<Term>) {
    let data = std::env::temp_dir().join(format!("sea-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).expect("a directory");
    let constituents = vec![Term {
        name: name.to_owned(),
        amplitude: 1.0,
        phase: 0.0,
        line: None,
    }];
    let station = TideStation {
        reference: None,
        id: "T".to_owned(),
        name: "t".to_owned(),
        position: Position::from_degrees(47.0, -122.0).expect("a place"),
        kind: TideKind::Height,
        datum: Some("MLLW".to_owned()),
        attribution: None,
    };
    let station = Kept {
        station,
        mean: 1.0,
        constituents: constituents.clone(),
        high_water: None,
        offsets: None,
    };
    Store::open(&data)
        .expect("a store")
        .put(&[station])
        .expect("kept");
    (data, constituents)
}

// SPEC-0283, criteria 2 and 3
#[test]
fn the_heights_of_a_time_are_looked_at_through_it_and_else_the_bounds() {
    let (data, constituents) = kept("times", "M2");
    let sea = Sea::open(&data).expect("read").expect("a station");
    let tide = harmonics(1.0, &constituents).expect("harmonics");
    // Seven hours hold a high or a low water between their ends.
    for hour in [0, 3, 5, 8, 11] {
        let from = 1_767_225_600_000 + hour * HOUR;
        let to = from + 7 * HOUR + 60_000;
        let minutes = (0..=(to - from) / 60_000).map(|minute| tide.at(from + minute * 60_000));
        let (low, high) = minutes.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), h| {
            (low.min(h), high.max(h))
        });
        let (lowest, highest) = sea.range(0, Some((from, to)));
        assert!((lowest - low).abs() < 0.01, "{lowest} {low}");
        assert!((highest - high).abs() < 0.01, "{highest} {high}");
    }
    let from = 1_767_225_600_000;
    assert_eq!(sea.range(0, None), tide.bounds());
    assert_eq!(sea.range(0, Some((from, from + 49 * HOUR))), tide.bounds());
    assert_eq!(sea.whole(), Ok(()));
    let _ = std::fs::remove_dir_all(&data);
}

// SPEC-0283, criterion 9
#[test]
fn a_station_that_cannot_be_read_refuses_the_check() {
    let (data, _) = kept("unread", "NOT ONE");
    let sea = Sea::open(&data).expect("read").expect("a station");
    sea.range(0, None);
    assert!(matches!(sea.whole(), Err(ChartQueryError::Unreadable(_))));
    let _ = std::fs::remove_dir_all(&data);
}
