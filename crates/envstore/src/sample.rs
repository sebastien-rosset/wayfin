//! What a dataset says of a place and time (SPEC-0220, "Interpolation").

use std::f64::consts::TAU;

use engine_api::{Amount, ForecastQuality, Measure, Position, PrecipitationType, Sampled};

use crate::grid::Grid;

/// What a stored field holds: a measure, or one component of the wind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Component {
    /// Wind towards the east, m/s.
    WindEastward,
    /// Wind towards the north, m/s.
    WindNorthward,
    /// Current towards the east, m/s.
    CurrentEastward,
    /// Current towards the north, m/s.
    CurrentNorthward,
    /// Precipitation accumulated over the step's interval, kg/m² (SPEC-0305).
    PrecipitationTotal,
    /// 1 where rain falls, else 0 (SPEC-0355).
    RainFlag,
    /// 1 where rain freezes, else 0.
    FreezingRainFlag,
    /// 1 where ice pellets fall, else 0.
    IcePelletsFlag,
    /// 1 where snow falls, else 0.
    SnowFlag,
    /// Any measure but the wind and the current. Directions are in radians.
    Scalar(Measure),
}

/// One time step of one component. Times are in milliseconds since 1970 UTC.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    /// What the store knows the field as.
    pub field: u64,
    /// What it holds.
    pub component: Component,
    /// The valid time; for an interval, its end.
    pub valid: i64,
    /// The start of the interval the value covers; `None` for a value at one time.
    pub interval_start: Option<i64>,
    /// Where its values are.
    pub grid: Grid,
}

/// Where the values of fields come from.
pub trait Values {
    /// Why reading fails.
    type Error;

    /// The value of one point, or `None` when the field has none there.
    ///
    /// # Errors
    ///
    /// When the store fails.
    fn value(&mut self, field: u64, row: usize, column: usize) -> Result<Option<f64>, Self::Error>;
}

/// What the steps of one dataset say of a place and time, in the order of [`Measure`]; empty when
/// none of its grids covers the place.
///
/// # Errors
///
/// When a value cannot be read.
pub fn sample<V: Values>(
    steps: &[Step],
    values: &mut V,
    position: Position,
    time: i64,
) -> Result<Vec<Sampled>, V::Error> {
    let mut sampled = Vec::new();
    // Which components there are, so that a measure the dataset lacks costs no pass over its steps.
    let mut held: Vec<Component> = Vec::new();
    for step in steps {
        if !held.contains(&step.component) {
            held.push(step.component);
        }
    }
    for measure in MEASURES {
        if measure == Measure::PrecipitationType {
            sampled.extend(precipitation_type(steps, &held, values, position, time)?);
            continue;
        }
        let there = match measure {
            Measure::Wind => held.contains(&Component::WindEastward),
            Measure::Current => held.contains(&Component::CurrentEastward),
            // Rain may be there as a rate or as totals.
            Measure::Precipitation => true,
            _ => held.contains(&Component::Scalar(measure)),
        };
        if !there {
            continue;
        }
        let kind = Kind::of(measure);
        let times = times_of(steps, measure, position);
        if times.is_empty() {
            if measure == Measure::Precipitation {
                sampled.extend(from_totals(steps, values, position, time)?);
            }
            continue;
        }
        let (mut quality, mut amount) = (ForecastQuality::Missing, None);
        match choose(&times, time) {
            Chosen::Outside => quality = ForecastQuality::BeyondHorizon,
            Chosen::Gap => {}
            Chosen::One(at) => {
                if let Some((value, on_point)) = in_space(at, kind, values, position)? {
                    amount = kind.amount(value);
                    if amount.is_some() {
                        quality = if on_point {
                            ForecastQuality::Exact
                        } else {
                            ForecastQuality::Interpolated
                        };
                    }
                }
            }
            Chosen::Between(before, after, part) => {
                let first = in_space(before, kind, values, position)?;
                let second = in_space(after, kind, values, position)?;
                if let (Some((first, _)), Some((second, _))) = (first, second) {
                    let mix = |k: usize| first[k] + (second[k] - first[k]) * part;
                    amount = kind.amount([mix(0), mix(1)]);
                    if amount.is_some() {
                        quality = ForecastQuality::Interpolated;
                    }
                }
            }
        }
        sampled.push(Sampled {
            measure,
            quality,
            amount,
        });
    }
    Ok(sampled)
}

