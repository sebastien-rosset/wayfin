//! SPEC-0148 criteria 2 to 5, 13 and 14. Criterion 1 (NOAA's test values) is in
//! `tests/magnetic.rs`, with the published files.

use proptest::prelude::*;

use super::*;
use crate::{Angle, Distance, Leg, Position, geodesic};

/// A coefficient file of degree 12 where every term not given is zero.
fn file(epoch: f64, terms: &[(usize, usize, f64, f64)]) -> String {
    let mut text = format!("    {epoch:.1}            TEST-MODEL     01/01/2025\n");
    for n in 1..=12 {
        for m in 0..=n {
            let (g, h) = terms
                .iter()
                .find(|t| t.0 == n && t.1 == m)
                .map_or((0.0, 0.0), |t| (t.2, t.3));
            text.push_str(&format!("{n:3}{m:3} {g:10.1} {h:10.1} 0.0 0.0\n"));
        }
    }
    text.push_str(&format!("{}\n{}\n", "9".repeat(48), "9".repeat(48)));
    text
}

fn model(terms: &[(usize, usize, f64, f64)]) -> Model {
    Model::read(file(2025.0, terms).as_bytes()).unwrap()
}

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).unwrap()
}

fn date(year: f64) -> Date {
    Date::from_year(year).unwrap()
}

/// A dipole tilted toward 60 degrees west, of about the strength of the Earth's.
const TILTED: [(usize, usize, f64, f64); 2] = [(1, 0, -29_000.0, 0.0), (1, 1, -1_500.0, 4_500.0)];

/// The dipole's north pole on the sphere: the direction of `-(g11, h11, g10)`.
fn dipole_pole() -> Position {
    let (x, y, z): (f64, f64, f64) = (1_500.0, -4_500.0, 29_000.0);
    at(z.atan2(x.hypot(y)).to_degrees(), y.atan2(x).to_degrees())
}

/// The great circle azimuth on a sphere, which is where a centred dipole points a compass.
fn spherical_azimuth(from: Position, to: Position) -> f64 {
    let (a, b) = (from.latitude_radians(), to.latitude_radians());
    let dl = to.longitude_radians() - from.longitude_radians();
    (dl.sin() * b.cos()).atan2(a.cos() * b.sin() - a.sin() * b.cos() * dl.cos())
}

// Criterion 1, on a field with a known answer: on the equator a tilted dipole points a compass at
// the dipole's pole.
#[test]
fn a_tilted_dipole_points_at_its_pole() {
    let model = model(&TILTED);
    for longitude in [-170.0, -90.0, -30.0, 0.0, 45.0, 120.0] {
        let place = at(0.0, longitude);
        let found = model
            .variation(place, Distance::ZERO, date(2025.0))
            .unwrap();
        let expected = spherical_azimuth(place, dipole_pole());
        assert!(
            (found.variation.radians() - expected).abs() < 1e-9,
            "{longitude}: {} {}",
            found.variation.degrees(),
            expected.to_degrees()
        );
    }
}

// Criterion 1: terms of degree 2 have the sign and the normalisation of the model.
#[test]
fn a_quadrupole_term_has_its_known_field_on_the_equator() {
    // On the equator at longitude 0 a g21 term adds nothing north and, east, -(a/r)^4 h21 sqrt(3) x,
    // which is zero there; an h22 term adds -(a/r)^4 2 h22 sqrt(3)/2 east.
    let model = model(&[(1, 0, -29_000.0, 0.0), (2, 2, 0.0, 1_000.0)]);
    let found = model
        .variation(at(0.0, 0.0), Distance::ZERO, date(2025.0))
        .unwrap();
    let ratio: f64 = 6_371_200.0 / 6_378_137.0;
    let north = 29_000.0 * ratio.powi(3);
    let east = -3.0_f64.sqrt() * 1_000.0 * ratio.powi(4);
    assert!((found.variation.radians() - east.atan2(north)).abs() < 1e-9);
    assert!((found.horizontal_intensity - north.hypot(east) * 1e-9).abs() < 1e-12);
}

// Criterion 2.
#[test]
fn a_model_holds_for_five_years_from_its_epoch() {
    let model = model(&TILTED);
    let place = at(10.0, 20.0);
    let get = |year| model.variation(place, Distance::ZERO, date(year));
    assert_eq!(get(2024.999), Err(NoVariation::BeforeEpoch));
    assert!(!get(2025.0).unwrap().out_of_date);
    assert!(!get(2029.999).unwrap().out_of_date);
    assert!(get(2030.001).unwrap().out_of_date);
    assert_eq!(model.valid_until(), 2030.0);
}

