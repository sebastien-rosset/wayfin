//! SPEC-0220: GRIB2 files of published forecasts into the forecasts of a data directory.

#![allow(clippy::expect_used, clippy::panic)]

use std::f64::consts::TAU;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use engine_api::{
    Amount, ForecastChange, ForecastError, ForecastQuality, ForecastRead, ForecastSample, Measure,
    ModelRun, Position, Sampled, Source, When,
};

const HOUR: i64 = 3_600_000;
/// 2026-12-29T00:00:00Z, the run of the test files.
const RUN: i64 = 1_798_502_400_000;
const VALID: i64 = RUN + 24 * HOUR;
const GFS: ModelRun = ModelRun {
    centre: 7,
    process: 96,
    run: RUN,
    member: None,
};

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("engine-forecast-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("directory");
    path
}

fn file(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ingest/tests/grib2")
        .join(name);
    std::fs::read(path).expect("test file")
}

/// What ecCodes reads in each message of a file: latitude, longitude and value of each point.
fn expected(name: &str) -> Vec<Vec<(f64, f64, Option<f64>)>> {
    let text = String::from_utf8(file(&format!("{name}.expected"))).expect("text");
    text.split("message ")
        .skip(1)
        .map(|block| {
            block
                .lines()
                .skip(1)
                .map(|line| {
                    let mut words = line.split(' ');
                    let mut number = || words.next().expect("a word");
                    let latitude = number().parse().expect("latitude");
                    let longitude: f64 = number().parse().expect("longitude");
                    let longitude = if longitude > 180.0 {
                        longitude - 360.0
                    } else {
                        longitude
                    };
                    (latitude, longitude, number().parse().ok())
                })
                .collect()
        })
        .collect()
}

/// How far a value may be from the file's: a part in 65,534 of the range of the whole field, which
/// is no less than that of its chunk, and the nearest 32-bit float.
fn allowed(points: &[(f64, f64, Option<f64>)]) -> f64 {
    let values = points.iter().filter_map(|p| p.2);
    let low = values.clone().fold(f64::INFINITY, f64::min);
    let high = values.fold(f64::NEG_INFINITY, f64::max);
    (high - low) / 65_534.0 + high.abs().max(low.abs()) * f64::from(f32::EPSILON)
}

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("position")
}

fn value(sample: &ForecastSample, measure: Measure) -> Sampled {
    *sample
        .values
        .iter()
        .find(|v| v.measure == measure)
        .unwrap_or_else(|| panic!("no {measure:?}: {sample:?}"))
}

/// SPEC-0220, criteria 1, 2 and 6: the file's values at every point, after opening again.
#[test]
fn an_imported_forecast_gives_the_files_values_when_opened_again() {
    let data = directory("values");
    let mut forecasts = engine::forecasts(&data).expect("open");
    let done = forecasts.import(&file("gfs-atmos.grib2")).expect("import");
    assert_eq!(
        (done.added, done.replaced, done.unchanged, done.skipped),
        (4, 0, 0, 0)
    );
    drop(forecasts);

    let forecasts = engine::forecasts(&data).expect("open");
    let listed = forecasts.datasets().expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(done.datasets, [listed[0].id]);
    assert_eq!(listed[0].source, GFS.into());
    assert_eq!(
        listed[0].measures,
        [Measure::Wind, Measure::Gust, Measure::Pressure]
    );
    assert_eq!((listed[0].first, listed[0].last), (VALID, VALID));

    let messages = expected("gfs-atmos");
    let [u, v, gust, pressure] = &messages[..] else {
        panic!("four messages");
    };
    let places: Vec<(Position, i64)> = u.iter().map(|p| (at(p.0, p.1), VALID)).collect();
    assert_eq!(places.len(), 169);
    // The age is against the computer's clock, so the test has to read it too.
    #[allow(clippy::disallowed_methods)]
    let now = || {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock");
        i64::try_from(since.as_millis()).expect("time")
    };
    let before = now();
    let answers = forecasts.sample(&whens(&places)).expect("sample");
    let after = now();
    assert_eq!(answers.len(), places.len());
    for (index, answer) in answers.iter().enumerate() {
        assert_eq!(answer.len(), 1, "point {index}");
        let sample = &answer[0];
        assert_eq!(
            (sample.dataset, sample.source.clone()),
            (listed[0].id, GFS.into())
        );
        assert!((before - RUN..=after - RUN).contains(&sample.age));
        for (measure, points) in [(Measure::Gust, gust), (Measure::Pressure, pressure)] {
            let got = value(sample, measure);
            assert_eq!(got.quality, ForecastQuality::Exact);
            let Some(Amount::Number(number)) = got.amount else {
                panic!("point {index}: {got:?}");
            };
            let want = points[index].2.expect("a value");
            assert!(
                (number - want).abs() <= allowed(points),
                "{measure:?} {index}: {number} {want}"
            );
        }
        let Some(Amount::Wind { speed, from }) = value(sample, Measure::Wind).amount else {
            panic!("point {index}: {sample:?}");
        };
        assert!((0.0..TAU).contains(&from), "{from}");
        let east = -speed * from.sin();
        let north = -speed * from.cos();
        assert!((east - u[index].2.expect("u")).abs() <= allowed(u) + 1e-9);
        assert!((north - v[index].2.expect("v")).abs() <= allowed(v) + 1e-9);
    }
}

