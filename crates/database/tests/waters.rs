//! SPEC-0261: current and water level files in the forecast store.

#![allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

mod common;

use common::directory;
use database::forecast::{Field, Forecasts};
use engine_api::{
    Amount, CurrentDepth, ForecastError, ForecastQuality, ForecastSample, Imported, Measure,
    Position, Source, WaterProduct, WaterRun,
};
use envstore::grid::Grid;
use envstore::sample::Component;
use s100_grid::{Dataset, Values};

fn file(name: &str) -> Dataset {
    let path = format!(
        "{}/../s100-grid/tests/data/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    Dataset::open(std::fs::read(path).expect("test file")).expect("read")
}

fn import(store: &mut Forecasts, name: &str) -> Result<Imported, ForecastError> {
    store.add(
        file(name)
            .fields()
            .map(|field| field.map_err(|why| ForecastError::Refused(format!("{why:?}")))),
    )
}

/// What the only dataset says at a grid point of the file, and the time in milliseconds.
fn at_point(store: &Forecasts, data: &Dataset, row: u32, column: u32, time: i64) -> ForecastSample {
    let grid = data.grid();
    let place = Position::from_degrees(
        grid.south + f64::from(row) * grid.latitude_step,
        grid.west + f64::from(column) * grid.longitude_step,
    )
    .expect("position");
    let mut all = store.sample(&[(place, time)], 0).expect("sample");
    assert_eq!(all[0].len(), 1);
    all[0].remove(0)
}

/// Criteria 1, 2 and 3.
#[test]
fn currents_are_listed_and_sampled_after_reopening() {
    let directory = directory("currents");
    let done = import(
        &mut Forecasts::open(&directory).expect("open"),
        "s111-1.0-noaa.h5",
    )
    .expect("import");
    let data = file("s111-1.0-noaa.h5");
    assert_eq!(done.added, 2 * data.times().len());
    let store = Forecasts::open(&directory).expect("open again");
    let listed = store.datasets().expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].measures, [Measure::Current]);
    assert_eq!(
        listed[0].source,
        Source::Water(WaterRun {
            product: WaterProduct::Current {
                depth: 4.5,
                kind: CurrentDepth::BelowSurface
            },
            area: "San_Francisco_Bay".to_owned(),
            start: data.times()[0] * 1000,
            issued: data.issued().unwrap() * 1000,
        })
    );
    assert_eq!(listed[0].first, data.times()[0] * 1000);
    assert!((listed[0].area.south - data.grid().south).abs() < 1e-9);

    let Values::Currents(values) = data.values(0).unwrap() else {
        panic!("currents");
    };
    let (mut some, mut none) = (0, 0);
    for row in 0..12 {
        for column in 0..16 {
            let sample = at_point(&store, &data, row, column, data.times()[0] * 1000);
            let value = &sample.values[0];
            match (values[(row * 16 + column) as usize], value.amount) {
                (Some(current), Some(Amount::Current { speed, towards })) => {
                    let (east, north) = (speed * towards.sin(), speed * towards.cos());
                    assert!((east - f64::from(current.east)).abs() < 2e-4);
                    assert!((north - f64::from(current.north)).abs() < 2e-4);
                    some += 1;
                }
                // Never zero where the file has nothing.
                (None, None) => {
                    assert_eq!(value.quality, ForecastQuality::Missing);
                    none += 1;
                }
                other => panic!("{row} {column}: {other:?}"),
            }
        }
    }
    assert!(some > 0 && none > 0);
}

/// Criteria 1, 2 and 4.
#[test]
fn water_levels_keep_their_datum_and_end_with_their_steps() {
    let directory = directory("levels");
    let mut store = Forecasts::open(&directory).expect("open");
    import(&mut store, "s104-2.0-noaa.h5").expect("import");
    let data = file("s104-2.0-noaa.h5");
    let listed = store.datasets().expect("list");
    assert_eq!(listed[0].measures, [Measure::WaterLevel]);
    assert!(matches!(
        &listed[0].source,
        Source::Water(WaterRun {
            product: WaterProduct::Level { .. },
            ..
        })
    ));
    let Values::Heights(heights) = data.values(0).unwrap() else {
        panic!("heights");
    };
    let (at, height) = heights
        .iter()
        .enumerate()
        .find_map(|(at, height)| Some((u32::try_from(at).unwrap(), (*height)?)))
        .expect("a height");
    let columns = u32::try_from(data.grid().columns).unwrap();
    let sample = at_point(
        &store,
        &data,
        at / columns,
        at % columns,
        data.times()[0] * 1000,
    );
    let Some(Amount::Number(metres)) = sample.values[0].amount else {
        panic!("a height: {sample:?}");
    };
    assert!((metres - f64::from(height)).abs() < 1e-4);

    let last = data.times()[data.times().len() - 1] * 1000;
    let after = at_point(&store, &data, at / columns, at % columns, last + 1);
    assert_eq!(after.values[0].quality, ForecastQuality::BeyondHorizon);
    assert_eq!(after.values[0].amount, None);
}