// Criterion 3.
#[test]
fn a_weak_horizontal_field_is_marked_and_then_refused() {
    for (strength, expected) in [
        (1_990.0, None),
        (2_010.0, Some(true)),
        (5_990.0, Some(true)),
        (6_010.0, Some(false)),
    ] {
        // On the equator the horizontal field of an axial dipole is g10 times (a/r)^3.
        let g10 = -strength / (6_371_200.0_f64 / 6_378_137.0).powi(3);
        let found =
            model(&[(1, 0, g10, 0.0)]).variation(at(0.0, 0.0), Distance::ZERO, date(2026.0));
        match expected {
            None => assert_eq!(found, Err(NoVariation::Blackout), "{strength}"),
            Some(unreliable) => {
                assert_eq!(found.unwrap().compass_unreliable, unreliable, "{strength}")
            }
        }
    }
}

// Criterion 4.
#[test]
fn the_uncertainty_follows_the_horizontal_field() {
    let g10 = -20_000.0 / (6_371_200.0_f64 / 6_378_137.0).powi(3);
    // The file holds one decimal, so the field is 20000 nT within 0.1.
    let found = model(&[(1, 0, g10, 0.0)])
        .variation(at(0.0, 0.0), Distance::ZERO, date(2026.0))
        .unwrap();
    assert!((found.uncertainty.degrees() - 0.375).abs() < 0.001);
}

// Criterion 5.
#[test]
fn a_bad_coefficient_file_is_refused() {
    let good = file(2025.0, &TILTED);
    assert_eq!(Model::read(good.as_bytes()).unwrap().name(), "TEST-MODEL");
    assert_eq!(Model::read(good.as_bytes()).unwrap().epoch(), 2025.0);
    let lines: Vec<&str> = good.lines().collect();
    let without = |skip: usize| {
        let mut kept = lines.clone();
        kept.remove(skip);
        kept.join("\n")
    };
    let changed = |line: usize, to: &str| {
        let mut kept = lines.clone();
        kept[line] = to;
        kept.join("\n")
    };
    let bad = [
        String::new(),
        lines[..40].join("\n"),
        without(5),
        changed(5, lines[4]),
        changed(3, "  2  0 one two three four"),
        changed(3, "  2  0 NaN 0.0 0.0 0.0"),
        changed(3, "  2  0 inf 0.0 0.0 0.0"),
        changed(3, " 13  0 1.0 0.0 0.0 0.0"),
        changed(3, "  2  3 1.0 0.0 0.0 0.0"),
        changed(0, "no header"),
        changed(0, "    NaN  TEST 01/01/2025"),
    ];
    for text in bad {
        assert!(Model::read(text.as_bytes()).is_err(), "{text:.80}");
    }
    assert!(Model::read(&[0xff, 0xfe, 0x00]).is_err());
}

#[test]
fn a_date_is_the_year_and_the_part_of_it_gone() {
    assert_eq!(Date::from_day(2025, 1, 1).unwrap().year(), 2025.0);
    assert!((Date::from_day(2028, 7, 2).unwrap().year() - (2028.0 + 183.0 / 366.0)).abs() < 1e-12);
    assert!(Date::from_day(2025, 2, 29).is_none());
    assert!(Date::from_day(2025, 13, 1).is_none());
    assert!(Date::from_year(f64::NAN).is_none());
    // 2026-07-02T12:00:00Z is half way through 2026.
    assert!((Date::from_unix_seconds(1_782_993_600).year() - 2026.5).abs() < 1e-9);
}

#[test]
fn a_count_of_seconds_beyond_all_dates_is_still_a_date() {
    assert!(Date::from_unix_seconds(i64::MAX).year() > 10_000.0);
    assert!(Date::from_unix_seconds(i64::MIN).year() < -10_000.0);
}