/// SPEC-0220, criteria 3 and 4: waves, with their land, and a gust over the hour before its time.
#[test]
fn land_is_missing_and_a_gust_holds_for_its_hour() {
    let data = directory("waves");
    let mut forecasts = engine::forecasts(&data).expect("open");
    for name in ["gfs-wave.grib2", "ecmwf-atmos.grib2"] {
        forecasts.import(&file(name)).expect("import");
    }
    let answers = forecasts
        .sample(&[
            (at(37.0, -122.0), When::Utc(VALID)),
            (at(38.5, -123.5), When::Utc(VALID - HOUR / 2)),
        ])
        .expect("sample");
    // Land in the wave model.
    let waves = answers[0]
        .iter()
        .find(|s| matches!(&s.source, Source::Model(m) if m.process == 11))
        .expect("the waves");
    let height = value(waves, Measure::WaveHeight);
    assert_eq!(
        (height.quality, height.amount),
        (ForecastQuality::Missing, None)
    );
    // Half an hour before the only step: the wind has no value, the gust of that hour has.
    let ecmwf = answers[1]
        .iter()
        .find(|s| matches!(&s.source, Source::Model(m) if m.centre == 98))
        .expect("ECMWF");
    let wind = value(ecmwf, Measure::Wind);
    assert_eq!(
        (wind.quality, wind.amount),
        (ForecastQuality::BeyondHorizon, None)
    );
    let Some(Amount::Number(gust)) = value(ecmwf, Measure::Gust).amount else {
        panic!("no gust: {ecmwf:?}");
    };
    assert!((gust - 26.776_344).abs() < 0.001, "{gust}");
}

/// SPEC-0220, criteria 7 and 8: another member is another dataset; a second import adds nothing,
/// and other values of a step replace the old ones.
#[test]
fn a_file_is_added_once_and_other_values_replace() {
    let data = directory("again");
    let mut forecasts = engine::forecasts(&data).expect("open");
    let atmos = file("gfs-atmos.grib2");
    forecasts.import(&atmos).expect("import");
    let listed = forecasts.datasets().expect("list");
    let done = forecasts.import(&atmos).expect("again");
    assert_eq!((done.added, done.replaced, done.unchanged), (0, 0, 4));
    assert_eq!(forecasts.datasets().expect("list"), listed);

    // The same wind, packed again: not quite the same values.
    let done = forecasts
        .import(&file("packing-simple.grib2"))
        .expect("other values");
    assert_eq!((done.added, done.replaced, done.unchanged), (0, 2, 0));

    let done = forecasts.import(&file("member.grib2")).expect("a member");
    assert_eq!((done.added, done.replaced), (2, 0));
    let models: Vec<Source> = forecasts
        .datasets()
        .expect("list")
        .iter()
        .map(|d| d.source.clone())
        .collect();
    assert_eq!(
        models,
        [
            GFS.into(),
            Source::Model(ModelRun {
                member: Some(3),
                ..GFS
            })
        ]
    );
}

