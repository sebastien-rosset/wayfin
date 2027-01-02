#![allow(clippy::expect_used)]

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use engine_api::{Amount, ForecastQuality, Measure, Position, PrecipitationType, Sampled};
use proptest::prelude::*;

use super::{Component, Step, Values, sample};
use crate::grid::Grid;

const HOUR: i64 = 3_600_000;
const T: i64 = 1_798_588_800_000;
/// Two rows and two columns: (10, 20), (10, 21), (11, 20) and (11, 21).
const GRID: Grid = Grid {
    south: 10.0,
    west: 20.0,
    latitude_step: 1.0,
    longitude_step: 1.0,
    rows: 2,
    columns: 2,
};
const EAST: Component = Component::WindEastward;
const NORTH: Component = Component::WindNorthward;
const PRESSURE: Component = Component::Scalar(Measure::Pressure);
const GUST: Component = Component::Scalar(Measure::Gust);
const WAVES: Component = Component::Scalar(Measure::MeanWaveDirection);

/// Fields in memory: the steps and the values of each, row by row.
#[derive(Default)]
struct Memory {
    steps: Vec<Step>,
    values: HashMap<u64, [Option<f64>; 4]>,
}

impl Values for Memory {
    type Error = &'static str;

    fn value(&mut self, field: u64, row: usize, column: usize) -> Result<Option<f64>, Self::Error> {
        assert!(row < 2 && column < 2, "a point outside the grid");
        Ok(self.values.get(&field).ok_or("no such field")?[row * 2 + column])
    }
}

impl Memory {
    fn add(
        &mut self,
        component: Component,
        valid: i64,
        interval_start: Option<i64>,
        values: [Option<f64>; 4],
    ) -> &mut Self {
        let field = self.steps.len() as u64 + 1;
        self.steps.push(Step {
            field,
            component,
            valid,
            interval_start,
            grid: GRID,
        });
        self.values.insert(field, values);
        self
    }

    fn step(&mut self, component: Component, valid: i64, values: [f64; 4]) -> &mut Self {
        self.add(component, valid, None, values.map(Some))
    }

    fn all(&mut self, component: Component, valid: i64, value: f64) -> &mut Self {
        self.step(component, valid, [value; 4])
    }

    fn at(&mut self, latitude: f64, longitude: f64, time: i64) -> Vec<Sampled> {
        let steps = self.steps.clone();
        let position = Position::from_degrees(latitude, longitude).expect("position");
        sample(&steps, self, position, time).expect("sample")
    }

    /// The one measure that the fields have.
    fn one(&mut self, latitude: f64, longitude: f64, time: i64) -> Sampled {
        let all = self.at(latitude, longitude, time);
        assert_eq!(all.len(), 1, "{all:?}");
        all[0]
    }
}

fn number(sampled: Sampled) -> f64 {
    match sampled.amount {
        Some(Amount::Number(value)) => value,
        other => panic!("not a number: {other:?}"),
    }
}

fn direction(sampled: Sampled) -> f64 {
    match sampled.amount {
        Some(Amount::From(value)) => value,
        other => panic!("not a direction: {other:?}"),
    }
}

fn wind(sampled: Sampled) -> (f64, f64) {
    match sampled.amount {
        Some(Amount::Wind { speed, from }) => (speed, from),
        other => panic!("not a wind: {other:?}"),
    }
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} {b}");
}

/// Two directions, the short way round.
fn same_direction(a: f64, b: f64) {
    assert!((0.0..TAU).contains(&a), "{a} is not in [0, a turn)");
    let apart = (a - b).rem_euclid(TAU);
    assert!(apart.min(TAU - apart) < 1e-9, "{a} {b}");
}

fn no_value(sampled: Sampled, quality: ForecastQuality) {
    assert_eq!((sampled.quality, sampled.amount), (quality, None));
}

/// The wind that blows from `from` degrees.
fn blowing(speed: f64, from: f64) -> (f64, f64) {
    let from = from.to_radians();
    (-speed * from.sin(), -speed * from.cos())
}

