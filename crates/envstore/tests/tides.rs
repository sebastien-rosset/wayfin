//! SPEC-0255, against the constants and the predictions NOAA publishes.

#![allow(clippy::expect_used)]

use envstore::harmonic::{Harmonics, Line, doodson, speed};

struct Station {
    harmonics: Harmonics,
    speeds: Vec<(String, f64)>,
    predicted: Vec<(i64, f64)>,
}

fn station(text: &str) -> Station {
    let mut lines = text.lines().map(|line| line.split(' ').collect::<Vec<_>>());
    let number = |word: &str| word.parse::<f64>().expect("a number");
    let mean = lines.next().expect("the mean");
    let mut harmonics = Harmonics::new(number(mean[1])).expect("a mean");
    let (mut speeds, mut predicted) = (Vec::new(), Vec::new());
    for words in lines {
        if words[0] == "at" {
            predicted.push((words[1].parse().expect("a time"), number(words[2])));
        } else {
            let phase = number(words[2]).to_radians();
            assert!(
                harmonics.add(words[0], number(words[1]), phase),
                "{words:?}"
            );
            if let Some(speed) = words.get(3) {
                speeds.push((words[0].to_owned(), number(speed)));
            }
        }
    }
    Station {
        harmonics,
        speeds,
        predicted,
    }
}

const HEIGHTS: [&str; 4] = [
    include_str!("data/tides/9447130.txt"),
    include_str!("data/tides/9414290.txt"),
    include_str!("data/tides/8443970.txt"),
    include_str!("data/tides/8761724.txt"),
];

/// The furthest a station's prediction is from NOAA's.
fn worst(station: &Station) -> f64 {
    assert!(station.predicted.len() > 250);
    station
        .predicted
        .iter()
        .map(|&(time, value)| (station.harmonics.at(time) - value).abs())
        .fold(0.0, f64::max)
}

// SPEC-0255, criterion 1
#[test]
fn each_constituent_has_noaas_speed() {
    let mut seen = std::collections::BTreeSet::new();
    for text in HEIGHTS {
        for (name, noaa) in station(text).speeds {
            let ours = speed(&name).expect("known");
            assert!((ours - noaa).abs() < 1e-5, "{name}: {ours} not {noaa}");
            seen.insert(name);
        }
    }
    // The stations between them use nearly all.
    assert!(seen.len() >= 35, "{}", seen.len());
    // The two no station here has.
    for (name, noaa) in [("MM", 0.544_374_7), ("MSF", 1.015_895_8)] {
        let ours = speed(name).expect("known");
        assert!((ours - noaa).abs() < 1e-5, "{name}: {ours} not {noaa}");
    }
    for name in "M2 S2 N2 K1 M4 O1 M6 MK3 S4 MN4 NU2 S6 MU2 2N2 OO1 LAM2 S1 M1 J1 MM SSA SA MSF \
                 MF RHO Q1 T2 R2 2Q1 P1 2SM2 M3 L2 2MK3 K2 M8 MS4"
        .split_whitespace()
    {
        assert!(speed(name).is_some(), "{name}");
    }
}

// SPEC-0255, criterion 2
#[test]
fn heights_agree_with_noaas_predictions() {
    for text in HEIGHTS {
        let off = worst(&station(text));
        assert!(off < 0.03, "{off} m");
    }
}

// SPEC-0255, criterion 3
#[test]
fn streams_agree_with_noaas_predictions() {
    let off = worst(&station(include_str!("data/tides/PUG1515.txt")));
    assert!(off < 0.05, "{off} m/s");
}

// SPEC-0255, criterion 4
#[test]
fn what_is_not_known_is_refused() {
    for mean in [f64::NAN, f64::INFINITY, 101.0] {
        assert_eq!(Harmonics::new(mean), None, "{mean}");
    }
    let mut harmonics = Harmonics::new(1.5).expect("a mean");
    for (name, amplitude, phase) in [
        ("M7", 1.0, 0.0),
        ("", 1.0, 0.0),
        ("M2", f64::NAN, 0.0),
        ("M2", f64::MAX, 0.0),
        ("M2", 1.0, f64::INFINITY),
    ] {
        assert!(!harmonics.add(name, amplitude, phase), "{name}");
    }
    assert!((harmonics.at(0) - 1.5).abs() < 1e-12);
    assert_eq!(speed("M7"), None);
    // A constituent once, and any finite phase and any time give a height.
    assert!(harmonics.add("M2", 1.0, 1e307));
    assert!(!harmonics.add("M2", 1.0, 0.0));
    for time in [i64::MIN, 0, i64::MAX] {
        assert!(harmonics.at(time).is_finite(), "{time}");
    }
}

