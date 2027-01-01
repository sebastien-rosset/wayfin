//! SPEC-0300, against the high and low waters, slacks and maxima that NOAA publishes.

#![allow(clippy::expect_used, clippy::panic)]

use envstore::harmonic::{Event, Harmonics, Kind};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;

fn harmonics(text: &str) -> Harmonics {
    let mut lines = text.lines().map(|line| line.split(' ').collect::<Vec<_>>());
    let number = |word: &str| word.parse::<f64>().expect("a number");
    let mean = lines.next().expect("the mean");
    let mut harmonics = Harmonics::new(number(mean[1])).expect("a mean");
    for words in lines.filter(|words| words[0] != "at") {
        let phase = number(words[2]).to_radians();
        assert!(harmonics.add(words[0], number(words[1]), phase));
    }
    harmonics
}

/// NOAA's runs of days, and its events.
fn published(text: &str) -> (Vec<(i64, i64)>, Vec<Event>) {
    let (mut runs, mut events) = (Vec::new(), Vec::new());
    for line in text.lines() {
        let words: Vec<_> = line.split(' ').collect();
        let first: i64 = words[1].parse().expect("a time");
        let kind = match words[0] {
            "days" => {
                runs.push((first, words[2].parse().expect("a time")));
                continue;
            }
            "high" => Kind::High,
            "low" => Kind::Low,
            "slack" => Kind::Slack,
            "flood" => Kind::MaxFlood,
            "ebb" => Kind::MaxEbb,
            other => panic!("{other}"),
        };
        events.push(Event {
            time: first,
            kind,
            value: words[2].parse().expect("a value"),
        });
    }
    (runs, events)
}

/// NOAA's events without the weakest points between two floods or two ebbs.
fn maxima_only(events: &[Event]) -> Vec<Event> {
    let weak = |at: usize| {
        let this = events[at];
        let stronger = |other: Option<&Event>| {
            other.is_some_and(|o| o.kind == this.kind && o.value.abs() > this.value.abs())
        };
        this.kind != Kind::Slack
            && stronger(at.checked_sub(1).and_then(|before| events.get(before)))
            && stronger(events.get(at + 1))
    };
    (0..events.len())
        .filter(|&at| !weak(at))
        .map(|at| events[at])
        .collect()
}

/// Without what NOAA lists at some weak points of a stream and not at others: a second maximum
/// under 0.12 m/s beside a stronger one of the same direction, and a slack where the stream does
/// not pass zero.
fn compared(events: &[Event]) -> Vec<Event> {
    let second = |at: usize| {
        let this = events[at];
        let stronger = |o: &Event| o.kind == this.kind && o.value.abs() > this.value.abs();
        this.kind != Kind::Slack
            && this.value.abs() < 0.12
            && (events[..at].last().is_some_and(stronger)
                || events.get(at + 1).is_some_and(stronger))
    };
    (0..events.len())
        .filter(|&at| !second(at))
        .map(|at| events[at])
        .filter(|e| e.kind != Kind::Slack || e.value.abs() < 0.01)
        .collect()
}

/// Every published event has one of ours like it, and ours has no other.
fn agree(
    published: &[Event],
    runs: &[(i64, i64)],
    ours: impl Fn(i64, i64) -> Vec<Event>,
    near: i64,
    off: f64,
) {
    assert!(!runs.is_empty() && published.len() > 20);
    let like = |a: &Event, b: &Event| {
        a.kind == b.kind && (a.time - b.time).abs() <= near && (a.value - b.value).abs() <= off
    };
    for &(from, to) in runs {
        let found = ours(from - HOUR, to + HOUR);
        for noaa in published.iter().filter(|e| (from..to).contains(&e.time)) {
            assert!(found.iter().any(|e| like(e, noaa)), "not found: {noaa:?}");
        }
        // NOAA's list is cut at midnight, and ours may be a quarter of an hour from its.
        for event in &found {
            if (from + HOUR..to - HOUR).contains(&event.time) {
                assert!(
                    published.iter().any(|e| like(e, event)),
                    "not NOAA's: {event:?}"
                );
            }
        }
    }
}

const HEIGHTS: [(&str, &str); 4] = [
    (
        include_str!("data/tides/9447130.txt"),
        include_str!("data/tides/9447130-events.txt"),
    ),
    (
        include_str!("data/tides/9414290.txt"),
        include_str!("data/tides/9414290-events.txt"),
    ),
    (
        include_str!("data/tides/8443970.txt"),
        include_str!("data/tides/8443970-events.txt"),
    ),
    (
        include_str!("data/tides/8761724.txt"),
        include_str!("data/tides/8761724-events.txt"),
    ),
];

// SPEC-0300, criterion 1
#[test]
fn high_and_low_waters_agree_with_noaas() {
    for (constants, events) in HEIGHTS {
        let station = harmonics(constants);
        let (runs, noaa) = published(events);
        let ours = |from, to| station.highs_and_lows(from, to).expect("a span");
        agree(&noaa, &runs, ours, 15 * MINUTE, 0.03);
    }
}