// Criterion 14.
#[test]
fn a_leg_has_a_true_and_a_magnetic_course_at_each_distance() {
    let model = model(&TILTED);
    let leg = Leg::geodesic(at(40.0, -70.0), at(50.0, -5.0));
    let length = leg.length().metres();
    let mut seen = Vec::new();
    for part in [0.0, 0.5, 1.0] {
        let course = model
            .course_at(
                &leg,
                Distance::from_metres(length * part),
                Distance::ZERO,
                date(2026.0),
            )
            .unwrap();
        let magnetic = course.magnetic.unwrap();
        let variation = model
            .variation(course.position, Distance::ZERO, date(2026.0))
            .unwrap();
        assert_eq!(magnetic.variation, variation);
        let expected =
            (course.true_course.degrees() - variation.variation.degrees()).rem_euclid(360.0);
        assert!((magnetic.course.degrees() - expected).abs() < 1e-9);
        seen.push(course);
    }
    let first = geodesic::inverse(leg.start(), leg.end())
        .initial_azimuth
        .degrees();
    assert!((seen[0].true_course.degrees() - first.rem_euclid(360.0)).abs() < 1e-9);
    // A great circle's course changes along it.
    assert!((seen[2].true_course.degrees() - seen[0].true_course.degrees()).abs() > 10.0);
    let past = Distance::from_metres(length + 1.0);
    let before = Distance::from_metres(-1.0);
    for distance in [past, before, Distance::from_metres(f64::NAN)] {
        assert_eq!(
            model.course_at(&leg, distance, Distance::ZERO, date(2026.0)),
            Err(NoCourse::OffTheLeg)
        );
    }
    // With no variation there is still a true course.
    let old = model
        .course_at(&leg, Distance::ZERO, Distance::ZERO, date(2000.0))
        .unwrap();
    assert_eq!(old.magnetic, Err(NoVariation::BeforeEpoch));
    let still = Leg::rhumb_line(at(1.0, 1.0), at(1.0, 1.0));
    assert_eq!(
        model.course_at(&still, Distance::ZERO, Distance::ZERO, date(2026.0)),
        Err(NoCourse::NoLength)
    );
}

proptest! {
    // Criteria 5 and 13: any place gives a finite answer or a reason, the same each time.
    #[test]
    fn every_place_has_a_finite_answer(latitude in -90.0..=90.0, longitude in -180.0..=180.0,
                                       height in -1_000.0..100_000.0, year in 2025.0..2035.0) {
        let model = model(&TILTED);
        let get = || model.variation(at(latitude, longitude), Distance::from_metres(height), date(year));
        if let Ok(found) = get() {
            prop_assert!(found.variation.radians().abs() <= std::f64::consts::PI);
            prop_assert!(found.uncertainty > Angle::ZERO && found.uncertainty.radians().is_finite());
        }
        prop_assert_eq!(get(), get());
    }

    #[test]
    fn no_text_panics_the_reader(text in "\\PC*") {
        let _ = Model::read(text.as_bytes());
    }
}

