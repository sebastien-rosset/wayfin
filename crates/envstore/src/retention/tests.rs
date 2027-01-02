//! SPEC-0340, criteria 1 to 5.

use engine_api::{
    Area, DatasetId, DatasetSummary, Measure, ModelRun, Source, WaterProduct, WaterRun,
};

use super::outdated;

const HOUR: i64 = 3_600_000;
const NOW: i64 = 2_000_000_000_000;

fn area(west: f64, east: f64) -> Area {
    Area {
        south: 30.0,
        north: 40.0,
        west,
        east,
    }
}

/// A model run started `age` hours ago that reaches `ahead` hours from now.
fn run(id: u64, age: i64, ahead: i64) -> DatasetSummary {
    DatasetSummary {
        id: DatasetId(id),
        source: Source::Model(ModelRun {
            centre: 7,
            process: 0,
            run: NOW - age * HOUR,
            member: None,
        }),
        measures: vec![Measure::Wind, Measure::Gust],
        area: area(-130.0, -110.0),
        first: NOW - age * HOUR,
        last: NOW + ahead * HOUR,
        bytes: 1,
    }
}

fn removed(datasets: &[DatasetSummary]) -> Vec<u64> {
    let mut ids: Vec<u64> = outdated(datasets, NOW).iter().map(|id| id.0).collect();
    ids.sort_unstable();
    ids
}

/// Criterion 1: however old, the only or the newest run stays.
#[test]
fn the_newest_run_of_a_series_stays() {
    assert_eq!(removed(&[run(1, 2_000, -1_000)]), Vec::<u64>::new());
    assert_eq!(removed(&[run(1, 2_000, -1_000), run(2, 1_000, -500)]), [1]);
}

/// Criterion 2.
#[test]
fn a_past_run_with_a_later_one_goes_after_48_hours() {
    let newer = run(2, 6, 100);
    assert_eq!(
        removed(&[run(1, 200, -48), newer.clone()]),
        Vec::<u64>::new()
    );
    let mut older = run(1, 200, -48);
    older.last -= 1;
    assert_eq!(removed(&[older, newer]), [1]);
}

/// Criterion 3.
#[test]
fn two_covering_runs_replace_one() {
    let first = run(1, 18, 100);
    let second = run(2, 12, 106);
    let third = run(3, 6, 112);
    assert_eq!(removed(&[first.clone(), second.clone()]), Vec::<u64>::new());
    assert_eq!(removed(&[third, first, second]), [1]);
}

/// Criterion 4.
#[test]
fn a_later_run_that_has_less_does_not_cover() {
    let first = run(1, 18, 100);
    let cover = run(2, 12, 106);
    let mut short = run(3, 6, 99);
    let mut fewer = run(3, 6, 112);
    fewer.measures = vec![Measure::Wind];
    let mut smaller = run(3, 6, 112);
    smaller.area = area(-125.0, -110.0);
    short.bytes = 2;
    for other in [short, fewer, smaller] {
        assert_eq!(
            removed(&[first.clone(), cover.clone(), other.clone()]),
            Vec::<u64>::new(),
            "{other:?}"
        );
    }
}

/// Criterion 4: areas across the 180th meridian, and every longitude.
#[test]
fn covering_follows_longitudes_round_the_world() {
    let with = |old: Area, new: Area| {
        let mut first = run(1, 18, 100);
        first.area = old;
        let mut second = run(2, 12, 106);
        second.area = new;
        let mut third = run(3, 6, 112);
        third.area = new;
        removed(&[first, second, third])
    };
    assert_eq!(with(area(170.0, -170.0), area(160.0, -160.0)), [1]);
    assert_eq!(with(area(175.0, 179.0), area(160.0, -160.0)), [1]);
    assert_eq!(with(area(170.0, -170.0), area(-180.0, 180.0)), [1]);
    assert_eq!(with(area(10.0, 20.0), area(-180.0, 180.0)), [1]);
    assert_eq!(
        with(area(170.0, -170.0), area(160.0, 175.0)),
        Vec::<u64>::new()
    );
    assert_eq!(
        with(area(-180.0, 180.0), area(170.0, -170.0)),
        Vec::<u64>::new()
    );
    assert_eq!(with(area(10.0, 20.0), area(15.0, 12.0)), Vec::<u64>::new());
}

/// Criterion 5.
#[test]
fn another_series_changes_nothing() {
    let old = run(1, 200, -100);
    let mut member = run(2, 6, 100);
    let mut process = run(3, 6, 100);
    let mut water = run(4, 6, 100);
    if let Source::Model(source) = &mut member.source {
        source.member = Some(1);
    }
    if let Source::Model(source) = &mut process.source {
        source.process = 1;
    }
    water.source = Source::Water(WaterRun {
        product: WaterProduct::Level {
            datum: 12,
            epsg: false,
        },
        area: "Bay".to_owned(),
        start: NOW,
        issued: NOW,
    });
    assert_eq!(removed(&[old, member, process, water]), Vec::<u64>::new());
}

/// Criteria 1, 3 and 5: water datasets of one product and area name are a series.
#[test]
fn water_runs_of_one_area_are_a_series() {
    let water = |id: u64, age: i64, name: &str| {
        let mut set = run(id, age, -age);
        set.source = Source::Water(WaterRun {
            product: WaterProduct::Level {
                datum: 12,
                epsg: false,
            },
            area: name.to_owned(),
            start: NOW - age * HOUR,
            issued: NOW - age * HOUR,
        });
        set
    };
    assert_eq!(
        removed(&[
            water(1, 100, "Bay"),
            water(2, 60, "Bay"),
            water(3, 100, "Sound")
        ]),
        [1]
    );
}
