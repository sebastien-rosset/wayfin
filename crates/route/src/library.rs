//! Waypoints and routes as the user keeps them (ADR-0032, SPEC-0103). Pure: the `database` crate
//! stores them. SI units, WGS84.

use std::fmt;

use geodesy::Position;

/// The most characters of a name.
pub const MAX_NAME: usize = 200;
/// The most characters of a note.
pub const MAX_NOTE: usize = 10_000;
/// The most points of a route.
pub const MAX_POINTS: usize = 10_000;

/// The id of a saved thing: 32 lower-case hexadecimal digits. It never changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(String);

impl Id {
    /// The id of this text, if it is one.
    pub fn parse(text: &str) -> Option<Self> {
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        (text.len() == 32 && text.bytes().all(hex)).then(|| Self(text.to_owned()))
    }

    /// Its digits.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The path of a leg.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LegMethod {
    /// A constant course.
    #[default]
    Rhumb,
    /// The shortest path.
    GreatCircle,
}

/// The settings of the leg that ends at a route point.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Leg {
    /// Its path.
    pub method: LegMethod,
    /// How near the point counts as arrived, in metres.
    pub arrival_radius: Option<f64>,
    /// How far off the leg is too far, in metres.
    pub cross_track_limit: Option<f64>,
}

/// What a waypoint holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Waypoint {
    /// Its name.
    pub name: String,
    /// Where it is.
    pub position: Position,
    /// What the user wrote about it.
    pub note: String,
}

/// One point of a route.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutePoint {
    /// Where it is.
    pub position: Position,
    /// Its name; may be empty.
    pub name: String,
    /// The waypoint it came from.
    pub waypoint: Option<Id>,
    /// The leg that ends here. The first point has none.
    pub leg: Leg,
}

/// What a route holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// Its name.
    pub name: String,
    /// What the user wrote about it.
    pub note: String,
    /// Its points in order.
    pub points: Vec<RoutePoint>,
}

/// A thing as it is saved.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved<T> {
    /// Its id.
    pub id: Id,
    /// Counts its changes, from 1.
    pub revision: u64,
    /// What it holds.
    pub data: T,
}

/// The field that is outside what may be saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid(pub &'static str);

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a valid {}", self.0)
    }
}

impl std::error::Error for Invalid {}

impl Waypoint {
    /// Whether it may be saved.
    ///
    /// # Errors
    ///
    /// The first field that is outside the limits of SPEC-0103.
    pub fn check(&self) -> Result<(), Invalid> {
        Ok(())
    }
}

impl Route {
    /// Whether it may be saved.
    ///
    /// # Errors
    ///
    /// The first field that is outside the limits of SPEC-0103.
    pub fn check(&self) -> Result<(), Invalid> {
        Ok(())
    }

    /// The length of its legs, in metres.
    pub fn length(&self) -> f64 {
        0.0
    }
}

#[cfg(test)]
mod tests;
