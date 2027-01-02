//! SPEC-0220: the forecast store.

#![allow(clippy::expect_used, clippy::panic, clippy::print_stdout)]

mod common;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use common::directory;
use database::forecast::{FILE, Field, Forecasts};
use engine_api::{
    Amount, DatasetId, ForecastError, ForecastQuality, ForecastSample, Measure, ModelRun, Position,
    Source,
};
use envstore::grid::Grid;
use envstore::sample::Component;

const HOUR: i64 = 3_600_000;
const RUN: i64 = 1_798_502_400_000;
const T: i64 = RUN + 24 * HOUR;
const PRESSURE: Component = Component::Scalar(Measure::Pressure);

const MODEL: ModelRun = ModelRun {
    centre: 7,
    process: 96,
    run: RUN,
    member: None,
};

/// South 10, west 20, a degree a step.
fn grid(rows: usize, columns: usize) -> Grid {
    Grid {
        south: 10.0,
        west: 20.0,
        latitude_step: 0.25,
        longitude_step: 0.25,
        rows,
        columns,
    }
}

fn filled(model: ModelRun, component: Component, valid: i64, value: f32) -> Field {
    Field {
        source: model.into(),
        component,
        valid,
        interval_start: None,
        grid: grid(3, 3),
        values: vec![Some(value); 9],
    }
}

fn pressure(value: f32) -> Field {
    filled(MODEL, PRESSURE, T, value)
}

/// A field larger than one tile, with a different value at every point and some missing.
fn large() -> Field {
    let (rows, columns) = (130, 150);
    Field {
        grid: grid(rows, columns),
        values: (0..rows * columns)
            // Scattered, so that a store that compresses its chunks cannot make them small.
            .map(|i| {
                let scattered = (i as u32).wrapping_mul(2_654_435_761) >> 17;
                (i % 11 != 3).then_some(90_000.0 + scattered as f32 * 0.5)
            })
            .collect(),
        ..pressure(0.0)
    }
}

fn add(store: &mut Forecasts, fields: Vec<Field>) -> engine_api::Imported {
    store.add(fields.into_iter().map(Ok)).expect("add")
}

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("position")
}

fn sampled(store: &Forecasts, latitude: f64, longitude: f64, time: i64) -> Vec<ForecastSample> {
    let mut all = store
        .sample(&[(at(latitude, longitude), time)], RUN + HOUR)
        .expect("sample");
    assert_eq!(all.len(), 1);
    all.remove(0)
}

/// The first number of the only dataset at the south-western corner at [`T`].
fn corner(store: &Forecasts) -> f64 {
    let all = sampled(store, 10.0, 20.0, T);
    assert_eq!(all.len(), 1, "{all:?}");
    match all[0].values[0].amount {
        Some(Amount::Number(value)) => value,
        other => panic!("not a number: {other:?}"),
    }
}

/// SPEC-0220, criterion 1.
#[test]
fn what_was_added_is_there_when_opened_again() {
    let data = directory("forecast-again");
    let mut store = Forecasts::open(&data).expect("open");
    add(
        &mut store,
        vec![
            large(),
            filled(MODEL, Component::WindEastward, T, -3.0),
            filled(MODEL, Component::WindNorthward, T, -4.0),
        ],
    );
    let listed = store.datasets().expect("list");
    let before = sampled(&store, 10.3, 20.3, T);
    assert_eq!((listed.len(), before.len()), (1, 1));
    drop(store);
    let store = Forecasts::open(&data).expect("open");
    assert_eq!(store.datasets().expect("list"), listed);
    assert_eq!(sampled(&store, 10.3, 20.3, T), before);
    let Some(Amount::Wind { speed, .. }) = before[0].values[0].amount else {
        panic!("no wind: {before:?}");
    };
    assert!((speed - 5.0).abs() < 1e-6, "{speed}");
}