// SPEC-0257, criterion 2
#[test]
fn a_defined_line_is_predicted_as_the_one_it_names() {
    let line = |doodson, members: &[(&str, f64)]| Line {
        doodson,
        members: members.iter().map(|&(n, f)| (n.to_owned(), f)).collect(),
    };
    let height = |harmonics: &Harmonics| harmonics.at(1_700_000_000_000);
    // N2 and M4 by their lines: Doodson numbers and the members whose corrections they take.
    for (name, defined) in [
        ("N2", line([2, -1, 0, 1, 0, 0, 0], &[("M2", 1.0)])),
        ("M4", line([4, 0, 0, 0, 0, 0, 0], &[("M2", 2.0)])),
    ] {
        let (mut named, mut own) = (
            Harmonics::new(0.0).expect("a mean"),
            Harmonics::new(0.0).expect("a mean"),
        );
        assert!(named.add(name, 1.0, 0.3));
        assert!(own.add_line("X", &defined, 1.0, 0.3), "{name}");
        assert!(!own.add_line("X", &defined, 1.0, 0.3));
        assert!((height(&named) - height(&own)).abs() < 1e-9, "{name}");
    }
    let mut harmonics = Harmonics::new(0.0).expect("a mean");
    for refused in [
        line([2, 0, 0, 0, 1, 0, 0], &[]),
        line([2, 0, 0, 0, 0, 0, 0], &[("nothing", 1.0)]),
        line([2, 0, 0, 0, 0, 0, 0], &[("M2", f64::NAN)]),
        line([i8::MIN, i8::MAX, i8::MIN, 0, 0, 0, 0], &[]),
    ] {
        assert!(!harmonics.add_line("X", &refused, 1.0, 0.0), "{refused:?}");
    }
}

// SPEC-0257, criterion 2
#[test]
fn a_line_has_the_numbers_and_the_limits_it_says() {
    // Doodson's numbers of constituents, as tables give them.
    for (name, numbers) in [
        ("M2", [2, 0, 0, 0, 0, 0, 0]),
        ("N2", [2, -1, 0, 1, 0, 0, 0]),
        ("S2", [2, 2, -2, 0, 0, 0, 0]),
        ("T2", [2, 2, -3, 0, 0, 1, 0]),
        ("O1", [1, -1, 0, 0, 0, 0, 1]),
    ] {
        assert_eq!(doodson(name), Some(numbers), "{name}");
    }
    assert_eq!(doodson("M7"), None);
    let line = |members: usize, times: f64| Line {
        doodson: [2, 0, 0, 0, 0, 0, 0],
        members: vec![("M2".to_owned(), times); members],
    };
    let mut harmonics = Harmonics::new(0.0).expect("a mean");
    assert!(harmonics.add_line("A", &line(16, 16.0), 1.0, 0.0));
    assert!(!harmonics.add_line("B", &line(17, 1.0), 1.0, 0.0));
    assert!(!harmonics.add_line("C", &line(1, -16.5), 1.0, 0.0));
}

// SPEC-0283, criteria 2 and 5
#[test]
fn the_bounds_are_the_mean_and_the_largest_that_each_constituent_gets() {
    // Over the 18.6 years of the node, M2 is from 0.963 to 1.038 of its amplitude and K2 from
    // 0.748 to 1.317 (Schureman, table 14).
    let mut one = Harmonics::new(2.0).expect("a mean");
    assert!(one.add("M2", 1.0, 0.0));
    let (low, high) = one.bounds();
    assert!((1.036..1.039).contains(&(high - 2.0)), "{high}");
    assert!((low + high - 4.0).abs() < 1e-9, "{low} {high}");

    let mut two = Harmonics::new(-1.0).expect("a mean");
    assert!(two.add("M2", -1.0, 0.0));
    assert!(two.add("K2", 0.5, 1.0));
    let (low, high) = two.bounds();
    assert!((1.69..1.70).contains(&(high + 1.0)), "{high}");
    assert!((low + high + 2.0).abs() < 1e-9, "{low} {high}");
    // Every height of 19 years is within them, and the highest comes near.
    let start = 1_767_225_600_000_i64;
    let highest = (0..19 * 365 * 24)
        .map(|hour| two.at(start + hour * 3_600_000))
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(highest <= high && highest > high - 0.1, "{highest} {high}");
}