/// SPEC-0220, criterion 2: on a grid point at a time step the value is the field's.
#[test]
fn a_grid_point_at_a_time_step_is_exact() {
    let mut memory = Memory::default();
    memory.step(PRESSURE, T, [1.0, 2.0, 3.0, 4.0]);
    for (latitude, longitude, value) in [(10.0, 20.0, 1.0), (10.0, 21.0, 2.0), (11.0, 21.0, 4.0)] {
        let sampled = memory.one(latitude, longitude, T);
        assert_eq!(sampled.measure, Measure::Pressure);
        assert_eq!(sampled.quality, ForecastQuality::Exact);
        close(number(sampled), value);
    }
}

/// SPEC-0220, criterion 3: bilinear in space and linear in time.
#[test]
fn between_points_and_steps_the_value_is_interpolated() {
    let mut memory = Memory::default();
    memory.step(PRESSURE, T, [0.0, 10.0, 20.0, 30.0]).step(
        PRESSURE,
        T + 3 * HOUR,
        [30.0, 40.0, 50.0, 60.0],
    );
    let space = memory.one(10.25, 20.75, T);
    assert_eq!(space.quality, ForecastQuality::Interpolated);
    close(number(space), 12.5);
    let time = memory.one(10.0, 20.0, T + HOUR);
    assert_eq!(time.quality, ForecastQuality::Interpolated);
    close(number(time), 10.0);
    close(number(memory.one(10.25, 20.75, T + 2 * HOUR)), 32.5);
}

/// SPEC-0220, criterion 2: wind is a speed and the direction it comes from, in [0, a turn).
#[test]
fn wind_is_given_as_the_direction_it_comes_from() {
    for from in [0.0, 90.0, 180.0, 270.0, 315.0] {
        let (u, v) = blowing(5.0, from);
        let mut memory = Memory::default();
        memory.all(EAST, T, u).all(NORTH, T, v);
        let sampled = memory.one(10.0, 20.0, T);
        assert_eq!(sampled.measure, Measure::Wind);
        assert_eq!(sampled.quality, ForecastQuality::Exact);
        let (speed, got) = wind(sampled);
        close(speed, 5.0);
        same_direction(got, f64::to_radians(from));
    }
}

/// SPEC-0220, criterion 3: wind is interpolated as its components, in time and in space.
#[test]
fn wind_is_interpolated_as_its_components() {
    let (west_u, west_v) = blowing(10.0, 350.0);
    let (east_u, east_v) = blowing(10.0, 10.0);
    let mut memory = Memory::default();
    memory
        .all(EAST, T, west_u)
        .all(NORTH, T, west_v)
        .all(EAST, T + HOUR, east_u)
        .all(NORTH, T + HOUR, east_v);
    let (speed, from) = wind(memory.one(10.0, 20.0, T + HOUR / 2));
    close(speed, 10.0 * 10.0_f64.to_radians().cos());
    same_direction(from, 0.0);

    // Opposite winds east and west of a place leave nothing between them.
    let mut memory = Memory::default();
    memory
        .step(EAST, T, [5.0, -5.0, 5.0, -5.0])
        .all(NORTH, T, 0.0);
    close(wind(memory.one(10.0, 20.5, T)).0, 0.0);
}

/// SPEC-0220, criterion 3: 350 and 10 degrees give 0, not 180, in space and in time.
#[test]
fn a_wave_direction_goes_round_the_circle() {
    let a = 350.0_f64.to_radians();
    let b = 10.0_f64.to_radians();
    let mut memory = Memory::default();
    memory.step(WAVES, T, [a, b, a, b]);
    same_direction(direction(memory.one(10.5, 20.5, T)), 0.0);
    let mut memory = Memory::default();
    memory.all(WAVES, T, a).all(WAVES, T + HOUR, b);
    same_direction(direction(memory.one(10.0, 20.0, T + HOUR / 2)), 0.0);
}

