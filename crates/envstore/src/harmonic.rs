//! Tide heights and streams from harmonic constants (SPEC-0255).

/// The mean level or flow of a station and its constituents.
#[derive(Debug, Clone, PartialEq)]
pub struct Harmonics {
    mean: f64,
}

impl Harmonics {
    #[must_use]
    pub fn new(mean: f64) -> Self {
        Self { mean }
    }

    pub fn add(&mut self, _name: &str, _amplitude: f64, _phase: f64) -> bool {
        false
    }

    #[must_use]
    pub fn at(&self, _time: i64) -> f64 {
        self.mean
    }
}

/// Degrees an hour.
#[must_use]
pub fn speed(_name: &str) -> Option<f64> {
    None
}