/// SPEC-0220, criterion 2: every point of a field of many tiles is at its own place.
#[test]
fn each_point_of_a_large_field_keeps_its_value() {
    let data = directory("forecast-large");
    let mut store = Forecasts::open(&data).expect("open");
    let field = large();
    add(&mut store, vec![field.clone()]);
    let places: Vec<(Position, i64)> = (0..field.values.len())
        .map(|i| {
            let (row, column) = (i / 150, i % 150);
            (at(10.0 + 0.25 * row as f64, 20.0 + 0.25 * column as f64), T)
        })
        .collect();
    let answers = store.sample(&places, RUN).expect("sample");
    assert_eq!(answers.len(), places.len());
    let allowed = 32_768.0 * 0.5 / 65_534.0;
    for (index, (answer, value)) in answers.iter().zip(&field.values).enumerate() {
        let got = answer[0].values[0];
        match value {
            None => assert_eq!(
                (got.quality, got.amount),
                (ForecastQuality::Missing, None),
                "point {index}"
            ),
            Some(value) => {
                assert_eq!(got.quality, ForecastQuality::Exact, "point {index}");
                let Some(Amount::Number(got)) = got.amount else {
                    panic!("point {index}: {got:?}");
                };
                assert!((got - f64::from(*value)).abs() <= allowed, "point {index}");
            }
        }
    }
}

/// SPEC-0220, criteria 1 and 6: the list says what a dataset has, a sample which one answers and
/// how old its run is.
#[test]
fn a_dataset_is_listed_and_named_with_its_age() {
    let data = directory("forecast-listed");
    let mut store = Forecasts::open(&data).expect("open");
    let done = add(
        &mut store,
        vec![
            pressure(1.0),
            filled(MODEL, Component::WindEastward, T + HOUR, 1.0),
            filled(MODEL, Component::WindNorthward, T + HOUR, 1.0),
        ],
    );
    assert_eq!((done.added, done.replaced, done.unchanged), (3, 0, 0));
    let listed = store.datasets().expect("list");
    assert_eq!(listed.len(), 1);
    let summary = &listed[0];
    assert_eq!(done.datasets, [summary.id]);
    assert_eq!(summary.source, MODEL.into());
    assert_eq!(summary.measures, [Measure::Wind, Measure::Pressure]);
    assert_eq!((summary.first, summary.last), (T, T + HOUR));
    assert_eq!(
        (
            summary.area.south,
            summary.area.north,
            summary.area.west,
            summary.area.east
        ),
        (10.0, 10.5, 20.0, 20.5)
    );
    assert!(summary.bytes > 0);
    for (now, age) in [(RUN + 7 * HOUR, 7 * HOUR), (RUN - HOUR, -HOUR)] {
        let all = store.sample(&[(at(10.0, 20.0), T)], now).expect("sample");
        assert_eq!(
            (all[0][0].dataset, all[0][0].source.clone(), all[0][0].age),
            (summary.id, MODEL.into(), age)
        );
    }
}

/// SPEC-0220, criteria 4 and 5: no dataset for an uncovered place, no value outside the times,
/// whatever the time, and answers in the order asked.
#[test]
fn what_is_outside_has_no_value() {
    let data = directory("forecast-outside");
    let mut store = Forecasts::open(&data).expect("open");
    assert_eq!(
        store.sample(&[(at(10.0, 20.0), T)], RUN).expect("sample"),
        [Vec::new()]
    );
    assert!(store.sample(&[], RUN).expect("sample").is_empty());
    add(&mut store, vec![pressure(1.0)]);
    let answers = store
        .sample(
            &[
                (at(50.0, 20.0), T),
                (at(10.0, 20.0), T),
                (at(10.0, 20.0), T + 1),
                (at(10.0, 20.0), i64::MIN),
                (at(10.0, 20.0), i64::MAX),
            ],
            RUN,
        )
        .expect("sample");
    assert_eq!(answers.len(), 5);
    assert!(answers[0].is_empty());
    assert_eq!(answers[1][0].values[0].quality, ForecastQuality::Exact);
    for answer in &answers[2..] {
        let value = answer[0].values[0];
        assert_eq!(
            (value.quality, value.amount),
            (ForecastQuality::BeyondHorizon, None)
        );
    }
}