/// SPEC-0220, criterion 3: opposite directions have no mean; whatever is said is a direction.
#[test]
fn opposite_directions_do_not_give_a_number_that_is_none() {
    let mut memory = Memory::default();
    memory.step(WAVES, T, [0.0, PI, 0.0, PI]);
    if let Some(Amount::From(from)) = memory.one(10.0, 20.5, T).amount {
        assert!((0.0..TAU).contains(&from), "{from}");
    }
}

/// SPEC-0220, criterion 3: a missing point nearest to the place makes the value missing.
#[test]
fn the_nearest_point_missing_is_missing() {
    let mut memory = Memory::default();
    memory.add(PRESSURE, T, None, [None, Some(2.0), Some(3.0), Some(4.0)]);
    no_value(memory.one(10.0, 20.0, T), ForecastQuality::Missing);
    no_value(memory.one(10.1, 20.1, T), ForecastQuality::Missing);
}

/// SPEC-0220, criterion 3: another missing point is left out and the others count for more.
#[test]
fn another_missing_point_is_left_out() {
    let mut memory = Memory::default();
    memory.add(
        PRESSURE,
        T,
        None,
        [Some(10.0), Some(20.0), Some(30.0), None],
    );
    // Weights 9/16, 3/16 and 3/16; the fourth, 1/16, is missing.
    let sampled = memory.one(10.25, 20.25, T);
    assert_eq!(sampled.quality, ForecastQuality::Interpolated);
    close(
        number(sampled),
        (9.0 * 10.0 + 3.0 * 20.0 + 3.0 * 30.0) / 15.0,
    );
    // On a point, a missing neighbour does not matter.
    close(number(memory.one(10.0, 21.0, T)), 20.0);
}

/// SPEC-0220, criterion 3: one component missing at the nearest point leaves no wind.
#[test]
fn a_wind_with_one_component_missing_is_missing() {
    let mut memory = Memory::default();
    memory
        .all(EAST, T, 1.0)
        .add(NORTH, T, None, [None, Some(1.0), Some(1.0), Some(1.0)]);
    no_value(memory.one(10.0, 20.0, T), ForecastQuality::Missing);
}

/// SPEC-0220, criterion 3: a value is not made from one of the two steps alone.
#[test]
fn a_step_missing_on_one_side_of_a_time_is_missing() {
    let mut memory = Memory::default();
    memory
        .all(PRESSURE, T, 1.0)
        .add(PRESSURE, T + HOUR, None, [None; 4]);
    no_value(
        memory.one(10.0, 20.0, T + HOUR / 2),
        ForecastQuality::Missing,
    );
    close(number(memory.one(10.0, 20.0, T)), 1.0);
}

/// SPEC-0220, criterion 4: outside the steps there is no value, never the nearest one.
#[test]
fn outside_the_steps_is_beyond_the_horizon() {
    let mut memory = Memory::default();
    memory
        .all(PRESSURE, T, 1.0)
        .all(PRESSURE, T + HOUR, 2.0)
        .all(EAST, T, 1.0)
        .all(NORTH, T, 1.0);
    for time in [i64::MIN, 0, T - 1, T + HOUR + 1, i64::MAX] {
        let all = memory.at(10.0, 20.0, time);
        assert_eq!(all.len(), 2);
        for sampled in all {
            no_value(sampled, ForecastQuality::BeyondHorizon);
        }
    }
    // Each measure has its own horizon.
    let all = memory.at(10.0, 20.0, T + HOUR);
    no_value(all[0], ForecastQuality::BeyondHorizon);
    close(number(all[1]), 2.0);
}

/// SPEC-0220, criterion 3: a value over an interval holds from its start to its end.
#[test]
fn a_value_over_an_interval_is_not_interpolated() {
    let mut memory = Memory::default();
    memory.add(GUST, T + HOUR, Some(T), [Some(8.0); 4]).add(
        GUST,
        T + 2 * HOUR,
        Some(T + HOUR),
        [Some(12.0); 4],
    );
    for (time, value) in [
        (T, 8.0),
        (T + HOUR / 4, 8.0),
        (T + HOUR + 1, 12.0),
        (T + 2 * HOUR, 12.0),
    ] {
        let sampled = memory.one(10.0, 20.0, time);
        assert_eq!(sampled.quality, ForecastQuality::Exact, "{time}");
        close(number(sampled), value);
    }
    for time in [T - 1, T + 2 * HOUR + 1] {
        no_value(memory.one(10.0, 20.0, time), ForecastQuality::BeyondHorizon);
    }
}