/// Criterion 6.
#[test]
fn a_file_again_adds_nothing_and_another_product_is_its_own_dataset() {
    let directory = directory("waters-again");
    let mut store = Forecasts::open(&directory).expect("open");
    import(&mut store, "s111-2.0-s100py.h5").expect("import");
    let again = import(&mut store, "s111-2.0-s100py.h5").expect("again");
    assert_eq!((again.added, again.replaced), (0, 0));
    import(&mut store, "s104-2.0-noaa.h5").expect("levels");
    import(&mut store, "s111-1.0-noaa.h5").expect("another area");
    assert_eq!(store.datasets().expect("list").len(), 3);
}

/// Criterion 7.
#[test]
fn a_step_that_is_refused_keeps_nothing_of_the_file() {
    let directory = directory("waters-refused");
    let mut store = Forecasts::open(&directory).expect("open");
    // The second step holds a value outside the product.
    let refused = import(&mut store, "refused-speed-high.h5");
    assert!(matches!(refused, Err(ForecastError::Refused(_))));
    assert!(store.datasets().expect("list").is_empty());
}

/// A field of 2 by 2 points of a current at one depth, at time 0.
fn field(run: &WaterRun, west: f64) -> Field {
    Field {
        source: Source::Water(run.clone()),
        component: Component::CurrentEastward,
        valid: 0,
        interval_start: None,
        grid: Grid {
            south: 10.0,
            west,
            latitude_step: 1.0,
            longitude_step: 1.0,
            rows: 2,
            columns: 2,
        },
        values: vec![Some(1.0); 4],
    }
}

/// Criteria 5 and 6.
#[test]
fn issue_depth_and_datum_each_make_a_dataset_and_a_tile_does_not() {
    let directory = directory("waters-identity");
    let mut store = Forecasts::open(&directory).expect("open");
    let run = |product, start| WaterRun {
        product,
        area: "bay".to_owned(),
        start,
        issued: start,
    };
    let current = |depth, kind| WaterProduct::Current { depth, kind };
    let level = |datum, epsg| WaterProduct::Level { datum, epsg };
    let runs = [
        run(current(4.5, CurrentDepth::BelowSurface), 0),
        run(current(4.5, CurrentDepth::BelowSurface), 1),
        run(current(9.0, CurrentDepth::BelowSurface), 0),
        run(current(4.5, CurrentDepth::LayerAverage), 0),
        run(level(12, false), 0),
        run(level(13, false), 0),
        run(level(12, true), 0),
    ];
    for of in &runs {
        store.add([Ok(field(of, 20.0))].into_iter()).expect("add");
    }
    let tile = store
        .add([Ok(field(&runs[0], 30.0))].into_iter())
        .expect("another tile");
    assert_eq!(tile.added, 1);
    let listed = store.datasets().expect("list");
    assert_eq!(
        listed.iter().map(|d| d.source.clone()).collect::<Vec<_>>(),
        runs.map(Source::Water)
    );
    assert!((listed[0].area.east - 31.0).abs() < 1e-9);
}

/// Criteria 5 and 6: tiles of one run are written one after another.
#[test]
fn tiles_issued_at_other_times_are_one_dataset_aged_from_the_earliest() {
    let directory = directory("waters-issued");
    let mut store = Forecasts::open(&directory).expect("open");
    let run = |issued| WaterRun {
        product: WaterProduct::Level {
            datum: 12,
            epsg: false,
        },
        area: "bay".to_owned(),
        start: 0,
        issued,
    };
    for (issued, west) in [(2_000, 20.0), (1_000, 30.0), (3_000, 40.0)] {
        store
            .add([Ok(field(&run(issued), west))].into_iter())
            .expect("add");
    }
    let listed = store.datasets().expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].source, Source::Water(run(1_000)));
}

/// Criterion 1: a file that names no area is known by where it is.
#[test]
fn a_file_without_an_area_name_is_named_by_its_corner() {
    let directory = directory("waters-unnamed");
    let mut store = Forecasts::open(&directory).expect("open");
    import(&mut store, "unnamed.h5").expect("import");
    let grid = file("unnamed.h5").grid();
    let listed = store.datasets().expect("list");
    let Source::Water(water) = &listed[0].source else {
        panic!("water: {listed:?}");
    };
    assert_eq!(
        water.area,
        format!("unnamed at {:.3} {:.3}", grid.south, grid.west)
    );
}