/// SPEC-0220, criterion 7: a run, a model, a centre and a member each make a dataset.
#[test]
fn each_run_model_and_member_answers_for_itself() {
    let data = directory("forecast-datasets");
    let mut store = Forecasts::open(&data).expect("open");
    let models = [
        MODEL,
        ModelRun {
            run: RUN + 6 * HOUR,
            ..MODEL
        },
        ModelRun {
            process: 11,
            ..MODEL
        },
        ModelRun {
            centre: 98,
            ..MODEL
        },
        ModelRun {
            member: Some(0),
            ..MODEL
        },
        ModelRun {
            member: Some(1),
            ..MODEL
        },
    ];
    for (value, model) in models.into_iter().enumerate() {
        add(
            &mut store,
            vec![filled(model, PRESSURE, T, value as f32 + 1.0)],
        );
    }
    let listed = store.datasets().expect("list");
    assert_eq!(
        listed.iter().map(|d| d.source.clone()).collect::<Vec<_>>(),
        models.map(Source::Model)
    );
    let answers = sampled(&store, 10.0, 20.0, T);
    assert_eq!(answers.len(), models.len());
    for (value, model) in models.into_iter().enumerate() {
        let answer = answers
            .iter()
            .find(|a| a.source == model.into())
            .expect("its answer");
        assert_eq!(
            answer.values[0].amount,
            Some(Amount::Number(value as f64 + 1.0))
        );
    }
}

/// SPEC-0220, criterion 8: the same again adds nothing, other values replace, another area of the
/// same step is kept beside it, and a grid that has all of an old one takes its place.
#[test]
fn a_field_is_kept_once_and_replaced_by_other_values() {
    let data = directory("forecast-replace");
    let mut store = Forecasts::open(&data).expect("open");
    add(&mut store, vec![large(), pressure(1.0)]);
    // The second is the same field as the first, on a smaller grid.
    let mut listed = store.datasets().expect("list");
    assert_eq!(listed.len(), 1);
    let done = add(&mut store, vec![pressure(1.0)]);
    assert_eq!((done.added, done.replaced, done.unchanged), (0, 0, 1));
    assert_eq!(done.datasets, [listed[0].id]);
    assert_eq!(store.datasets().expect("list"), listed);

    let done = add(&mut store, vec![pressure(2.0)]);
    assert_eq!((done.added, done.replaced, done.unchanged), (0, 1, 0));
    assert_eq!(corner(&store), 2.0);

    let done = add(
        &mut store,
        vec![Field {
            grid: grid(2, 2),
            values: vec![Some(2.0); 4],
            ..pressure(0.0)
        }],
    );
    assert_eq!((done.added, done.replaced, done.unchanged), (1, 0, 0));
    listed = store.datasets().expect("list");
    assert_eq!((listed[0].area.north, listed[0].area.east), (42.25, 57.25));
    assert_eq!(sampled(&store, 10.5, 20.5, T).len(), 1);

    let done = add(
        &mut store,
        vec![Field {
            grid: grid(4, 4),
            values: vec![Some(2.0); 16],
            ..pressure(0.0)
        }],
    );
    // It has all of the two small ones, and not of the large one.
    assert_eq!((done.added, done.replaced, done.unchanged), (0, 1, 0));

    // Another interval, and another time, are other fields.
    let done = add(
        &mut store,
        vec![
            Field {
                interval_start: Some(T - HOUR),
                ..pressure(3.0)
            },
            filled(MODEL, PRESSURE, T + HOUR, 3.0),
        ],
    );
    assert_eq!((done.added, done.replaced, done.unchanged), (2, 0, 0));
}