/// SPEC-0220, criteria 3 and 4: between two intervals that do not touch a time there is no value.
#[test]
fn a_gap_between_intervals_is_missing() {
    let mut memory = Memory::default();
    memory.add(GUST, T + HOUR, Some(T), [Some(8.0); 4]).add(
        GUST,
        T + 4 * HOUR,
        Some(T + 3 * HOUR),
        [Some(12.0); 4],
    );
    no_value(
        memory.one(10.0, 20.0, T + 2 * HOUR),
        ForecastQuality::Missing,
    );
}

/// SPEC-0220, criterion 3: where a value at one time and an interval both apply, the first is used.
#[test]
fn a_value_at_the_time_itself_comes_before_an_interval() {
    let mut memory = Memory::default();
    memory
        .add(GUST, T + HOUR, Some(T), [Some(20.0); 4])
        .all(GUST, T, 5.0);
    close(number(memory.one(10.0, 20.0, T)), 5.0);
    close(number(memory.one(10.0, 20.0, T + HOUR / 2)), 20.0);
}

/// SPEC-0220, criteria 2 and 5: measures come in their order, and none where no grid covers.
#[test]
fn measures_are_in_order_and_an_uncovered_place_has_none() {
    let mut memory = Memory::default();
    memory
        .all(WAVES, T, 1.0)
        .all(PRESSURE, T, 2.0)
        .all(NORTH, T, 3.0)
        .all(GUST, T, 4.0)
        .all(EAST, T, 5.0);
    let measures: Vec<Measure> = memory.at(10.0, 20.0, T).iter().map(|s| s.measure).collect();
    assert_eq!(
        measures,
        [
            Measure::Wind,
            Measure::Gust,
            Measure::Pressure,
            Measure::MeanWaveDirection
        ]
    );
    assert!(memory.at(12.0, 20.0, T).is_empty());
}

/// SPEC-0220, criterion 2: a value that cannot be read is an error, not a missing value.
#[test]
fn a_value_that_cannot_be_read_is_an_error() {
    let mut memory = Memory::default();
    memory.all(PRESSURE, T, 1.0);
    memory.values.clear();
    let steps = memory.steps.clone();
    let position = Position::from_degrees(10.0, 20.0).expect("position");
    assert_eq!(
        sample(&steps, &mut memory, position, T),
        Err("no such field")
    );
}

proptest! {
    /// SPEC-0220, criterion 3: no result lies outside the values it was made from.
    #[test]
    fn a_result_is_within_the_values_it_was_made_from(
        first in prop::array::uniform4(-1e5..1e5_f64),
        second in prop::array::uniform4(-1e5..1e5_f64),
        latitude in 10.0..=11.0_f64,
        longitude in 20.0..=21.0_f64,
        after in 0..=HOUR,
    ) {
        let mut memory = Memory::default();
        memory.step(PRESSURE, T, first).step(PRESSURE, T + HOUR, second);
        let value = number(memory.one(latitude, longitude, T + after));
        let all = first.iter().chain(&second);
        let low = all.clone().copied().fold(f64::INFINITY, f64::min);
        let high = all.copied().fold(f64::NEG_INFINITY, f64::max);
        prop_assert!(value >= low - 1e-6 && value <= high + 1e-6, "{value}");
    }
}

/// SPEC-0220, criteria 3 and 7: steps of another area of the run are not between those of this one,
/// and where two grids have a time, the finer one answers, then the later one.
#[test]
fn only_the_grids_that_cover_the_place_take_part() {
    let mut memory = Memory::default();
    memory
        .all(PRESSURE, T, 1.0)
        .all(PRESSURE, T + 2 * HOUR, 3.0)
        .all(PRESSURE, T + HOUR, 50.0);
    memory.steps[2].grid.south = 40.0;
    let between = memory.one(10.0, 20.0, T + HOUR);
    close(number(between), 2.0);

    let mut memory = Memory::default();
    memory
        .all(PRESSURE, T, 1.0)
        .all(PRESSURE, T, 2.0)
        .all(PRESSURE, T, 3.0);
    memory.steps[2].grid.latitude_step = 2.0;
    close(number(memory.one(10.0, 20.0, T)), 2.0);
}