/// Every measure, in their order.
const MEASURES: [Measure; 18] = [
    Measure::Wind,
    Measure::Gust,
    Measure::Pressure,
    Measure::CloudCover,
    Measure::LowCloud,
    Measure::MiddleCloud,
    Measure::HighCloud,
    Measure::Precipitation,
    Measure::PrecipitationType,
    Measure::Visibility,
    Measure::WaveHeight,
    Measure::PrimaryWaveDirection,
    Measure::MeanWaveDirection,
    Measure::PrimaryWavePeriod,
    Measure::MeanWavePeriod,
    Measure::PeakWavePeriod,
    Measure::Current,
    Measure::WaterLevel,
];

/// How the two numbers that a measure is interpolated as are made and read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A number and nothing.
    Number,
    /// The sine and cosine of a direction.
    Direction,
    /// The eastward and northward components of the wind.
    Wind,
    /// Those of the current.
    Current,
}

impl Kind {
    fn of(measure: Measure) -> Self {
        match measure {
            Measure::Wind => Self::Wind,
            Measure::Current => Self::Current,
            Measure::PrimaryWaveDirection | Measure::MeanWaveDirection => Self::Direction,
            _ => Self::Number,
        }
    }

    /// `None` where directions cancel each other out.
    fn amount(self, [a, b]: [f64; 2]) -> Option<Amount> {
        let turn = |angle: f64| {
            let angle = angle.rem_euclid(TAU);
            // A hair under no angle rounds to a whole turn.
            if angle < TAU { angle } else { 0.0 }
        };
        match self {
            Self::Number => Some(Amount::Number(a)),
            Self::Direction => (a.hypot(b) > 1e-6).then(|| Amount::From(turn(a.atan2(b)))),
            Self::Wind => Some(Amount::Wind {
                speed: a.hypot(b),
                from: turn((-a).atan2(-b)),
            }),
            Self::Current => Some(Amount::Current {
                speed: a.hypot(b),
                towards: turn(a.atan2(b)),
            }),
        }
    }
}

/// One time of one measure: its step, and for wind and current the northward one beside it.
#[derive(Clone, Copy)]
struct At<'a> {
    first: &'a Step,
    north: Option<&'a Step>,
}

/// The times of a measure on the grids that cover the place, one step each: where there are
/// several, the finest, and of those the one kept last.
fn times_of(steps: &[Step], measure: Measure, position: Position) -> Vec<At<'_>> {
    let covering = |component: Component| {
        steps.iter().filter(move |step| {
            step.component == component && step.grid.stencil(position).is_some()
        })
    };
    let key = |step: &Step| (step.valid, step.interval_start);
    let components = match measure {
        Measure::Wind => Some((Component::WindEastward, Component::WindNorthward)),
        Measure::Current => Some((Component::CurrentEastward, Component::CurrentNorthward)),
        _ => None,
    };
    let mut times: Vec<At<'_>> = if let Some((east, north)) = components {
        let mut north: Vec<&Step> = covering(north).collect();
        north.sort_by_key(|step| key(step));
        covering(east)
            .filter_map(|east| {
                let from = north.partition_point(|step| key(step) < key(east));
                let north = north
                    .get(from..)?
                    .iter()
                    .take_while(|step| key(step) == key(east))
                    .find(|step| step.grid == east.grid)?;
                Some(At {
                    first: east,
                    north: Some(north),
                })
            })
            .collect()
    } else {
        return times_of_component(steps, Component::Scalar(measure), position);
    };
    ordered(&mut times);
    times
}

