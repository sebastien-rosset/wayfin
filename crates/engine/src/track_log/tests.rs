//! SPEC-0166, criteria 1 to 4: when a point is added.

use std::time::Duration;

use engine_api::Monotonic;
use geodesy::Position;

use super::Pace;

fn at(seconds: u64) -> Monotonic {
    Monotonic::from_millis(seconds * 1000)
}

fn here() -> Option<Position> {
    Position::from_degrees(48.0, -4.0).ok()
}

/// The seconds at which a point is added, and whether it starts a segment.
fn added(pace: &mut Pace, seconds: impl IntoIterator<Item = (u64, bool)>) -> Vec<(u64, bool)> {
    seconds
        .into_iter()
        .filter_map(|(second, fresh)| {
            let position = here().filter(|_| fresh);
            pace.due(position, false, at(second))
                .map(|(_, new)| (second, new))
        })
        .collect()
}

#[test]
fn a_point_an_interval() {
    let mut pace = Pace::new(Duration::from_secs(30));
    let every_second = (0..=65).map(|s| (s, true));
    assert_eq!(
        added(&mut pace, every_second),
        [(0, true), (30, false), (60, false)]
    );
}

#[test]
fn a_time_without_a_position_starts_a_segment() {
    let mut pace = Pace::new(Duration::from_secs(30));
    assert_eq!(added(&mut pace, [(0, true)]), [(0, true)]);
    // Lost and found again within the interval: still one point an interval.
    let lost = [
        (5, false),
        (10, true),
        (30, true),
        (60, true),
        (61, false),
        (300, true),
    ];
    assert_eq!(
        added(&mut pace, lost),
        [(30, true), (60, false), (300, true)]
    );
}

#[test]
fn a_replayed_log_adds_nothing() {
    let mut pace = Pace::new(Duration::from_secs(30));
    assert_eq!(pace.due(here(), true, at(0)), None);
    assert_eq!(pace.due(here(), true, at(100)), None);
}

// SPEC-0167, criteria 1 and 4.
#[test]
fn a_moment_comes_with_a_point_and_alone_while_there_is_no_position() {
    let mut pace = Pace::new(Duration::from_secs(30));
    let mut moments = Vec::new();
    for second in 0..=130 {
        let position = here().filter(|_| second < 40);
        let point = pace.due(position, false, at(second)).is_some();
        if pace.moment_due(position.is_some(), point, at(second)) {
            moments.push(second);
            pace.moment_taken(at(second));
        }
    }
    assert_eq!(moments, [0, 30, 60, 90, 120]);
}
