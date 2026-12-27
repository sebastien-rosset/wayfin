//! SPEC-0167, criteria 6, 7, 8 and 11: the values database.

#![allow(clippy::expect_used)]

use std::path::{Path as File, PathBuf};

use database::values::{FILE, ValuesStore};
use engine_api::{MAX_VALUES, Measured, Path, SourceId, Times, Value, ValuesError, ValuesRequest};

fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("values-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("directory");
    directory
}

fn measured(path: &str, source: &str, value: Value) -> Measured {
    Measured {
        path: Path::new(path).expect("a path"),
        source: SourceId::new(source),
        value,
        selected: true,
    }
}

fn numbers(count: usize, value: f64) -> Vec<Measured> {
    (0..count)
        .map(|n| measured(&format!("a.p{n:03}"), "s", Value::Number(value)))
        .collect()
}

fn bytes(data: &File) -> u64 {
    [FILE.to_owned(), format!("{FILE}-wal")]
        .iter()
        .filter_map(|name| std::fs::metadata(data.join(name)).ok())
        .map(|file| file.len())
        .sum()
}

fn all(store: &ValuesStore, request: ValuesRequest) -> Vec<engine_api::Moment> {
    let mut request = request;
    let mut moments = Vec::new();
    loop {
        let page = store.page(&request).expect("read");
        moments.extend(page.moments);
        match page.next {
            Some(next) => request.after = Some(next),
            None => return moments,
        }
    }
}

#[test]
fn every_kind_of_value_reads_back_after_a_restart() {
    let data = data("kinds");
    let position = geodesy::Position::from_degrees(48.5, -3.25).expect("a position");
    let mut values = vec![
        measured("a.number", "one", Value::Number(1.5)),
        measured("a.number", "two", Value::Number(-2.0)),
        measured("b.position", "one", Value::Position(position)),
        measured("c.code", "one", Value::Code("GNSS Fix".into())),
        measured("d.time", "one", Value::Time(1_700_000_000_123)),
    ];
    values[1].selected = false;
    ValuesStore::open(&data)
        .expect("opens")
        .add(1_000, &values)
        .expect("added");
    let store = ValuesStore::open(&data).expect("opens again");
    let found = all(&store, ValuesRequest::default());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].time, 1_000);
    assert_eq!(found[0].values, values);
}

#[test]
fn a_time_range_and_paths_choose_what_comes() {
    let data = data("range");
    let mut store = ValuesStore::open(&data).expect("opens");
    for second in 0..10 {
        store.add(second * 1000, &numbers(3, 1.0)).expect("added");
    }
    let found = all(
        &store,
        ValuesRequest {
            times: Times {
                from: Some(2_000),
                to: Some(4_000),
            },
            paths: vec![Path::new("a.p001").expect("a path")],
            after: None,
        },
    );
    let times: Vec<i64> = found.iter().map(|m| m.time).collect();
    assert_eq!(times, [2_000, 3_000, 4_000]);
    assert!(found.iter().all(|m| m.values.len() == 1));
}

#[test]
fn parts_miss_and_repeat_nothing_and_never_cut_a_moment() {
    let data = data("parts");
    let mut store = ValuesStore::open(&data).expect("opens");
    // Three at a time, several of them at the same instant.
    let per = MAX_VALUES / 3 + 1;
    for n in 0..7 {
        store.add(n / 3, &numbers(per, n as f64)).expect("added");
    }
    let first = store.page(&ValuesRequest::default()).expect("read");
    assert_eq!(first.moments.len(), 2);
    assert!(first.next.is_some());
    let found = all(&store, ValuesRequest::default());
    let seen: Vec<Value> = found.iter().map(|m| m.values[0].value.clone()).collect();
    assert_eq!(
        seen,
        (0..7).map(|n| Value::Number(n as f64)).collect::<Vec<_>>()
    );
    assert!(found.iter().all(|m| m.values.len() == per));
}

#[test]
fn a_moment_larger_than_a_part_comes_whole() {
    let data = data("large");
    let mut store = ValuesStore::open(&data).expect("opens");
    store.add(0, &numbers(MAX_VALUES + 1, 0.0)).expect("added");
    let page = store.page(&ValuesRequest::default()).expect("read");
    assert_eq!(page.moments[0].values.len(), MAX_VALUES + 1);
    assert_eq!(page.next, None);
}

#[test]
fn moments_are_retimed_and_others_are_not() {
    let data = data("retime");
    let mut store = ValuesStore::open(&data).expect("opens");
    let ids: Vec<i64> = (0..4)
        .map(|n| store.add(n, &numbers(1, 0.0)).expect("added"))
        .collect();
    store.retime(ids[1], ids[2], 1_000).expect("retimed");
    let times: Vec<i64> = all(&store, ValuesRequest::default())
        .iter()
        .map(|m| m.time)
        .collect();
    assert_eq!(times, [0, 3, 1001, 1002]);
}

#[test]
fn at_the_limit_the_oldest_go_and_the_files_stay_within_it() {
    let data = data("limit");
    const LIMIT: u64 = 2_000_000;
    let mut store = ValuesStore::open(&data).expect("opens");
    for n in 0..3_000 {
        store.add(n, &numbers(50, 1.0)).expect("added");
        store.trim(LIMIT).expect("trimmed");
        assert!(bytes(&data) <= LIMIT, "{} at {n}", bytes(&data));
    }
    let found = all(&store, ValuesRequest::default());
    assert_eq!(found.last().expect("some").time, 2_999);
    let first = found[0].time;
    assert!(first > 0, "the oldest went");
    assert_eq!(found.len() as i64, 3_000 - first, "only the oldest");
    // A lower limit shrinks the file.
    store.trim(LIMIT / 2).expect("trimmed");
    assert!(bytes(&data) <= LIMIT / 2, "{}", bytes(&data));
}

#[test]
fn a_file_that_cannot_be_read_is_reported_and_left() {
    let data = data("damaged");
    std::fs::write(data.join(FILE), b"not a database").expect("write");
    assert!(matches!(
        ValuesStore::open(&data),
        Err(ValuesError::Unreadable(_))
    ));
    assert_eq!(
        std::fs::read(data.join(FILE)).expect("there"),
        b"not a database"
    );
}

// Criterion 11: a part is full at the most values, not one short of it.
#[test]
fn moments_that_fill_a_part_exactly_are_in_one() {
    let data = data("full");
    let mut store = ValuesStore::open(&data).expect("opens");
    for time in 0..3 {
        store
            .add(time, &numbers(MAX_VALUES / 2, 0.0))
            .expect("added");
    }
    let page = store.page(&ValuesRequest::default()).expect("read");
    assert_eq!(page.moments.len(), 2);
    assert!(page.next.is_some());
}