/// SPEC-0261, criteria 2 and 3: a current is given where it flows to, between steps through its
/// components, and not at all with one component missing.
#[test]
fn a_current_flows_towards_and_is_interpolated_as_components() {
    let mut memory = Memory::default();
    memory
        .add(Component::CurrentEastward, T, None, [Some(1.0); 4])
        .add(Component::CurrentNorthward, T, None, [Some(0.0); 4])
        .add(Component::CurrentEastward, T + HOUR, None, [Some(0.0); 4])
        .add(Component::CurrentNorthward, T + HOUR, None, [Some(1.0); 4]);
    let position = Position::from_degrees(10.0, 20.0).expect("position");
    let current = |memory: &mut Memory, time| {
        let steps = memory.steps.clone();
        let all = sample(&steps, memory, position, time).expect("sample");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].measure, Measure::Current);
        all[0].amount
    };
    let Some(Amount::Current { speed, towards }) = current(&mut memory, T) else {
        panic!("a current");
    };
    assert!((speed - 1.0).abs() < 1e-9 && (towards - PI / 2.0).abs() < 1e-9);
    let Some(Amount::Current { speed, towards }) = current(&mut memory, T + HOUR / 2) else {
        panic!("a current");
    };
    assert!((speed - 0.5_f64.sqrt()).abs() < 1e-9 && (towards - PI / 4.0).abs() < 1e-9);
    memory.values.insert(2, [None; 4]);
    assert_eq!(current(&mut memory, T), None);
}

const CLOUD: Component = Component::Scalar(Measure::CloudCover);
const RATE: Component = Component::Scalar(Measure::Precipitation);
const TOTAL: Component = Component::PrecipitationTotal;

impl Memory {
    /// A total of the same value at every point, from `T` to `hours` later.
    fn total(&mut self, hours: i64, value: f64) -> &mut Self {
        self.add(TOTAL, T + hours * HOUR, Some(T), [Some(value); 4])
    }

    fn rain(&mut self, time: i64) -> (ForecastQuality, Option<f64>) {
        let got = self.one(10.0, 20.0, time);
        assert_eq!(got.measure, Measure::Precipitation);
        let amount = got.amount.map(|amount| match amount {
            Amount::Number(value) => value,
            other => panic!("not a number: {other:?}"),
        });
        (got.quality, amount)
    }
}

// SPEC-0305, criterion 4
#[test]
fn cloud_and_a_rate_are_interpolated_and_come_after_pressure() {
    let mut memory = Memory::default();
    memory
        .all(CLOUD, T, 0.2)
        .all(CLOUD, T + HOUR, 0.6)
        .all(RATE, T, 0.001)
        .all(RATE, T + HOUR, 0.003)
        .all(PRESSURE, T, 101_000.0);
    let got = memory.at(10.0, 20.0, T + HOUR / 2);
    let measures: Vec<_> = got.iter().map(|sampled| sampled.measure).collect();
    assert_eq!(
        measures,
        [
            Measure::Pressure,
            Measure::CloudCover,
            Measure::Precipitation
        ]
    );
    assert!((number(got[1]) - 0.4).abs() < 1e-12, "{got:?}");
    assert!((number(got[2]) - 0.002).abs() < 1e-12, "{got:?}");
}