/// SPEC-0220, criterion 9: nothing of a refused file is kept, and one with nothing to read is
/// refused. What is skipped of a file that is read is counted.
#[test]
fn a_refused_file_leaves_nothing() {
    let data = directory("refused");
    let mut forecasts = engine::forecasts(&data).expect("open");
    let atmos = file("gfs-atmos.grib2");
    let mut cut = atmos.clone();
    cut.extend_from_slice(&atmos[..atmos.len() / 2]);
    let refused = [
        ("cut", cut),
        ("empty", Vec::new()),
        ("not GRIB", b"wind tomorrow".to_vec()),
        ("edition 1", file("edition1.grib")),
        ("Lambert", file("lambert.grib2")),
        ("one component", file("lone-u.grib2")),
    ];
    for (what, bytes) in refused {
        let result = forecasts.import(&bytes);
        assert!(
            matches!(result, Err(ForecastError::Refused(_))),
            "{what}: {result:?}"
        );
        assert!(forecasts.datasets().expect("list").is_empty(), "{what}");
    }
    let done = forecasts
        .import(&file("with-temperature.grib2"))
        .expect("import");
    assert_eq!((done.added, done.skipped), (2, 1));
}

/// SPEC-0220, criteria 5 and 10.
#[test]
fn a_deleted_forecast_is_not_sampled() {
    let data = directory("delete");
    let mut forecasts = engine::forecasts(&data).expect("open");
    let id = forecasts
        .import(&file("antimeridian.grib2"))
        .expect("import")
        .datasets[0];
    let place = [(at(10.0, -179.875), VALID)];
    assert_eq!(
        forecasts.sample(&whens(&place)).expect("sample")[0].len(),
        1
    );
    forecasts.delete(id).expect("delete");
    assert!(forecasts.sample(&whens(&place)).expect("sample")[0].is_empty());
    assert!(forecasts.datasets().expect("list").is_empty());
    assert_eq!(forecasts.delete(id), Err(ForecastError::NotFound(id)));
}

/// SPEC-0220, criterion 11.
#[test]
fn a_store_that_cannot_be_read_is_said_to_be() {
    let data = directory("unreadable");
    std::fs::write(data.join("forecasts.sqlite"), vec![7u8; 4096]).expect("garbage");
    assert!(matches!(
        engine::forecasts(&data),
        Err(ForecastError::Unreadable(_))
    ));
}

fn whens(places: &[(Position, i64)]) -> Vec<(Position, When)> {
    places
        .iter()
        .map(|&(place, at)| (place, When::Utc(at)))
        .collect()
}

/// SPEC-0305, criterion 5: a total over no time is not kept.
#[test]
fn a_total_over_no_time_is_not_kept() {
    let path = directory("no-time");
    let mut forecasts = engine::forecasts(&path).expect("open");
    let all = file("sky-gfs.grib2");
    // The total is the last message; its start moved to its end, 24 hours after the run.
    let mut at = 0;
    for _ in 0..2 {
        let length = u64::from_be_bytes(all[at + 8..at + 16].try_into().expect("a length"));
        at += usize::try_from(length).expect("small");
    }
    let mut total = all[at..].to_vec();
    let mut section = 16;
    while total[section + 4] != 4 {
        let length = u32::from_be_bytes(total[section..section + 4].try_into().expect("four"));
        section += length as usize;
    }
    total[section + 18..section + 22].copy_from_slice(&24_u32.to_be_bytes());
    let done = forecasts.import(&total);
    assert!(
        matches!(&done, Ok(done) if done.added == 0 && done.skipped == 1),
        "{done:?}"
    );
    let _ = std::fs::remove_dir_all(&path);
}
