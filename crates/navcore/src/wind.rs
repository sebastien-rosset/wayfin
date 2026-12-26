//! True wind computed from apparent wind (SPEC-0098), over the water and over the ground.

use std::f64::consts::{PI, TAU};

use crate::store::Report;
use crate::store::Store;
use engine_api::{
    Basis, Content, Context, Key, Monotonic, Path, Quality, SourceId, Statement, StatementOrigin,
    Value,
};

/// The source of the computed wind over the water.
pub const WATER_SOURCE: &str = "derived:true-wind-water";
/// The source of the computed wind over the ground.
pub const GROUND_SOURCE: &str = "derived:true-wind-ground";

/// The true wind over the water.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterWind {
    /// Metres per second.
    pub speed: f64,
    /// Off the bow, positive to starboard, in (-π, π].
    pub angle: f64,
}

/// The true wind over the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundWind {
    /// Metres per second.
    pub speed: f64,
    /// Where it comes from, from true north, in [0, 2π).
    pub direction: f64,
    /// Off the bow, positive to starboard, in (-π, π].
    pub angle: f64,
}

/// The SOG under which a boat with no course counts as not moving, in metres per second.
const STILL: f64 = 0.25;

/// An angle from (-π, π] of the vector that points `x` ahead and `y` to the right.
fn bearing(y: f64, x: f64) -> f64 {
    let angle = y.atan2(x);
    if angle <= -PI { PI } else { angle }
}

/// The wind over the water from the apparent wind and the speed through water. Leeway is not
/// corrected. `None` when the result is not a finite number.
pub fn over_water(
    apparent_angle: f64,
    apparent_speed: f64,
    through_water: f64,
) -> Option<WaterWind> {
    let x = apparent_speed * apparent_angle.cos() - through_water;
    let y = apparent_speed * apparent_angle.sin();
    let (speed, angle) = (x.hypot(y), bearing(y, x));
    (speed.is_finite() && angle.is_finite()).then_some(WaterWind { speed, angle })
}

/// The wind over the ground. A boat with no course and next to no speed counts as not moving.
/// `None` when a moving boat has no course, or the result is not a finite number.
pub fn over_ground(
    apparent_angle: f64,
    apparent_speed: f64,
    heading: f64,
    course: Option<f64>,
    speed_over_ground: f64,
) -> Option<GroundWind> {
    let (course, over) = match course {
        Some(course) => (course, speed_over_ground),
        None if speed_over_ground.abs() < STILL => (0.0, 0.0),
        None => return None,
    };
    let from = heading + apparent_angle;
    let north = apparent_speed * from.cos() - over * course.cos();
    let east = apparent_speed * from.sin() - over * course.sin();
    let speed = north.hypot(east);
    let mut direction = bearing(east, north).rem_euclid(TAU);
    if direction >= TAU {
        direction = 0.0;
    }
    let off = (direction - heading).rem_euclid(TAU);
    let angle = if off > PI { off - TAU } else { off };
    (speed.is_finite() && direction.is_finite() && angle.is_finite()).then_some(GroundWind {
        speed,
        direction,
        angle,
    })
}

/// A value that can be computed from: its number and when it was received.
#[derive(Debug, Clone, Copy)]
struct Input {
    value: f64,
    received: Monotonic,
}

/// The selected value of an own path, if it is fresh, good and not itself computed. The variation
/// from the magnetic model counts too: its inputs are only the position and the date (SPEC-0148).
fn input(store: &Store, path: &str, now: Monotonic) -> Option<Input> {
    let reading = store.current(&Key::own(path).ok()?, now)?;
    match reading.value {
        Value::Number(value)
            if reading.quality == Quality::Good
                && (reading.source.as_str() == crate::variation::SOURCE
                    || !reading.source.as_str().starts_with("derived:")) =>
        {
            Some(Input {
                value,
                received: reading.received,
            })
        }
        _ => None,
    }
}

/// The oldest of the times of some inputs.
fn oldest(inputs: &[Input]) -> Monotonic {
    inputs
        .iter()
        .map(|input| input.received)
        .min()
        .unwrap_or(Monotonic::ZERO)
}