/// The same of one component alone.
fn times_of_component(steps: &[Step], component: Component, position: Position) -> Vec<At<'_>> {
    let mut times: Vec<At<'_>> = steps
        .iter()
        .filter(|step| step.component == component && step.grid.stencil(position).is_some())
        .map(|first| At { first, north: None })
        .collect();
    ordered(&mut times);
    times
}

/// In order of time, and of each time the one that answers.
fn ordered(times: &mut Vec<At<'_>>) {
    let key = |step: &Step| (step.valid, step.interval_start);
    let size = |grid: Grid| grid.latitude_step * grid.longitude_step;
    times.sort_by(|a, b| {
        key(a.first)
            .cmp(&key(b.first))
            .then_with(|| size(a.first.grid).total_cmp(&size(b.first.grid)))
            .then_with(|| b.first.field.cmp(&a.first.field))
    });
    times.dedup_by_key(|at| key(at.first));
}

/// The type of precipitation at the nearest point and time (SPEC-0355, "Sampling"): the
/// dataset's own, else its flags put together; `None` when it has neither there.
fn precipitation_type<V: Values>(
    steps: &[Step],
    held: &[Component],
    values: &mut V,
    position: Position,
    time: i64,
) -> Result<Option<Sampled>, V::Error> {
    let of = |component: Component| {
        if held.contains(&component) {
            times_of_component(steps, component, position)
        } else {
            Vec::new()
        }
    };
    let mut fields = vec![of(Component::Scalar(Measure::PrecipitationType))];
    let flagged = fields.iter().all(Vec::is_empty);
    if flagged {
        fields = [
            Component::RainFlag,
            Component::FreezingRainFlag,
            Component::IcePelletsFlag,
            Component::SnowFlag,
        ]
        .map(of)
        .into();
    }
    if fields.iter().all(Vec::is_empty) {
        return Ok(None);
    }
    let mut sampled = Sampled {
        measure: Measure::PrecipitationType,
        quality: ForecastQuality::Missing,
        amount: None,
    };
    // The time of the fields nearest to the one asked, the later of two as near.
    let times = fields.iter().flatten().map(|at| at.first.valid);
    let first = times.clone().min();
    let last = times.clone().max();
    let Some(nearest) = times.min_by_key(|&valid| (valid.abs_diff(time), std::cmp::Reverse(valid)))
    else {
        return Ok(Some(sampled));
    };
    if first.is_some_and(|first| time < first) || last.is_some_and(|last| time > last) {
        sampled.quality = ForecastQuality::BeyondHorizon;
        return Ok(Some(sampled));
    }
    let mut found = Vec::with_capacity(fields.len());
    let mut exact = nearest == time;
    for field in &fields {
        let Some(at) = field.iter().find(|at| at.first.valid == nearest) else {
            return Ok(Some(sampled));
        };
        let Some(stencil) = at.first.grid.stencil(position) else {
            return Ok(Some(sampled));
        };
        let Some(&(row, column, _)) = stencil.points.get(stencil.nearest) else {
            return Ok(Some(sampled));
        };
        let Some(value) = values.value(at.first.field, row, column)? else {
            return Ok(Some(sampled));
        };
        exact &= stencil.on_point;
        found.push(value);
    }
    let kind = match *found.as_slice() {
        // Packing leaves a code a little off its number.
        [code] => PrecipitationType::ALL
            .into_iter()
            .zip(0_u8..)
            .find(|&(_, place)| (code - f64::from(place)).abs() < 0.5)
            .map(|(kind, _)| kind),
        [rain, freezing, pellets, snow] => Some(together(
            rain >= 0.5,
            freezing >= 0.5,
            pellets >= 0.5,
            snow >= 0.5,
        )),
        _ => None,
    };
    if let Some(kind) = kind {
        sampled.amount = Some(Amount::Precipitation(kind));
        sampled.quality = if exact {
            ForecastQuality::Exact
        } else {
            ForecastQuality::Interpolated
        };
    }
    Ok(Some(sampled))
}