/// SPEC-0220, criterion 9: an error among the fields leaves the store as it was.
#[test]
fn an_add_that_fails_keeps_nothing_of_it() {
    let data = directory("forecast-whole");
    let mut store = Forecasts::open(&data).expect("open");
    let refused = ForecastError::Refused("damaged".to_owned());
    let failing = |store: &mut Forecasts| {
        store.add(
            vec![
                Ok(pressure(9.0)),
                Ok(filled(MODEL, PRESSURE, T + HOUR, 9.0)),
                Err(refused.clone()),
            ]
            .into_iter(),
        )
    };
    assert_eq!(failing(&mut store), Err(refused.clone()));
    assert!(store.datasets().expect("list").is_empty());

    add(&mut store, vec![pressure(1.0)]);
    let listed = store.datasets().expect("list");
    assert_eq!(failing(&mut store), Err(refused.clone()));
    drop(store);
    let store = Forecasts::open(&data).expect("open");
    assert_eq!(store.datasets().expect("list"), listed);
    assert_eq!(corner(&store), 1.0);
}

/// Not a test of its own: the process that the next one kills, in the middle of an add.
#[test]
fn adds_until_killed() {
    let Some(data) = std::env::var_os("FORECAST_KILL_TEST") else {
        return;
    };
    let mut store = Forecasts::open(Path::new(&data)).expect("open");
    let fields = (0..40).map(|step| {
        if step == 30 {
            println!("\nhalfway");
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        Ok(Field {
            valid: T + step * HOUR,
            ..large()
        })
    });
    let _ = store.add(fields);
}

/// SPEC-0220, criterion 9: a kill during an add leaves none of it.
#[test]
fn a_kill_during_an_add_keeps_nothing_of_it() {
    let data = directory("forecast-kill");
    let mut store = Forecasts::open(&data).expect("open");
    add(&mut store, vec![filled(MODEL, PRESSURE, T - HOUR, 1.0)]);
    let listed = store.datasets().expect("list");
    drop(store);
    let mut child = Command::new(std::env::current_exe().expect("this test"))
        .args(["adds_until_killed", "--exact", "--nocapture"])
        .env("FORECAST_KILL_TEST", &data)
        .stdout(Stdio::piped())
        .spawn()
        .expect("child");
    let mut out = BufReader::new(child.stdout.take().expect("output"));
    let mut line = String::new();
    loop {
        line.clear();
        assert!(
            out.read_line(&mut line).expect("line") > 0,
            "the child ended before it was halfway"
        );
        if line.trim() == "halfway" {
            break;
        }
    }
    child.kill().expect("kill");
    let _ = child.wait();
    let store = Forecasts::open(&data).expect("open");
    assert_eq!(store.datasets().expect("list"), listed);
}

/// The bytes of the store's files.
fn size(data: &Path) -> u64 {
    std::fs::read_dir(data)
        .expect("directory")
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(FILE))
        .map(|e| e.metadata().expect("size").len())
        .sum()
}

/// SPEC-0220, criterion 10.
#[test]
fn a_deleted_dataset_is_gone_and_its_room_is_given_back() {
    let data = directory("forecast-delete");
    let mut store = Forecasts::open(&data).expect("open");
    let kept = add(
        &mut store,
        vec![filled(
            ModelRun {
                member: Some(1),
                ..MODEL
            },
            PRESSURE,
            T,
            5.0,
        )],
    )
    .datasets[0];
    let many = || -> Vec<Field> {
        (0..10)
            .map(|step| Field {
                valid: T + step * HOUR,
                ..large()
            })
            .collect()
    };
    let mut once = 0;
    for round in 0..4 {
        let id = add(&mut store, many()).datasets[0];
        drop(store);
        if round == 0 {
            once = size(&data);
        }
        store = Forecasts::open(&data).expect("open");
        store.delete(id).expect("delete");
        let listed: Vec<DatasetId> = store
            .datasets()
            .expect("list")
            .iter()
            .map(|d| d.id)
            .collect();
        assert_eq!(listed, [kept]);
        assert_eq!(sampled(&store, 10.0, 20.0, T).len(), 1);
        assert_eq!(store.delete(id), Err(ForecastError::NotFound(id)));
    }
    drop(store);
    // Ten fields of 19,500 points are some 400 kB: four rounds that kept theirs would be far more.
    assert!(once > 300_000, "{once}");
    assert!(size(&data) < once + once / 2, "{} {once}", size(&data));
}

