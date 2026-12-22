//! Typed values for the first nine navigation PGNs (SPEC-0028). Stubs in the red phase.

use geodesy::{Angle, Position};

/// What a course or heading is measured against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectionReference {
    /// True north.
    True,
    /// Magnetic north.
    Magnetic,
}

/// What a wind angle is measured against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindReference {
    /// True wind, direction from north.
    TrueNorth,
    /// True wind, direction from magnetic north.
    MagneticNorth,
    /// Apparent wind, from the bow.
    Apparent,
    /// True wind, from the bow, boat referenced.
    TrueBoat,
    /// True wind, from the bow, water referenced.
    TrueWater,
}

/// How the speed through water is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaterSpeedType {
    /// Paddle wheel.
    PaddleWheel,
    /// Pitot tube.
    PitotTube,
    /// Doppler.
    Doppler,
    /// Correlation (ultrasound).
    Correlation,
    /// Electromagnetic.
    ElectroMagnetic,
}

/// PGN 129025.
#[derive(Debug, Clone, PartialEq)]
pub struct PositionRapid {
    /// The position, when both coordinates are known and in range.
    pub position: Option<Position>,
}

/// PGN 129026.
#[derive(Debug, Clone, PartialEq)]
pub struct CogSog {
    /// What the course is measured against.
    pub reference: Option<DirectionReference>,
    /// Course over ground in [0, 2π).
    pub course: Option<Angle>,
    /// Speed over ground, m/s.
    pub speed: Option<f64>,
}

/// PGN 127250.
#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    /// The heading in [0, 2π).
    pub heading: Option<Angle>,
    /// Compass deviation within [-π, π].
    pub deviation: Option<Angle>,
    /// Magnetic variation within [-π, π].
    pub variation: Option<Angle>,
    /// What the heading is measured against.
    pub reference: Option<DirectionReference>,
}

/// PGN 127251.
#[derive(Debug, Clone, PartialEq)]
pub struct RateOfTurn {
    /// Rad/s, positive to starboard.
    pub rate: Option<f64>,
}

/// PGN 127257.
#[derive(Debug, Clone, PartialEq)]
pub struct Attitude {
    /// Yaw within [-π, π].
    pub yaw: Option<Angle>,
    /// Pitch within [-π, π].
    pub pitch: Option<Angle>,
    /// Roll within [-π, π].
    pub roll: Option<Angle>,
}

/// PGN 127258.
#[derive(Debug, Clone, PartialEq)]
pub struct MagneticVariation {
    /// The database's code of where the variation comes from.
    pub source: Option<u8>,
    /// The variation within [-π, π].
    pub variation: Option<Angle>,
}

/// PGN 128259.
#[derive(Debug, Clone, PartialEq)]
pub struct Speed {
    /// Speed through water, m/s.
    pub through_water: Option<f64>,
    /// Speed over ground, m/s.
    pub over_ground: Option<f64>,
    /// How the speed through water is measured.
    pub water_speed_type: Option<WaterSpeedType>,
}

/// PGN 128267.
#[derive(Debug, Clone, PartialEq)]
pub struct WaterDepth {
    /// Depth below the transducer, metres.
    pub depth: Option<f64>,
    /// Transducer offset, metres: positive to the waterline, negative to the keel.
    pub offset: Option<f64>,
    /// The greatest depth the transducer measures, metres.
    pub range: Option<f64>,
}

/// PGN 130306.
#[derive(Debug, Clone, PartialEq)]
pub struct Wind {
    /// Wind speed, m/s.
    pub speed: Option<f64>,
    /// The angle in [0, 2π); absent when its reference is.
    pub angle: Option<Angle>,
    /// What the angle is measured against.
    pub reference: Option<WindReference>,
}

/// A typed message.
#[derive(Debug, Clone, PartialEq)]
pub enum Typed {
    /// PGN 129025.
    PositionRapid(PositionRapid),
    /// PGN 129026.
    CogSog(CogSog),
    /// PGN 127250.
    Heading(Heading),
    /// PGN 127251.
    RateOfTurn(RateOfTurn),
    /// PGN 127257.
    Attitude(Attitude),
    /// PGN 127258.
    MagneticVariation(MagneticVariation),
    /// PGN 128259.
    Speed(Speed),
    /// PGN 128267.
    WaterDepth(WaterDepth),
    /// PGN 130306.
    Wind(Wind),
}

/// Decodes a payload of one of the nine PGNs into typed values.
pub fn typed(_pgn: u32, _payload: &[u8]) -> Option<Typed> {
    None
}

#[cfg(test)]
mod tests;