// Criterion 1.
#[test]
fn every_published_test_value_of_the_model_is_met() {
    let model = Model::built_in().unwrap();
    assert_eq!((model.name(), model.epoch()), ("WMM-2025", 2025.0));
    let values = include_str!("../../data/WMM2025_TestValues.txt");
    let mut checked = 0;
    for line in values.lines().filter(|line| !line.starts_with('#')) {
        let v: Vec<f64> = line
            .split_whitespace()
            .map(|w| w.parse().unwrap())
            .collect();
        let (year, height, place) = (v[0], v[1] * 1000.0, at(v[2], v[3]));
        let (declination, horizontal) = (v[4], v[6]);
        // The field itself, also where the zone rules give no variation.
        let (north, east) = model.horizontal(place, height, year - 2025.0);
        assert!((north.hypot(east) - horizontal).abs() < 1.0, "{line}");
        assert!(
            (east.atan2(north).to_degrees() - declination).abs() <= 0.01,
            "{line}"
        );
        let given = model.variation(place, Distance::from_metres(height), date(year));
        if horizontal < 2000.0 {
            assert_eq!(given, Err(NoVariation::Blackout), "{line}");
        } else {
            let given = given.unwrap();
            assert!(
                (given.variation.degrees() - declination).abs() <= 0.01,
                "{line}"
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 100);
}

fn high_resolution() -> Model {
    Model::read(include_bytes!("../../data/WMMHR.COF")).unwrap()
}

// Criterion 15.
#[test]
fn every_published_test_value_of_the_high_resolution_model_is_met() {
    let model = high_resolution();
    assert_eq!((model.name(), model.degree()), ("WMMHR-2025", 133));
    let values = include_str!("../../data/WMMHR2025_TEST_VALUES.txt");
    let mut checked = 0;
    for line in values
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
    {
        // Date, height, latitude, longitude, X, Y, Z, H, F, inclination, declination, ...
        let v: Vec<f64> = line
            .split_whitespace()
            .map(|w| w.parse().unwrap())
            .collect();
        let (north, east) = model.horizontal(at(v[2], v[3]), v[1] * 1000.0, v[0] - 2025.0);
        assert!(
            (north - v[4]).abs() < 1.0 && (east - v[5]).abs() < 1.0,
            "{line}: {north} {east}"
        );
        assert!(
            (east.atan2(north).to_degrees() - v[10]).abs() <= 0.01,
            "{line}"
        );
        checked += 1;
    }
    assert_eq!(checked, 12);
}

// Criterion 15: each degree has its own published uncertainty.
#[test]
fn the_uncertainty_is_that_of_the_model_read() {
    let place = at(48.0, -5.0);
    for (model, fixed, over) in [
        (Model::built_in().unwrap(), 0.26, 5_417.0),
        (high_resolution(), 0.25, 5_205.0),
    ] {
        let found = model
            .variation(place, Distance::ZERO, date(2026.0))
            .unwrap();
        let h = found.horizontal_intensity * 1e9;
        assert!((found.uncertainty.degrees() - f64::hypot(fixed, over / h)).abs() < 1e-9);
    }
}

#[test]
fn a_degree_no_published_model_has_is_refused() {
    let good = file(2025.0, &TILTED);
    let mut text: String = good
        .lines()
        .filter(|line| !line.starts_with("9999"))
        .map(|line| format!("{line}\n"))
        .collect();
    for m in 0..=13 {
        text.push_str(&format!("13 {m} 0 0 0 0\n"));
    }
    text.push_str("999999\n");
    assert_eq!(Model::read(text.as_bytes()), Err(ModelError::Degree(13)));
}

// Criterion 17.
#[test]
fn the_model_of_a_date_is_the_latest_not_after_it() {
    let of = |epoch| Model::read(file(epoch, &TILTED).as_bytes()).unwrap();
    let models = [2025.0, 2015.0, 2020.0]
        .into_iter()
        .fold(Models::default(), |models, epoch| models.with(of(epoch)));
    for (year, epoch) in [
        (2017.0, 2015.0),
        (2019.999, 2015.0),
        (2020.0, 2020.0),
        (2024.9, 2020.0),
        (2031.0, 2025.0),
        // Before them all, the earliest, which gives no variation there.
        (2010.0, 2015.0),
    ] {
        let found = models.on(date(year)).unwrap();
        assert_eq!(found.epoch(), epoch, "{year}");
    }
    assert!(Models::default().on(date(2026.0)).is_none());
}

#[test]
fn of_two_models_of_one_epoch_the_one_added_last_answers() {
    let other = file(2025.0, &TILTED).replace("TEST-MODEL", "OTHER-MODEL");
    let models = Models::default()
        .with(model(&TILTED))
        .with(Model::read(other.as_bytes()).unwrap());
    assert_eq!(models.on(date(2026.0)).unwrap().name(), "OTHER-MODEL");
}

// Criterion 17: NOAA's published values of the earlier models.
#[test]
fn a_date_of_an_earlier_year_meets_the_published_values_of_its_model() {
    let models = Models::built_in().unwrap();
    // Of each file: its values, how many, and the columns of H and the declination.
    let published = [
        (
            include_str!("../../data/WMM2015v2_TEST_VALUES.txt"),
            12,
            7,
            10,
        ),
        (
            include_str!("../../data/WMM2020_TEST_VALUES.txt"),
            100,
            6,
            4,
        ),
    ];
    for (values, count, h, d) in published {
        let mut checked = 0;
        for line in values
            .lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        {
            let v: Vec<f64> = line
                .split_whitespace()
                .map(|w| w.parse().unwrap())
                .collect();
            let longitude = if v[3] > 180.0 { v[3] - 360.0 } else { v[3] };
            let height = Distance::from_metres(v[1] * 1000.0);
            let model = models.on(date(v[0])).unwrap();
            assert!(
                model.epoch() <= v[0] && v[0] < model.valid_until(),
                "{line}"
            );
            let given = model.variation(at(v[2], longitude), height, date(v[0]));
            if v[h] < 2000.0 {
                assert_eq!(given, Err(NoVariation::Blackout), "{line}");
            } else {
                let given = given.unwrap();
                assert!(
                    (given.variation.degrees() - v[d]).abs() <= 0.01,
                    "{line}: {}",
                    given.variation.degrees()
                );
                assert!(
                    (given.horizontal_intensity * 1e9 - v[h]).abs() < 1.0,
                    "{line}"
                );
                assert!(!given.out_of_date, "{line}");
            }
            checked += 1;
        }
        assert_eq!(checked, count);
    }
    let before = models.on(date(2014.0)).unwrap();
    assert_eq!(
        before.variation(at(40.0, -30.0), Distance::ZERO, date(2014.0)),
        Err(NoVariation::BeforeEpoch)
    );
}

// Criterion 17: each model has the error figures NOAA published for it.
#[test]
fn an_earlier_model_has_its_own_uncertainty() {
    let models = Models::built_in().unwrap();
    for (year, fixed, over) in [
        (2017.0, 0.23, 5430.0),
        (2022.0, 0.26, 5625.0),
        (2027.0, 0.26, 5417.0),
    ] {
        let model = models.on(date(year)).unwrap();
        let found = model
            .variation(at(40.0, -30.0), Distance::ZERO, date(year))
            .unwrap();
        let horizontal = found.horizontal_intensity * 1e9;
        let expected = f64::hypot(fixed, over / horizontal);
        assert!(
            (found.uncertainty.degrees() - expected).abs() < 1e-12,
            "{year}"
        );
    }
}

// SPEC-0174 criterion 4.
#[test]
fn a_model_is_older_by_its_epoch_then_by_its_release_date() {
    let released = |epoch: f64, date: &str| {
        let text = file(epoch, &[]).replace("01/01/2025", date);
        Model::read(text.as_bytes()).unwrap()
    };
    let first = released(2025.0, "11/13/2024");
    assert!(released(2020.0, "12/10/2025").older_than(&first));
    assert!(!released(2030.0, "01/01/2020").older_than(&first));
    // Year, then month, then day.
    for earlier in ["12/31/2023", "10/30/2024", "11/12/2024"] {
        assert!(released(2025.0, earlier).older_than(&first), "{earlier}");
    }
    for not_earlier in ["11/13/2024", "01/01/2025", "soon"] {
        assert!(
            !released(2025.0, not_earlier).older_than(&first),
            "{not_earlier}"
        );
    }
    assert!(!first.older_than(&released(2025.0, "soon")));
    // The two degrees are released on their own days: only their epochs are compared.
    let high = Model::read(include_bytes!("../../data/WMMHR.COF")).unwrap();
    assert!(!released(2025.0, "01/01/2020").older_than(&high));
    assert!(released(2020.0, "12/10/2019").older_than(&high));
}

// SPEC-0148 criterion 16.
#[test]
fn a_coarser_model_of_an_epoch_does_not_displace_a_finer_one() {
    let high = Model::read(include_bytes!("../../data/WMMHR.COF")).unwrap();
    let models = Models::default()
        .with(high)
        .with(Model::built_in().unwrap());
    assert_eq!(models.on(date(2026.0)).unwrap().degree(), 133);
}

// SPEC-0148 criterion 6: what a later release of its epoch and degree takes the place of.
#[test]
fn a_model_is_superseded_by_a_later_release_of_its_epoch_and_degree_only() {
    let of = |epoch: &str, released: &str| {
        let text = include_str!("../../data/WMM.COF")
            .replacen("2025.0", epoch, 1)
            .replacen("11/13/2024", released, 1);
        Model::read(text.as_bytes()).unwrap()
    };
    let held = of("2025.0", "11/13/2024");
    assert_eq!(held.released(), Some((2024, 11, 13)));
    assert_eq!(of("2025.0", "-").released(), None);
    let models = Models::default().with(held);
    assert!(models.supersedes(&of("2025.0", "11/12/2024")));
    assert!(!models.supersedes(&of("2025.0", "11/13/2024")));
    assert!(!models.supersedes(&of("2025.0", "11/14/2024")));
    // Another epoch: older, but not of the years this one has.
    assert!(!models.supersedes(&of("2020.0", "11/12/2024")));
    // Another degree of the same epoch.
    let high = Model::read(include_bytes!("../../data/WMMHR.COF")).unwrap();
    assert!(
        !Models::default()
            .with(high)
            .supersedes(&of("2025.0", "11/12/2024"))
    );
}
