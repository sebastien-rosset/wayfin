//! Whether a value can be true, given what its source said before (SPEC-0370). A value that fails
//! is marked suspect and kept.

use engine_api::{Monotonic, Position, Quality, Value};

/// The fastest that anything aboard is believed to go: 100 kn in metres per second.
const MAX_SPEED: f64 = 100.0 * 1852.0 / 3600.0;
/// How far two fixes may lie apart whatever the time between them, in metres.
const MARGIN: f64 = 100.0;
/// How many suspect positions in a row, consistent with each other, are a new truth.
const NEW_NORMAL: u8 = 5;
/// The mean radius of the Earth in metres.
const EARTH_RADIUS: f64 = 6_371_008.8;

/// What is checked of the values of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Check {
    Position,
    Speed,
}

impl Check {
    /// The check of a path, if it has one.
    pub(super) fn of(path: &str) -> Option<Self> {
        match path {
            "navigation.position" => Some(Self::Position),
            "navigation.speedOverGround" | "navigation.speedThroughWater" => Some(Self::Speed),
            _ => None,
        }
    }
}

/// What is remembered of one source of a key.
#[derive(Debug, Clone, Default)]
pub(super) struct History {
    good: Option<(Position, Monotonic)>,
    /// The latest suspect position, and how many consistent ones ran up to it.
    suspect: Option<(Position, Monotonic, u8)>,
}

impl History {
    /// The quality of a value that its source calls good.
    pub(super) fn judge(&mut self, check: Check, value: &Value, at: Monotonic) -> Quality {
        match (check, value) {
            (Check::Speed, Value::Number(speed)) if speed.abs() > MAX_SPEED => Quality::Suspect,
            (Check::Position, Value::Position(position)) => self.position(*position, at),
            _ => Quality::Good,
        }
    }

    fn position(&mut self, position: Position, at: Monotonic) -> Quality {
        let near = |from: (Position, Monotonic)| {
            let seconds = at.since(from.1).as_secs_f64();
            metres(from.0, position) <= MARGIN + MAX_SPEED * seconds
        };
        let accept = match (self.good, self.suspect) {
            (None, _) => true,
            (Some(good), _) if near(good) => true,
            (Some(_), Some((last, then, count))) if near((last, then)) => {
                let count = count.saturating_add(1);
                self.suspect = Some((position, at, count));
                count >= NEW_NORMAL
            }
            _ => {
                self.suspect = Some((position, at, 1));
                false
            }
        };
        if accept {
            self.good = Some((position, at));
            self.suspect = None;
            Quality::Good
        } else {
            Quality::Suspect
        }
    }
}

/// The distance between two positions in metres, close enough to judge a jump by: the
/// equirectangular estimate, taking the shorter way round in longitude.
fn metres(a: Position, b: Position) -> f64 {
    let lat_a = a.latitude_degrees().to_radians();
    let lat_b = b.latitude_degrees().to_radians();
    let mut east = b.longitude_degrees() - a.longitude_degrees();
    if east.abs() > 180.0 {
        east -= 360.0_f64.copysign(east);
    }
    let x = east.to_radians() * f64::midpoint(lat_a, lat_b).cos();
    let y = lat_b - lat_a;
    EARTH_RADIUS * x.hypot(y)
}
