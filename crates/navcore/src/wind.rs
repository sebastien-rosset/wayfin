//! True wind computed from apparent wind (SPEC-0098), over the water and over the ground.

use crate::store::{Monotonic, Store};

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

/// The wind over the water from the apparent wind and the speed through water.
pub fn over_water(
    _apparent_angle: f64,
    _apparent_speed: f64,
    _through_water: f64,
) -> Option<WaterWind> {
    None
}

/// The wind over the ground. A boat with no course and next to no speed counts as not moving.
pub fn over_ground(
    _apparent_angle: f64,
    _apparent_speed: f64,
    _heading: f64,
    _course: Option<f64>,
    _speed_over_ground: f64,
) -> Option<GroundWind> {
    None
}

/// Computes both winds from the values the store has selected, as one more source of each path.
#[derive(Debug, Default)]
pub struct TrueWind {}

impl TrueWind {
    /// Reports what changed since the last call. Call it before the store's tick.
    pub fn update(&mut self, _store: &mut Store, _now: Monotonic) {}
}

#[cfg(test)]
mod tests;
