//! The light on the ruler (SPEC-0312): where it is night, dawn, day and dusk.

use engine_api::SunEvents;

use super::DAY;

/// The longest span that is shaded.
pub const LONGEST: i64 = 10 * DAY;

/// How light a part of the ruler is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    /// The sun is more than 6° below the horizon.
    Night,
    /// From civil dawn to sunrise.
    Dawn,
    /// The sun is up.
    Day,
    /// From sunset to civil dusk.
    Dusk,
    /// A civil twilight that the ruler does not say to be dawn or dusk.
    Twilight,
}

/// A part of the ruler in one light.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shade {
    /// Its light.
    pub light: Light,
    /// Where it begins, in the ruler's pixels.
    pub from: f64,
    /// Where it ends.
    pub to: f64,
    /// What is written in it; empty where there is no room.
    pub name: &'static str,
}

/// The shades of a ruler from `first` to `last`, `width` pixels wide. `events` are the light at
/// some time not after `first` and its changes from then to `last` at least.
#[must_use]
pub fn shades(_events: &SunEvents, _first: i64, _last: i64, _width: f64) -> Vec<Shade> {
    Vec::new()
}

#[cfg(test)]
mod tests;
