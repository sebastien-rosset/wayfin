//! Unit-explicit newtypes for distances and angles.

/// A length in metres. Signed where the quantity is signed (cross-track and along-track).
#[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
pub struct Distance(f64);

impl Distance {
    /// Zero metres.
    pub const ZERO: Distance = Distance(0.0);

    /// A distance of `metres` metres.
    pub const fn from_metres(metres: f64) -> Self {
        Distance(metres)
    }

    /// The distance in metres.
    pub const fn metres(self) -> f64 {
        self.0
    }
}

/// An angle in radians. Azimuths and courses are clockwise from true north.
#[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
pub struct Angle(f64);

impl Angle {
    /// Zero radians (true north, for an azimuth).
    pub const ZERO: Angle = Angle(0.0);

    /// An angle of `radians` radians.
    pub const fn from_radians(radians: f64) -> Self {
        Angle(radians)
    }

    /// An angle of `degrees` degrees.
    pub fn from_degrees(degrees: f64) -> Self {
        Angle(degrees.to_radians())
    }

    /// The angle in radians.
    pub const fn radians(self) -> f64 {
        self.0
    }

    /// The angle in degrees.
    pub fn degrees(self) -> f64 {
        let radians = self.0;
        radians.to_degrees()
    }
}