// SPEC-0305, criterion 5: the mean rate between two totals holds for the time between them.
#[test]
fn totals_give_the_mean_rate_of_each_period() {
    let mut memory = Memory::default();
    // 3.6 kg/m² in the first hour, 14.4 in the two after it.
    memory.total(3, 18.0).total(1, 3.6);
    let first = Some(3.6 / 3_600.0);
    let second = Some(14.4 / 7_200.0);
    let close = |got: (ForecastQuality, Option<f64>), want: Option<f64>| {
        assert_eq!(got.0, ForecastQuality::Exact);
        let (got, want) = (got.1.expect("a rate"), want.expect("a rate"));
        assert!((got - want).abs() < 1e-12, "{got} {want}");
    };
    close(memory.rain(T), first);
    close(memory.rain(T + HOUR / 2), first);
    // Where they meet, the one that ends there.
    close(memory.rain(T + HOUR), first);
    close(memory.rain(T + HOUR + 1), second);
    close(memory.rain(T + 3 * HOUR), second);
    for time in [T - 1, T + 3 * HOUR + 1] {
        assert_eq!(memory.rain(time), (ForecastQuality::BeyondHorizon, None));
    }
}

// SPEC-0305, criterion 5: buckets that do not touch, and one inside another.
#[test]
fn totals_of_other_starts_are_periods_of_their_own() {
    let mut memory = Memory::default();
    memory.add(TOTAL, T + HOUR, Some(T), [Some(3.6); 4]).add(
        TOTAL,
        T + 4 * HOUR,
        Some(T + 3 * HOUR),
        [Some(7.2); 4],
    );
    assert_eq!(memory.rain(T + 2 * HOUR), (ForecastQuality::Missing, None));
    assert_eq!(memory.rain(T + 7 * HOUR / 2).1, Some(7.2 / 3_600.0));
    // A longer total from another start over both: the shorter period answers.
    memory.add(TOTAL, T + 4 * HOUR, Some(T - HOUR), [Some(100.0); 4]);
    assert_eq!(memory.rain(T + 7 * HOUR / 2).1, Some(7.2 / 3_600.0));
    assert_eq!(memory.rain(T + 2 * HOUR).1, Some(100.0 / 18_000.0));
}

// SPEC-0305, criterion 5: a total over no time says nothing, and a smaller later one no less
// than none.
#[test]
fn totals_never_give_rain_below_zero_or_over_no_time() {
    let mut memory = Memory::default();
    memory.add(TOTAL, T, Some(T), [Some(0.0); 4]);
    assert!(memory.at(10.0, 20.0, T).is_empty());
    memory.total(1, 5.0).total(2, 4.999);
    assert_eq!(memory.rain(T + 2 * HOUR).1, Some(0.0));
}

// SPEC-0305, criterion 5: a point with no total, now or before, has no rate.
#[test]
fn a_missing_total_gives_no_rate() {
    let mut memory = Memory::default();
    memory
        .add(TOTAL, T + HOUR, Some(T), [None; 4])
        .total(2, 7.2);
    assert_eq!(memory.rain(T + HOUR), (ForecastQuality::Missing, None));
    assert_eq!(memory.rain(T + 2 * HOUR), (ForecastQuality::Missing, None));
}

// SPEC-0305, criterion 6
#[test]
fn a_rate_answers_before_a_total() {
    let mut memory = Memory::default();
    memory.total(1, 36.0).all(RATE, T + HOUR, 0.001);
    assert_eq!(memory.rain(T + HOUR).1, Some(0.001));
}

// SPEC-0305, criterion 5: a total is taken only from one on the same grid.
#[test]
fn totals_of_two_grids_are_not_taken_from_each_other() {
    let mut memory = Memory::default();
    memory.total(1, 50.0);
    let coarse = Grid {
        latitude_step: 2.0,
        longitude_step: 2.0,
        ..GRID
    };
    memory.total(1, 3.6).total(2, 10.8);
    memory.steps[0].grid = coarse;
    // The finer grid answers, from its own totals alone.
    assert_eq!(memory.rain(T + HOUR).1, Some(3.6 / 3_600.0));
    let later = memory.rain(T + 2 * HOUR).1.expect("a rate");
    assert!((later - 7.2 / 3_600.0).abs() < 1e-12, "{later}");
}

const LOW: Component = Component::Scalar(Measure::LowCloud);
const SIGHT: Component = Component::Scalar(Measure::Visibility);
const TYPE: Component = Component::Scalar(Measure::PrecipitationType);