fn together(rain: bool, freezing: bool, pellets: bool, snow: bool) -> PrecipitationType {
    match (rain, pellets, snow) {
        _ if freezing => PrecipitationType::FreezingRain,
        (false, false, false) => PrecipitationType::None,
        (true, false, false) => PrecipitationType::Rain,
        (false, true, false) => PrecipitationType::IcePellets,
        (false, false, true) => PrecipitationType::Snow,
        _ => PrecipitationType::Mixed,
    }
}

/// The part of a total after the latest earlier one of the same start.
struct Period<'a> {
    from: i64,
    to: i64,
    total: At<'a>,
    before: Option<At<'a>>,
}

/// The mean rate of the period of a dataset's totals that holds the time (SPEC-0305, "Sampling");
/// `None` when no total covers the place.
fn from_totals<V: Values>(
    steps: &[Step],
    values: &mut V,
    position: Position,
    time: i64,
) -> Result<Option<Sampled>, V::Error> {
    let mut totals: Vec<&Step> = steps
        .iter()
        .filter(|step| {
            step.component == Component::PrecipitationTotal && step.grid.stencil(position).is_some()
        })
        .collect();
    // A total is only taken from one of the same grid: by grid, start and end, and of several
    // the one kept last first.
    let size = |grid: Grid| grid.latitude_step * grid.longitude_step;
    let place = |grid: Grid| {
        let angles = [
            grid.south,
            grid.west,
            grid.latitude_step,
            grid.longitude_step,
        ];
        (angles.map(f64::to_bits), grid.rows, grid.columns)
    };
    totals.sort_by_key(|step| {
        let of = (step.interval_start, step.valid);
        (place(step.grid), of, std::cmp::Reverse(step.field))
    });
    totals.dedup_by_key(|step| (place(step.grid), step.interval_start, step.valid));
    let mut periods = Vec::new();
    let mut earlier: Option<&Step> = None;
    for total in totals {
        let Some(start) = total.interval_start else {
            continue;
        };
        let before = earlier
            .filter(|before| before.interval_start == Some(start) && before.grid == total.grid);
        earlier = Some(total);
        let from = before.map_or(start, |before| before.valid);
        if from < total.valid {
            let at = |first| At { first, north: None };
            periods.push(Period {
                from,
                to: total.valid,
                total: at(total),
                before: before.map(at),
            });
        }
    }
    if periods.is_empty() {
        return Ok(None);
    }
    // Where two periods meet, the one that ends there; of periods over one another, the shortest,
    // and of equal ones that of the finest grid and then the one kept last.
    let held = periods
        .iter()
        .filter(|period| period.from <= time && time <= period.to)
        .min_by(|a, b| {
            let key = |period: &Period<'_>| {
                let length = period.to.saturating_sub(period.from);
                (period.from == time, length, period.to)
            };
            key(a)
                .cmp(&key(b))
                .then_with(|| size(a.total.first.grid).total_cmp(&size(b.total.first.grid)))
                .then_with(|| b.total.first.field.cmp(&a.total.first.field))
        });
    let mut sampled = Sampled {
        measure: Measure::Precipitation,
        quality: ForecastQuality::Missing,
        amount: None,
    };
    let Some(period) = held else {
        let first = periods.iter().map(|period| period.from).min();
        let last = periods.iter().map(|period| period.to).max();
        if first.is_some_and(|first| time < first) || last.is_some_and(|last| time > last) {
            sampled.quality = ForecastQuality::BeyondHorizon;
        }
        return Ok(Some(sampled));
    };
    let Some((total, on_point)) = in_space(period.total, Kind::Number, values, position)? else {
        return Ok(Some(sampled));
    };
    let before = match period.before {
        None => 0.0,
        Some(before) => match in_space(before, Kind::Number, values, position)? {
            Some((before, _)) => before[0],
            None => return Ok(Some(sampled)),
        },
    };
    // Times are far nearer to each other than 2^52 ms.
    #[allow(clippy::cast_precision_loss)]
    let seconds = period.to.saturating_sub(period.from) as f64 / 1_000.0;
    // A total can be packed a little under the one before it.
    sampled.amount = Some(Amount::Number(((total[0] - before) / seconds).max(0.0)));
    sampled.quality = if on_point {
        ForecastQuality::Exact
    } else {
        ForecastQuality::Interpolated
    };
    Ok(Some(sampled))
}