// SPEC-0300, criterion 2
#[test]
fn slacks_and_maxima_agree_with_noaas() {
    let station = harmonics(include_str!("data/tides/PUG1515.txt"));
    let (runs, noaa) = published(include_str!("data/tides/PUG1515-events.txt"));
    let ours = |from, to| compared(&station.slacks_and_maxima(from, to).expect("a span"));
    let maxima = maxima_only(&noaa);
    assert!(maxima.len() < noaa.len(), "the data has a weak point");
    agree(&compared(&maxima), &runs, ours, 15 * MINUTE, 0.05);
}

// SPEC-0300, criterion 3
#[test]
fn a_span_gives_what_is_in_it_in_order() {
    let station = harmonics(include_str!("data/tides/9414290.txt"));
    let all = station.highs_and_lows(0, 240 * HOUR).expect("a span");
    assert!(all.windows(2).all(|pair| pair[0].time < pair[1].time));
    assert!(all.iter().all(|e| (0..=240 * HOUR).contains(&e.time)));
    // An event's own instant is a span, and halves give what the whole gives.
    let first = all[0];
    assert_eq!(
        station.highs_and_lows(first.time, first.time),
        Some(vec![first])
    );
    let mut halves = station.highs_and_lows(0, first.time).expect("a span");
    halves.extend(
        station
            .highs_and_lows(first.time + 1, 240 * HOUR)
            .expect("a span"),
    );
    assert_eq!(halves, all);
}

// SPEC-0300, criterion 4
#[test]
fn a_span_that_is_backwards_or_too_long_is_refused() {
    const YEAR: i64 = 366 * 24 * HOUR;
    let station = harmonics(include_str!("data/tides/PUG1515.txt"));
    for (from, to) in [(1, 0), (0, YEAR + 1), (i64::MIN, i64::MAX)] {
        assert_eq!(station.highs_and_lows(from, to), None);
        assert_eq!(station.slacks_and_maxima(from, to), None);
    }
    assert!(station.slacks_and_maxima(0, YEAR).expect("a year").len() > 2000);
    // The ends of time, and a station whose water does not move.
    for at in [i64::MIN, i64::MAX - YEAR] {
        assert!(
            station
                .slacks_and_maxima(at, at.saturating_add(YEAR))
                .is_some()
        );
    }
    let still = Harmonics::new(0.0).expect("a mean");
    assert_eq!(still.highs_and_lows(0, YEAR), Some(Vec::new()));
    assert_eq!(still.slacks_and_maxima(0, YEAR), Some(Vec::new()));
}

/// A station with this mean and these small constituents.
fn weak(mean: f64, constituents: &[(&str, f64)]) -> Harmonics {
    let mut harmonics = Harmonics::new(mean).expect("a mean");
    for &(name, amplitude) in constituents {
        assert!(harmonics.add(name, amplitude, 0.0));
    }
    harmonics
}

/// A microtidal water: its turns are about a centimetre apart.
const SMALL: [(&str, f64); 4] = [
    ("M2", 0.003),
    ("K1", 0.0027),
    ("O1", 0.0021),
    ("M4", 0.0018),
];

// SPEC-0300, criterion 3
#[test]
fn a_span_asked_day_by_day_gives_what_the_whole_gives() {
    const DAY: i64 = 24 * HOUR;
    let stream = harmonics(include_str!("data/tides/PUG1515.txt"));
    for station in [weak(1.0, &SMALL), weak(0.0, &SMALL), stream] {
        type Events = fn(&Harmonics, i64, i64) -> Option<Vec<Event>>;
        for events in [
            Harmonics::highs_and_lows as Events,
            Harmonics::slacks_and_maxima,
        ] {
            let whole = events(&station, 0, 30 * DAY - 1).expect("a span");
            let days: Vec<_> = (0..30)
                .flat_map(|day| events(&station, day * DAY, (day + 1) * DAY - 1).expect("a span"))
                .collect();
            assert_eq!(days, whole);
        }
    }
}

// SPEC-0300, criterion 7
#[test]
fn wiggles_are_not_events() {
    const MONTH: i64 = 30 * 24 * HOUR;
    let heights = weak(1.0, &SMALL).highs_and_lows(0, MONTH).expect("a span");
    assert!(!heights.is_empty());
    // Events a day or less apart are a high and a low that differ; where the water hardly moves for
    // longer, none is listed between.
    for pair in heights.windows(2) {
        if pair[1].time - pair[0].time <= 24 * HOUR {
            assert!(pair[0].kind != pair[1].kind, "{pair:?}");
            assert!((pair[0].value - pair[1].value).abs() >= 0.01, "{pair:?}");
        }
    }
    // Water that moves less than a wiggle, and a stream that does.
    let still = weak(0.0, &[("M2", 0.0015), ("K1", 0.001)]);
    assert_eq!(still.highs_and_lows(0, MONTH), Some(Vec::new()));
    assert_eq!(still.slacks_and_maxima(0, MONTH), Some(Vec::new()));
}

