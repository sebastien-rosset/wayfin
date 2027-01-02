//! SPEC-0342, criteria 1 to 3: a subordinate station's turns are its reference's, moved and
//! scaled.

#![allow(clippy::expect_used)]

use envstore::harmonic::{Event, Harmonics, Kind, Offsets, Shift};

const MINUTE: i64 = 60_000;
const DAY: i64 = 86_400_000;
const FROM: i64 = 1_800_000_000_000;

/// One twice-daily constituent: two highs and two lows a day, about a mean level of `mean`.
fn reference(mean: f64) -> Harmonics {
    let mut harmonics = Harmonics::new(mean).expect("a mean");
    assert!(harmonics.add("M2", 1.0, 0.0));
    harmonics
}

fn shift(minutes: i64, value: f64) -> Shift {
    Shift {
        time: minutes * MINUTE,
        value,
    }
}

/// The events of `all` that a day from `FROM` has after each is moved as `moved` says.
fn expected(all: &[Event], moved: impl Fn(usize, Event) -> Option<Event>) -> Vec<Event> {
    let mut events: Vec<Event> = all
        .iter()
        .enumerate()
        .filter_map(|(at, event)| moved(at, *event))
        .filter(|event| (FROM..=FROM + DAY).contains(&event.time))
        .collect();
    events.sort_by_key(|event| event.time);
    events
}

#[test]
fn high_and_low_water_have_their_own_offsets() {
    let harmonics = reference(2.0);
    let all = harmonics
        .highs_and_lows(FROM - 3 * DAY, FROM + 4 * DAY)
        .expect("a span");
    for ratio in [true, false] {
        let offsets = Offsets::Tide {
            high: shift(30, 1.5),
            low: shift(-20, 0.5),
            ratio,
        };
        let found = harmonics
            .subordinate(&offsets, FROM, FROM + DAY)
            .expect("a span");
        let wanted = expected(&all, |_, event| {
            let (time, by) = if event.kind == Kind::High {
                (30 * MINUTE, 1.5)
            } else {
                (-20 * MINUTE, 0.5)
            };
            let value = if ratio {
                event.value * by
            } else {
                event.value + by
            };
            Some(Event {
                time: event.time + time,
                value,
                ..event
            })
        });
        assert!(wanted.len() >= 3);
        assert_eq!(found, wanted);
    }
}

#[test]
fn a_slack_moves_by_what_follows_it() {
    let harmonics = reference(0.0);
    let all = harmonics
        .slacks_and_maxima(FROM - 3 * DAY, FROM + 4 * DAY)
        .expect("a span");
    let offsets = Offsets::Stream {
        before_flood: 10 * MINUTE,
        flood: shift(20, 1.5),
        before_ebb: 40 * MINUTE,
        ebb: shift(50, 0.5),
    };
    let found = harmonics
        .subordinate(&offsets, FROM, FROM + DAY)
        .expect("a span");
    let wanted = expected(&all, |at, event| {
        let (minutes, by) = match event.kind {
            Kind::MaxFlood => (20, 1.5),
            Kind::MaxEbb => (50, 0.5),
            _ => {
                let next = all[at + 1..].iter().find(|next| next.kind != Kind::Slack)?;
                if next.kind == Kind::MaxFlood {
                    (10, 1.0)
                } else {
                    (40, 1.0)
                }
            }
        };
        Some(Event {
            time: event.time + minutes * MINUTE,
            value: event.value * by,
            ..event
        })
    });
    assert!(wanted.iter().filter(|e| e.kind == Kind::Slack).count() >= 3);
    assert_eq!(found, wanted);
}

#[test]
fn a_span_that_is_backwards_or_too_long_has_no_answer() {
    let offsets = Offsets::Tide {
        high: shift(0, 1.0),
        low: shift(0, 1.0),
        ratio: true,
    };
    let harmonics = reference(2.0);
    assert_eq!(harmonics.subordinate(&offsets, FROM, FROM - 1), None);
    assert_eq!(
        harmonics.subordinate(&offsets, FROM, FROM + 400 * DAY),
        None
    );
    assert!(harmonics.subordinate(&offsets, FROM, FROM).is_some());
}
