//! SPEC-0260. The expected values are what libhdf5 reads (`data/make.py`).

#![allow(clippy::unwrap_used, clippy::panic)]

use s100_grid::{Current, Dataset, DepthKind, Grid, Limits, Product, Refusal, Values};

fn bytes(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn open(name: &str) -> Dataset {
    Dataset::open(bytes(name)).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

/// `20261230T040000Z` as seconds since 1970, for the times of these files.
fn seconds(time: &str) -> i64 {
    let number = |from: usize, to: usize| time[from..to].parse::<i64>().unwrap();
    let day = match &time[..6] {
        "202612" => 20_787 + number(6, 8),
        "202512" => 20_422 + number(6, 8),
        other => panic!("{other}"),
    };
    day * 86_400 + number(9, 11) * 3600 + number(11, 13) * 60 + number(13, 15)
}

/// Each line of an `.expected` file: time, row, column and the numbers there.
fn expected(name: &str) -> Vec<(i64, usize, usize, Vec<f64>)> {
    String::from_utf8(bytes(name))
        .unwrap()
        .lines()
        .map(|line| {
            let mut words = line.split(' ');
            let time = seconds(words.next().unwrap());
            let row = words.next().unwrap().parse().unwrap();
            let column = words.next().unwrap().parse().unwrap();
            (
                time,
                row,
                column,
                words.map(|w| w.parse().unwrap()).collect(),
            )
        })
        .collect()
}

fn currents_match(file: &str, expected_file: &str) {
    let data = open(file);
    let columns = data.grid().columns;
    let mut missing = 0;
    let lines = expected(expected_file);
    assert_eq!(lines.len(), data.times().len() * data.grid().rows * columns);
    for (time, row, column, numbers) in lines {
        let step = data.times().iter().position(|t| *t == time).unwrap();
        let Values::Currents(values) = data.values(step).unwrap() else {
            panic!("not currents");
        };
        let value = values[row * columns + column];
        if numbers[0] == -9999.0 || numbers[1] == -9999.0 {
            // Criterion 3.
            assert_eq!(value, None);
            missing += 1;
            continue;
        }
        let speed = numbers[0] * 1852.0 / 3600.0;
        let towards = numbers[1].to_radians();
        let Current { east, north } = value.unwrap();
        assert!((f64::from(east) - speed * towards.sin()).abs() < 1e-5);
        assert!((f64::from(north) - speed * towards.cos()).abs() < 1e-5);
    }
    assert!(missing > 0, "the file has no missing point to check");
}

/// Criteria 1 and 3.
#[test]
fn noaa_currents_of_edition_1_0_are_those_libhdf5_reads() {
    currents_match("s111-1.0-noaa.h5", "s111-1.0-noaa.expected");
    let data = open("s111-1.0-noaa.h5");
    assert_eq!(data.edition(), "1.0");
    assert_eq!(data.name(), "San_Francisco_Bay");
    // 2026-12-30 04:23:26 UTC.
    assert_eq!(data.issued(), Some(seconds("20261230T042326Z")));
    assert_eq!(
        data.product(),
        Product::SurfaceCurrent {
            depth: 4.5,
            kind: DepthKind::BelowSurface
        }
    );
    let grid = data.grid();
    assert_eq!((grid.rows, grid.columns), (12, 16));
    assert!((grid.south - 37.789_34).abs() < 1e-5);
    assert!((grid.west + 122.509_89).abs() < 1e-5);
    assert!((grid.latitude_step - 0.003_410_339).abs() < 1e-8);
    assert!((grid.longitude_step - 0.003_410_339).abs() < 1e-8);
    assert_eq!(data.times().len(), 3);
}

/// Criteria 1 and 3.
#[test]
fn currents_of_edition_2_0_are_those_libhdf5_reads() {
    currents_match("s111-2.0-s100py.h5", "s111-2.0-s100py.expected");
    let data = open("s111-2.0-s100py.h5");
    assert_eq!(data.edition(), "2.0");
    assert_eq!(data.name(), "test");
    assert_eq!(data.issued(), Some(seconds("20261230T042326Z")));
    assert_eq!(
        data.product(),
        Product::SurfaceCurrent {
            depth: 4.5,
            kind: DepthKind::BelowSurface
        }
    );
    assert_eq!(
        data.grid(),
        Grid {
            south: 37.8,
            west: -122.5,
            latitude_step: 0.01,
            longitude_step: 0.01,
            rows: 3,
            columns: 4
        }
    );
    assert_eq!(
        data.times(),
        [4, 5, 6].map(|hour| seconds(&format!("20261230T{hour:02}0000Z")))
    );
}

/// Criteria 1 and 3. A file may hold its values in four or eight bytes, in either byte order.
#[test]
fn every_number_type_reads_the_same() {
    for name in ["wide-little.h5", "wide-big.h5", "narrow-big.h5"] {
        currents_match(name, "s111-2.0-s100py.expected");
    }
}

/// Criteria 2 and 3.
#[test]
fn noaa_water_levels_are_those_libhdf5_reads() {
    let data = open("s104-2.0-noaa.h5");
    assert_eq!(data.edition(), "2.0");
    assert_eq!(data.name(), "Charleston Approaches");
    assert_eq!(data.issued(), Some(1_766_200_674));
    assert_eq!(
        data.product(),
        Product::WaterLevel {
            datum: 12,
            epsg: false
        }
    );
    let columns = data.grid().columns;
    let grid = data.grid();
    assert_eq!((grid.rows, grid.columns), (12, 16));
    // The cut starts 102 rows north and 0 columns east of the sample's origin.
    let latitude_step = 0.001_796_407_187_427_462;
    assert!((grid.south - (32.400_898_203_693_68 + 102.0 * latitude_step)).abs() < 1e-9);
    assert!((grid.west + 80.098_936_170_111_74).abs() < 1e-9);
    assert!((grid.latitude_step - latitude_step).abs() < 1e-12);
    assert!((grid.longitude_step - 0.002_127_659_576_586_893_3).abs() < 1e-12);
    let mut missing = 0;
    let lines = expected("s104-2.0-noaa.expected");
    assert_eq!(lines.len(), data.times().len() * grid.rows * columns);
    for (time, row, column, numbers) in lines {
        let step = data.times().iter().position(|t| *t == time).unwrap();
        let Values::Heights(values) = data.values(step).unwrap() else {
            panic!("not heights");
        };
        #[allow(clippy::cast_possible_truncation)]
        let want = (numbers[0] != -9999.0).then_some(numbers[0] as f32);
        missing += usize::from(want.is_none());
        assert_eq!(values[row * columns + column], want);
    }
    assert!(missing > 0, "the file has no missing point to check");
}

/// Criterion 3.
#[test]
fn a_number_that_is_not_finite_is_no_value() {
    let Values::Currents(values) = open("not-finite.h5").values(1).unwrap() else {
        panic!("not currents");
    };
    assert_eq!(values[0], None);
    assert!(values[1].is_some());
}

fn refused(name: &str) -> Refusal {
    Dataset::open(bytes(name))
        .err()
        .unwrap_or_else(|| panic!("{name} was read"))
}

/// Criterion 4.
#[test]
fn other_bytes_products_and_editions_are_refused() {
    assert_eq!(
        Dataset::open(b"GRIB".to_vec()).err(),
        Some(Refusal::NotHdf5)
    );
    assert_eq!(Dataset::open(Vec::new()).err(), Some(Refusal::NotHdf5));
    assert_eq!(refused("refused-product.h5"), Refusal::Product);
    assert_eq!(refused("refused-edition.h5"), Refusal::Edition);
    assert_eq!(refused("refused-s104-edition.h5"), Refusal::Edition);
}

/// Criterion 5.
#[test]
fn other_codings_coordinates_and_instances_are_refused() {
    for name in [
        "refused-coding.h5",
        "refused-order.h5",
        "refused-southward.h5",
    ] {
        assert_eq!(refused(name), Refusal::Coding, "{name}");
    }
    for name in [
        "refused-crs.h5",
        "refused-crs-1.0.h5",
        "refused-vertical-cs.h5",
    ] {
        assert_eq!(refused(name), Refusal::Coordinates, "{name}");
    }
    assert_eq!(refused("refused-instances.h5"), Refusal::Instances);
}

/// Criterion 6.
#[test]
fn steps_that_do_not_fit_are_refused_at_once() {
    assert_eq!(refused("refused-shape.h5"), Refusal::Shape);
    assert_eq!(refused("refused-steps.h5"), Refusal::Shape);
    assert_eq!(refused("refused-times.h5"), Refusal::Times);
    assert_eq!(refused("refused-time-text.h5"), Refusal::Times);
    let data = open("s111-2.0-s100py.h5");
    assert_eq!(data.values(3).err(), Some(Refusal::Shape));
}

/// Criterion 7.
#[test]
fn a_value_outside_the_product_is_never_passed_on() {
    for name in [
        "refused-speed-high.h5",
        "refused-speed-negative.h5",
        "refused-direction.h5",
        "refused-height.h5",
        "refused-height-low.h5",
        "refused-direction-negative.h5",
    ] {
        let data = open(name);
        assert!(data.values(0).is_ok(), "{name}");
        assert_eq!(data.values(1).err(), Some(Refusal::Value), "{name}");
    }
}

/// Criterion 10.
#[test]
fn points_that_were_never_written_are_never_read_as_still_water() {
    for name in [
        "refused-never-written.h5",
        "refused-never-written-chunked.h5",
        "refused-partly-written.h5",
    ] {
        let data = open(name);
        assert!(data.values(0).is_ok(), "{name}");
        assert_eq!(data.values(1).err(), Some(Refusal::Unwritten), "{name}");
    }
}

/// Criterion 5.
#[test]
fn an_instance_datum_wins_and_must_be_a_number() {
    assert_eq!(
        open("own-datum.h5").product(),
        Product::WaterLevel {
            datum: 3,
            epsg: false
        }
    );
    assert_eq!(refused("refused-own-datum-text.h5"), Refusal::Malformed);
}

/// Criteria 5 and 7.
#[test]
fn a_grid_round_the_globe_twice_or_an_impossible_depth_is_refused() {
    assert_eq!(refused("refused-longitude.h5"), Refusal::Coordinates);
    assert_eq!(refused("refused-depth-sentinel.h5"), Refusal::Value);
    assert_eq!(refused("refused-depth-huge.h5"), Refusal::Value);
}

/// Criterion 8.
#[test]
fn a_file_over_a_limit_is_refused() {
    assert_eq!(refused("refused-huge.h5"), Refusal::TooLarge);
    let good = bytes("s111-2.0-s100py.h5");
    let limits = Limits::default();
    for limits in [
        Limits {
            file_bytes: good.len() - 1,
            ..limits
        },
        Limits {
            points: 11,
            ..limits
        },
        Limits { times: 2, ..limits },
    ] {
        assert_eq!(
            Dataset::open_with(good.clone(), limits).err(),
            Some(Refusal::TooLarge),
            "{limits:?}"
        );
    }
}

/// Criterion 9.
#[test]
fn damaged_and_cut_files_never_panic() {
    // A linear congruential generator: the same bytes on every run.
    let mut state = 0x5eed_u64;
    let mut next = move |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(state >> 33).unwrap() % below
    };
    let read = |bytes: Vec<u8>| {
        if let Ok(data) = Dataset::open(bytes) {
            for step in 0..data.times().len() {
                let _ = data.values(step);
            }
        }
    };
    for name in ["s111-1.0-noaa.h5", "s111-2.0-s100py.h5", "s104-2.0-noaa.h5"] {
        let good = bytes(name);
        for _ in 0..1_000 {
            let mut bad = good.clone();
            for _ in 0..1 + next(8) {
                let at = next(bad.len());
                bad[at] = u8::try_from(next(256)).unwrap();
            }
            read(bad);
        }
        for _ in 0..100 {
            read(good[..next(good.len())].to_vec());
        }
    }
}

/// Criterion 9. Fuzzing found this file.
#[test]
fn a_layout_whose_size_overflows_is_refused() {
    assert!(Dataset::open(bytes("crash-layout-overflow.h5")).is_err());
}

/// Criteria 8 and 9: a chunk that inflates far past its size, and a type nested deep.
#[test]
fn a_file_that_would_use_up_memory_or_the_stack_is_refused() {
    for name in ["refused-bomb.h5", "refused-nested-type.h5"] {
        let read = Dataset::open(bytes(name))
            .and_then(|data| data.fields().collect::<Result<Vec<_>, _>>().map(|_| ()));
        assert!(read.is_err(), "{name}");
    }
}
