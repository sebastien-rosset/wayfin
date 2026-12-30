//! What a track point says about how good its position was (SPEC-0179).

use std::fmt::Write as _;

use engine_api::{Measured, Value};

use super::point_values::PointValues;

/// The paths that [`PointFix::of`] reads.
pub const PATHS: [&str; 11] = [
    ALTITUDE, VARIATION, SEPARATION, METHOD, DIMENSION, SATELLITES, HDOP, VDOP, PDOP, AGE, STATION,
];

const ALTITUDE: &str = "navigation.gnss.antennaAltitude";
const VARIATION: &str = "navigation.magneticVariation";
const SEPARATION: &str = "navigation.gnss.geoidalSeparation";
const METHOD: &str = "navigation.gnss.methodQuality";
const DIMENSION: &str = "navigation.gnss.fixDimension";
const SATELLITES: &str = "navigation.gnss.satellites";
const HDOP: &str = "navigation.gnss.horizontalDilution";
const VDOP: &str = "navigation.gnss.verticalDilution";
const PDOP: &str = "navigation.gnss.positionDilution";
const AGE: &str = "navigation.gnss.differentialAge";
const STATION: &str = "navigation.gnss.differentialReference";

/// The largest differential station of GPX.
const LAST_STATION: f64 = 1023.0;

/// The elements of one track point, each only if GPX can hold it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PointFix {
    altitude: Option<f64>,
    /// Degrees from 0 up to 360.
    variation: Option<f64>,
    separation: Option<f64>,
    fix: Option<&'static str>,
    satellites: Option<f64>,
    hdop: Option<f64>,
    vdop: Option<f64>,
    pdop: Option<f64>,
    age: Option<f64>,
    station: Option<f64>,
    more: PointValues,
}

impl PointFix {
    /// What the values of one moment say; only those that the boat's values came from.
    #[must_use]
    pub fn of(values: &[Measured]) -> Self {
        let selected = |path: &str| {
            values
                .iter()
                .find(|v| v.selected && v.path.as_str() == path)
                .map(|v| &v.value)
        };
        let number = |path| match selected(path) {
            Some(Value::Number(number)) if number.is_finite() => Some(*number),
            _ => None,
        };
        let word = |path| match selected(path) {
            Some(Value::Code(word)) => Some(word.as_ref()),
            _ => None,
        };
        let count = |path| number(path).filter(|n| *n >= 0.0 && n.fract() == 0.0);
        let fix = word(METHOD).and_then(|method| match method {
            "no GPS" => Some("none"),
            "DGNSS fix" | "RTK fixed integer" | "RTK float" => Some("dgps"),
            "Precise GNSS" => Some("pps"),
            "GNSS Fix" => match word(DIMENSION) {
                Some("2D") => Some("2d"),
                Some("3D") => Some("3d"),
                _ => None,
            },
            _ => None,
        });
        // A variation a hair west of north rounds to 360, which is north.
        let variation = number(VARIATION)
            .map(|radians| radians.to_degrees().rem_euclid(360.0))
            .filter(|degrees| degrees.is_finite())
            .map(|degrees| if degrees < 360.0 { degrees } else { 0.0 });
        Self {
            altitude: number(ALTITUDE),
            variation,
            separation: number(SEPARATION),
            fix,
            satellites: count(SATELLITES),
            hdop: number(HDOP),
            vdop: number(VDOP),
            pdop: number(PDOP),
            age: number(AGE),
            station: count(STATION).filter(|n| *n <= LAST_STATION),
            more: PointValues::of(values),
        }
    }

    /// The content of the point: these and its time, in the order of GPX 1.1.
    pub(super) fn write(&self, time: Option<&str>, out: &mut String) {
        number(out, "ele", self.altitude);
        if let Some(time) = time {
            let _ = write!(out, "<time>{time}</time>");
        }
        number(out, "magvar", self.variation);
        number(out, "geoidheight", self.separation);
        if let Some(fix) = self.fix {
            let _ = write!(out, "<fix>{fix}</fix>");
        }
        number(out, "sat", self.satellites);
        number(out, "hdop", self.hdop);
        number(out, "vdop", self.vdop);
        number(out, "pdop", self.pdop);
        number(out, "ageofdgpsdata", self.age);
        number(out, "dgpsid", self.station);
        self.more.write(out);
    }
}

fn number(out: &mut String, name: &str, value: Option<f64>) {
    if let Some(value) = value {
        let _ = write!(out, "<{name}>{value}</{name}>");
    }
}