// SPEC-0300, criterion 2
#[test]
fn a_stream_that_does_not_turn_has_no_slack() {
    let stream = weak(1.0, &[("M2", 0.5)]);
    let events = stream.slacks_and_maxima(0, 10 * 24 * HOUR).expect("a span");
    assert!(events.len() > 15);
    assert!(
        events.iter().all(|e| e.kind == Kind::MaxFlood),
        "{events:?}"
    );
}

const SECOND: i64 = 1_000;

/// The events of a span found the slow way, from the prediction every minute, as the spec words
/// them: a turn stands out where the water goes 0.01 from it on both sides within 24 hours before
/// it goes beyond it, and a slack where the stream reaches 0.005 each way.
fn slowly(station: &Harmonics, from: i64, to: i64, stream: bool) -> Vec<(i64, Kind)> {
    const DAY: i64 = 24 * HOUR;
    let first = from - DAY - HOUR;
    let values: Vec<f64> = (0..=(to + DAY + HOUR - first) / MINUTE)
        .map(|n| station.at(first + n * MINUTE))
        .collect();
    let within = (DAY / MINUTE) as usize;
    let moves = |side: &mut dyn Iterator<Item = &f64>, value: f64, sign: f64| {
        for other in side.take(within) {
            if (value - other) * sign >= 0.01 {
                return true;
            }
            if (value - other) * sign < 0.0 {
                return false;
            }
        }
        false
    };
    let mut events = Vec::new();
    for at in 1..values.len() - 1 {
        let (last, value, next) = (values[at - 1], values[at], values[at + 1]);
        let time = first + at as i64 * MINUTE;
        if !(from..=to).contains(&time) {
            continue;
        }
        if stream && (value < 0.0) != (next < 0.0) {
            let strong = |v: &&f64| v.abs() >= 0.005;
            let before = values[..=at]
                .windows(2)
                .rev()
                .take(within)
                .enumerate()
                .find_map(|(back, pair)| {
                    let crossed = back > 0 && (pair[0] < 0.0) != (pair[1] < 0.0);
                    (crossed || pair[1].abs() >= 0.005).then_some((crossed, pair[1]))
                });
            let after = values[at + 1..].iter().take(within).find(strong);
            if before.zip(after).is_some_and(|((crossed, before), after)| {
                !crossed && (before < 0.0) != (*after < 0.0)
            }) {
                events.push((time, Kind::Slack));
            }
        }
        for (sign, kind) in [
            (1.0, if stream { Kind::MaxFlood } else { Kind::High }),
            (-1.0, if stream { Kind::MaxEbb } else { Kind::Low }),
        ] {
            let turns = (value - last) * sign > 0.0 && (value - next) * sign >= 0.0;
            let listed = !stream || value * sign > 0.0;
            if turns
                && listed
                && moves(&mut values[..at].iter().rev(), value, sign)
                && moves(&mut values[at + 1..].iter(), value, sign)
            {
                events.push((time, kind));
            }
        }
    }
    events
}

// SPEC-0300, criteria 2, 3 and 7
#[test]
fn the_events_are_those_of_the_prediction_looked_at_every_minute() {
    const DAYS: i64 = 24 * HOUR;
    let from = 1_767_225_600_000;
    let to = from + 40 * DAYS;
    let stations = [
        harmonics(include_str!("data/tides/PUG1515.txt")),
        harmonics(include_str!("data/tides/8761724.txt")),
        weak(1.0, &SMALL),
        weak(0.0, &SMALL),
        weak(0.004, &SMALL),
        weak(0.0, &[("M2", 0.006), ("K1", 0.004), ("M4", 0.003)]),
    ];
    for (n, station) in stations.iter().enumerate() {
        for stream in [false, true] {
            let events = if stream {
                station.slacks_and_maxima(from, to)
            } else {
                station.highs_and_lows(from, to)
            }
            .expect("a span");
            let slow = slowly(station, from, to, stream);
            assert_eq!(
                events.len(),
                slow.len(),
                "station {n} stream {stream}: {events:?} {slow:?}"
            );
            for (event, (time, kind)) in events.iter().zip(slow) {
                assert_eq!(event.kind, kind, "station {n}: {event:?}");
                // A flat top has no sharp time.
                assert!(
                    (event.time - time).abs() <= 3 * MINUTE,
                    "station {n}: {event:?} {time}"
                );
            }
        }
    }
}

// SPEC-0300, criteria 1 and 2
#[test]
fn a_turn_is_found_to_a_few_seconds() {
    let station = harmonics(include_str!("data/tides/PUG1515.txt"));
    let events = station
        .slacks_and_maxima(0, 30 * 24 * HOUR)
        .expect("a span");
    assert!(events.len() > 200);
    for event in events {
        let (before, here, after) = (
            station.at(event.time - 5 * SECOND),
            station.at(event.time),
            station.at(event.time + 5 * SECOND),
        );
        assert!((here - event.value).abs() < 1e-12, "{event:?}");
        match event.kind {
            Kind::MaxFlood => assert!(here > before && here > after, "{event:?}"),
            Kind::MaxEbb => assert!(here < before && here < after, "{event:?}"),
            _ => assert!((before < 0.0) != (after < 0.0), "{event:?}"),
        }
    }
}