/// What one computed wind last told the store.
#[derive(Debug)]
pub(crate) struct Output {
    /// The time of the last value.
    stamp: Monotonic,
    /// The last values, while the source has valid data.
    values: Option<Vec<f64>>,
}

impl Output {
    /// Reports `computed` (the time of the oldest input, and a value for each path) if it is news, or
    /// that there is no valid data if there was some. A time before the last one (an input moved to a
    /// source whose value is older) counts as nothing computed: the store would not take it.
    pub(crate) fn report(
        &mut self,
        store: &mut Store,
        source: &str,
        paths: &[&str],
        computed: Option<(Monotonic, Vec<f64>)>,
    ) {
        let computed = computed.filter(|&(stamp, _)| stamp >= self.stamp);
        let reports: Vec<Report> = match &computed {
            Some((stamp, values)) => {
                if *stamp == self.stamp && self.values.as_ref() == Some(values) {
                    return;
                }
                values
                    .iter()
                    .map(|&value| Report::good(Value::Number(value)))
                    .collect()
            }
            None if self.values.is_some() => vec![Report::NoValidData; paths.len()],
            None => return,
        };
        if let Some((stamp, _)) = computed {
            self.stamp = stamp;
        }
        let source = SourceId::new(source);
        let mut statements = Vec::with_capacity(paths.len());
        for (path, report) in paths.iter().zip(reports) {
            let Ok(path) = Path::new(path) else {
                continue;
            };
            let content = match report {
                Report::Value { value, quality } => Content::Value {
                    path,
                    value,
                    quality,
                },
                Report::NoValidData => Content::NoValidData { path },
            };
            statements.push(Statement {
                subject: Context::SelfVessel,
                content,
                source: source.clone(),
                basis: Basis::Computed,
                valid: None,
            });
        }
        store.apply_group(self.stamp, StatementOrigin::Engine, statements);
        self.values = computed.map(|(_, values)| values);
    }
}

impl Default for Output {
    fn default() -> Self {
        Self {
            stamp: Monotonic::ZERO,
            values: None,
        }
    }
}

/// Computes both winds from the values the store has selected, as one more source of each path.
#[derive(Debug, Default)]
pub struct TrueWind {
    water: Output,
    ground: Output,
}

impl TrueWind {
    /// Reports what changed since the last call. Call it before the store's tick.
    pub fn update(&mut self, store: &mut Store, now: Monotonic) {
        let read = |path| input(store, path, now);
        let apparent =
            read("environment.wind.angleApparent").zip(read("environment.wind.speedApparent"));

        let water = apparent.zip(read("navigation.speedThroughWater")).and_then(
            |((angle, speed), through)| {
                let wind = over_water(angle.value, speed.value, through.value)?;
                Some((
                    oldest(&[angle, speed, through]),
                    vec![wind.angle, wind.speed],
                ))
            },
        );

        let heading = read("navigation.headingTrue").or_else(|| {
            let magnetic = read("navigation.headingMagnetic")?;
            let variation = read("navigation.magneticVariation")?;
            Some(Input {
                value: (magnetic.value + variation.value).rem_euclid(TAU),
                received: oldest(&[magnetic, variation]),
            })
        });
        let ground = apparent
            .zip(heading)
            .zip(read("navigation.speedOverGround"))
            .and_then(|(((angle, speed), heading), over)| {
                // A receiver that has stopped sends no course: the old one is not this speed's.
                let course = read("navigation.courseOverGroundTrue")
                    .filter(|course| over.value.abs() >= STILL || course.received >= over.received);
                let wind = over_ground(
                    angle.value,
                    speed.value,
                    heading.value,
                    course.map(|course| course.value),
                    over.value,
                )?;
                let mut inputs = vec![angle, speed, heading, over];
                inputs.extend(course);
                Some((
                    oldest(&inputs),
                    vec![wind.direction, wind.speed, wind.angle],
                ))
            });

        self.water.report(
            store,
            WATER_SOURCE,
            &[
                "environment.wind.angleTrueWater",
                "environment.wind.speedTrue",
            ],
            water,
        );
        self.ground.report(
            store,
            GROUND_SOURCE,
            &[
                "environment.wind.directionTrue",
                "environment.wind.speedOverGround",
                "environment.wind.angleTrueGround",
            ],
            ground,
        );
    }
}

#[cfg(test)]
mod tests;