fn kind(sampled: Sampled) -> PrecipitationType {
    match sampled.amount {
        Some(Amount::Precipitation(kind)) => kind,
        other => panic!("not a type: {other:?}"),
    }
}

// SPEC-0355, criterion 5: layers and visibility are interpolated as cloud is.
#[test]
fn layers_and_visibility_are_interpolated() {
    let mut memory = Memory::default();
    memory
        .all(LOW, T, 0.2)
        .all(LOW, T + HOUR, 0.6)
        .all(SIGHT, T, 200.0)
        .all(SIGHT, T + HOUR, 1_000.0);
    let got = memory.at(10.0, 20.0, T + HOUR / 2);
    let measures: Vec<_> = got.iter().map(|sampled| sampled.measure).collect();
    assert_eq!(measures, [Measure::LowCloud, Measure::Visibility]);
    assert!((number(got[0]) - 0.4).abs() < 1e-12, "{got:?}");
    assert!((number(got[1]) - 600.0).abs() < 1e-9, "{got:?}");
}

// SPEC-0355, criterion 6: a type is that of the nearest point at the nearest time, not a mean.
#[test]
fn a_type_is_not_interpolated() {
    let mut memory = Memory::default();
    // Snow (3) at (10, 20), rain (1) elsewhere, then none.
    memory
        .step(TYPE, T, [3.0, 1.0, 1.0, 1.0])
        .all(TYPE, T + HOUR, 0.0);
    let got = memory.one(10.0, 20.0, T);
    assert_eq!(kind(got), PrecipitationType::Snow);
    assert_eq!(got.quality, ForecastQuality::Exact);
    let between = memory.one(10.4, 20.4, T + HOUR / 2 - 1);
    assert_eq!(kind(between), PrecipitationType::Snow);
    assert_eq!(between.quality, ForecastQuality::Interpolated);
    assert_eq!(kind(memory.one(10.6, 20.0, T)), PrecipitationType::Rain);
    // Two steps as near: the later one.
    assert_eq!(
        kind(memory.one(10.0, 20.0, T + HOUR / 2)),
        PrecipitationType::None
    );
    let after = memory.one(10.0, 20.0, T + 2 * HOUR);
    assert_eq!(after.quality, ForecastQuality::BeyondHorizon);
    assert_eq!(after.amount, None);
}

// SPEC-0355, criterion 6: the four flags put together.
#[test]
fn flags_are_put_together_into_a_type() {
    use PrecipitationType::{FreezingRain, IcePellets, Mixed, None, Rain, Snow};
    for (flags, want) in [
        ([0, 0, 0, 0], None),
        ([1, 0, 0, 0], Rain),
        ([1, 1, 0, 1], FreezingRain),
        ([0, 0, 1, 0], IcePellets),
        ([0, 0, 0, 1], Snow),
        ([1, 0, 0, 1], Mixed),
        ([0, 0, 1, 1], Mixed),
    ] {
        let mut memory = Memory::default();
        let components = [
            Component::RainFlag,
            Component::FreezingRainFlag,
            Component::IcePelletsFlag,
            Component::SnowFlag,
        ];
        for (component, flag) in components.into_iter().zip(flags) {
            memory.all(component, T, f64::from(flag));
        }
        let got = memory.one(10.0, 20.0, T);
        assert_eq!(got.measure, Measure::PrecipitationType);
        assert_eq!(kind(got), want, "{flags:?}");
    }
}

// SPEC-0355, criterion 6: a type without all its flags is no type; a dataset's own type answers.
#[test]
fn a_missing_flag_gives_no_type_and_a_type_answers_before_flags() {
    let mut memory = Memory::default();
    memory.all(Component::RainFlag, T, 1.0);
    let got = memory.one(10.0, 20.0, T);
    assert_eq!(got.quality, ForecastQuality::Missing);
    assert_eq!(got.amount, Option::None);
    memory.all(TYPE, T, 3.0);
    assert_eq!(kind(memory.one(10.0, 20.0, T)), PrecipitationType::Snow);
}
