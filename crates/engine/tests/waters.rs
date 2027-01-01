//! SPEC-0261: S-111 current and S-104 water level files into the forecasts of a data directory.

#![allow(clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use engine_api::{
    Amount, ForecastChange, ForecastError, ForecastQuality, ForecastRead, Measure, Position,
    Source, WaterProduct, When,
};
use s100_grid::{Dataset, Values};

fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("engine-waters-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("directory");
    path
}

fn file(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../s100-grid/tests/data")
        .join(name);
    std::fs::read(path).expect("test file")
}

/// The first point of the first step that has a current: its place, time and velocity.
fn a_current(data: &Dataset) -> (Position, i64, f64, f64) {
    let grid = data.grid();
    let Values::Currents(values) = data.values(0).expect("values") else {
        panic!("currents");
    };
    let (at, current) = values
        .iter()
        .enumerate()
        .find_map(|(at, value)| Some((at, (*value)?)))
        .expect("a current");
    let row = u32::try_from(at / grid.columns).expect("row");
    let column = u32::try_from(at % grid.columns).expect("column");
    let place = Position::from_degrees(
        grid.south + f64::from(row) * grid.latitude_step,
        grid.west + f64::from(column) * grid.longitude_step,
    )
    .expect("position");
    (
        place,
        data.times()[0] * 1000,
        f64::from(current.east),
        f64::from(current.north),
    )
}

/// Criteria 1 and 2.
#[test]
fn an_imported_current_file_gives_its_values_when_opened_again() {
    let directory = directory("current");
    let bytes = file("s111-1.0-noaa.h5");
    let data = Dataset::open(bytes.clone()).expect("read");
    let done = engine::forecasts(&directory)
        .expect("open")
        .import(&bytes)
        .expect("import");
    assert_eq!(done.added, 2 * data.times().len());
    assert_eq!(
        (done.replaced, done.skipped, done.datasets.len()),
        (0, 0, 1)
    );

    let forecasts = engine::forecasts(&directory).expect("open again");
    let listed = forecasts.datasets().expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].measures, [Measure::Current]);
    assert!(matches!(
        &listed[0].source,
        Source::Water(water) if matches!(water.product, WaterProduct::Current { .. })
    ));

    let (place, time, east, north) = a_current(&data);
    let samples = forecasts
        .sample(&[(place, When::Utc(time))])
        .expect("sample");
    let Some(Amount::Current { speed, towards }) = samples[0][0].values[0].amount else {
        panic!("a current: {samples:?}");
    };
    assert!((speed * towards.sin() - east).abs() < 2e-4);
    assert!((speed * towards.cos() - north).abs() < 2e-4);
}

/// Criteria 1, 5 and 6.
#[test]
fn a_water_level_file_is_its_own_dataset_and_a_second_import_adds_nothing() {
    let directory = directory("level");
    let mut forecasts = engine::forecasts(&directory).expect("open");
    forecasts
        .import(&file("s111-1.0-noaa.h5"))
        .expect("current");
    forecasts.import(&file("s104-2.0-noaa.h5")).expect("level");
    let again = forecasts.import(&file("s104-2.0-noaa.h5")).expect("again");
    assert_eq!((again.added, again.replaced), (0, 0));
    assert!(again.unchanged > 0);
    let listed = forecasts.datasets().expect("list");
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[1].measures, [Measure::WaterLevel]);
}

/// Criterion 4.
#[test]
fn a_time_after_the_last_step_has_no_value() {
    let directory = directory("horizon");
    let bytes = file("s111-1.0-noaa.h5");
    let data = Dataset::open(bytes.clone()).expect("read");
    let mut forecasts = engine::forecasts(&directory).expect("open");
    forecasts.import(&bytes).expect("import");
    let (place, ..) = a_current(&data);
    let last = data.times()[data.times().len() - 1] * 1000;
    let samples = forecasts
        .sample(&[(place, When::Utc(last + 1))])
        .expect("sample");
    assert_eq!(
        samples[0][0].values[0].quality,
        ForecastQuality::BeyondHorizon
    );
    assert_eq!(samples[0][0].values[0].amount, None);
}

/// Criterion 7: refused when opened, refused at a later step, and damaged.
#[test]
fn a_refused_file_keeps_nothing_and_says_why() {
    let directory = directory("refused");
    let mut forecasts = engine::forecasts(&directory).expect("open");
    for (name, why) in [
        ("refused-product.h5", "neither S-104 nor S-111"),
        ("refused-edition.h5", "edition"),
        ("refused-speed-high.h5", "outside what is allowed"),
        ("refused-never-written.h5", "never written"),
        ("crash-layout-overflow.h5", ""),
    ] {
        match forecasts.import(&file(name)) {
            Err(ForecastError::Refused(said)) => {
                assert!(said.contains(why), "{name}: {said}");
            }
            other => panic!("{name}: {other:?}"),
        }
        assert!(forecasts.datasets().expect("list").is_empty(), "{name}");
    }
}

/// Criterion 8: a GRIB2 forecast beside a current file is listed and sampled as before.
#[test]
fn a_grib_forecast_is_unchanged_beside_a_current_file() {
    let directory = directory("beside-grib");
    let grib =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ingest/tests/grib2/gfs-atmos.grib2");
    let mut forecasts = engine::forecasts(&directory).expect("open");
    forecasts
        .import(&std::fs::read(grib).expect("test file"))
        .expect("grib");
    let place = Position::from_degrees(38.5, -123.5).expect("position");
    let listed = forecasts.datasets().expect("list");
    let time = listed[0].first;
    let before = forecasts
        .sample(&[(place, When::Utc(time))])
        .expect("sample");
    forecasts
        .import(&file("s111-1.0-noaa.h5"))
        .expect("current");
    assert_eq!(forecasts.datasets().expect("list")[0], listed[0]);
    let after = forecasts
        .sample(&[(place, When::Utc(time))])
        .expect("sample");
    assert_eq!(after[0][0].values, before[0][0].values);
}