/// SPEC-0220, criterion 11: a file that is not a store is refused and left as it is.
#[test]
fn a_file_that_is_not_a_store_is_left_as_it_is() {
    let data = directory("forecast-unreadable");
    std::fs::write(data.join(FILE), vec![7u8; 4096]).expect("garbage");
    assert!(matches!(
        Forecasts::open(&data),
        Err(ForecastError::Unreadable(_))
    ));
    assert_eq!(
        std::fs::read(data.join(FILE)).expect("read"),
        vec![7u8; 4096]
    );
}

/// SPEC-0220, criterion 11.
#[test]
fn another_schema_version_is_unreadable() {
    let data = directory("forecast-version");
    let mut store = Forecasts::open(&data).expect("open");
    add(&mut store, vec![pressure(1.0)]);
    drop(store);
    // The schema version is the four bytes at 60 of the file's header.
    let mut bytes = std::fs::read(data.join(FILE)).expect("a store's file");
    bytes[60..64].copy_from_slice(&99u32.to_be_bytes());
    std::fs::write(data.join(FILE), &bytes).expect("write");
    assert!(matches!(
        Forecasts::open(&data),
        Err(ForecastError::Unreadable(_))
    ));
    assert_eq!(std::fs::read(data.join(FILE)).expect("read"), bytes);
}

/// SPEC-0220, criterion 8: adding to a dataset uses up no id.
#[test]
fn ids_follow_one_another_however_often_a_dataset_is_added_to() {
    let data = directory("forecast-ids");
    let mut store = Forecasts::open(&data).expect("open");
    for _ in 0..3 {
        add(&mut store, vec![pressure(1.0)]);
    }
    let mut other = pressure(1.0);
    other.source = ModelRun {
        process: 11,
        ..MODEL
    }
    .into();
    add(&mut store, vec![other]);
    let ids: Vec<_> = store
        .datasets()
        .expect("list")
        .iter()
        .map(|d| d.id.0)
        .collect();
    assert_eq!(ids, [1, 2]);
}

/// SPEC-0265, criterion 3: what a download asked for is no longer kept when any dataset of it goes.
#[test]
fn deleting_one_dataset_of_an_answer_forgets_the_answer() {
    let data = directory("forecast-answer");
    let mut store = Forecasts::open(&data).expect("open");
    let earlier = ModelRun {
        run: RUN - 1,
        ..MODEL
    };
    let fields = vec![pressure(1.0), filled(earlier, PRESSURE, T, 2.0)];
    store
        .add_answer(Some("asked"), fields.into_iter().map(Ok))
        .expect("added");
    let datasets = store.datasets().expect("datasets");
    assert_eq!(datasets.len(), 2);
    assert!(store.has_answer("asked").expect("read"));
    store.delete(datasets[0].id).expect("deleted");
    assert!(!store.has_answer("asked").expect("read"));
}

// SPEC-0220, criterion 13
#[test]
fn another_writer_waits_for_a_long_import() {
    let data = directory("long-import");
    let mut store = Forecasts::open(&data).expect("open");
    let kept = add(&mut store, vec![pressure(100_000.0)]).datasets[0];
    let (holds, held) = std::sync::mpsc::channel();
    let path = data.clone();
    let long = std::thread::spawn(move || {
        let mut store = Forecasts::open(&path).expect("open");
        let slow = std::iter::once_with(move || {
            holds.send(()).expect("told");
            // Longer than the other stores' wait.
            #[allow(clippy::disallowed_methods)]
            std::thread::sleep(std::time::Duration::from_secs(6));
            Ok(filled(MODEL, PRESSURE, T + HOUR, 100_100.0))
        });
        store.add(slow).expect("the long import");
    });
    held.recv().expect("the import has the store");
    store.delete(kept).expect("the deletion waits");
    long.join().expect("no panic");
}