enum Chosen<'a> {
    /// Before the first time or after the last.
    Outside,
    /// Within them, where no step applies.
    Gap,
    One(At<'a>),
    /// Two steps around the time, and how far it is from the first toward the second.
    Between(At<'a>, At<'a>, f64),
}

/// The step at the time itself, else the shortest interval that holds it, else the steps around it.
fn choose<'a>(times: &[At<'a>], time: i64) -> Chosen<'a> {
    let instant = |at: &&At<'_>| at.first.interval_start.is_none();
    if let Some(at) = times
        .iter()
        .filter(instant)
        .find(|at| at.first.valid == time)
    {
        return Chosen::One(*at);
    }
    let holding = times
        .iter()
        .filter_map(|at| Some((at.first.interval_start?, at)))
        .filter(|(start, at)| *start <= time && time <= at.first.valid)
        .min_by_key(|(start, at)| (at.first.valid.saturating_sub(*start), at.first.valid));
    if let Some((_, at)) = holding {
        return Chosen::One(*at);
    }
    let instants = times.iter().filter(instant);
    let before = instants
        .clone()
        .filter(|at| at.first.valid < time)
        .max_by_key(|at| at.first.valid);
    let after = instants
        .filter(|at| at.first.valid > time)
        .min_by_key(|at| at.first.valid);
    if let (Some(before), Some(after)) = (before, after) {
        // Times are far nearer to each other than 2^52 ms.
        #[allow(clippy::cast_precision_loss)]
        let part = time.saturating_sub(before.first.valid) as f64
            / after.first.valid.saturating_sub(before.first.valid) as f64;
        return Chosen::Between(*before, *after, part);
    }
    let start = times
        .iter()
        .map(|at| at.first.interval_start.unwrap_or(at.first.valid))
        .min();
    let end = times.iter().map(|at| at.first.valid).max();
    if start.is_some_and(|start| time >= start) && end.is_some_and(|end| time <= end) {
        Chosen::Gap
    } else {
        Chosen::Outside
    }
}

/// The value of one step at the place, and whether it is on a grid point; `None` where the step
/// has no value there.
fn in_space<V: Values>(
    at: At<'_>,
    kind: Kind,
    values: &mut V,
    position: Position,
) -> Result<Option<([f64; 2], bool)>, V::Error> {
    let Some(stencil) = at.first.grid.stencil(position) else {
        return Ok(None);
    };
    let (mut sum, mut total) = ([0.0; 2], 0.0);
    for (index, &(row, column, weight)) in stencil.points.iter().enumerate() {
        if weight == 0.0 {
            continue;
        }
        let first = values.value(at.first.field, row, column)?;
        let point = match (kind, at.north) {
            (Kind::Wind | Kind::Current, Some(north)) => {
                let second = values.value(north.field, row, column)?;
                first.zip(second).map(|(u, v)| [u, v])
            }
            (Kind::Direction, _) => first.map(|angle| [angle.sin(), angle.cos()]),
            _ => first.map(|value| [value, 0.0]),
        };
        match point {
            Some(point) => {
                sum[0] += weight * point[0];
                sum[1] += weight * point[1];
                total += weight;
            }
            None if index == stencil.nearest => return Ok(None),
            None => {}
        }
    }
    if total <= 0.0 {
        return Ok(None);
    }
    let mut value = [sum[0] / total, sum[1] / total];
    if kind == Kind::Direction {
        // Each step counts alike in time, however much its points differ.
        let length = value[0].hypot(value[1]);
        if length <= 1e-6 {
            return Ok(None);
        }
        value = [value[0] / length, value[1] / length];
    }
    Ok(Some((value, stencil.on_point)))
}

#[cfg(test)]
mod tests;
