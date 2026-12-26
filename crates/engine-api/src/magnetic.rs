//! Magnetic variation as a client asks for it (SPEC-0148): at any place and date, with no network
//! and no live input.

use std::fmt;

use geodesy::magnetic::{Date, LegCourse, NoCourse, NoVariation, Variation};
use geodesy::{Distance, Leg, Position};

/// The model that answers.
#[derive(Debug, Clone, PartialEq)]
pub struct MagneticModel {
    /// The name its coefficient file gives it.
    pub name: String,
    /// The last year it holds for.
    pub valid_until: f64,
}

/// Why there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MagneticError {
    /// There is no model.
    NoModel,
    /// The model gives no variation there and then.
    NoVariation(NoVariation),
    /// The leg has no course there.
    NoCourse(NoCourse),
}

impl fmt::Display for MagneticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoModel => "there is no magnetic model",
            Self::NoVariation(NoVariation::BeforeEpoch) => "the date is before the model",
            Self::NoVariation(NoVariation::Blackout) => "a compass does not work there",
            Self::NoCourse(NoCourse::OffTheLeg) => "the distance is not on the leg",
            Self::NoCourse(NoCourse::NoLength) => "the leg has no length",
        })
    }
}

impl std::error::Error for MagneticError {}

/// Variation and magnetic courses, as the engine of a data directory gives them.
pub trait Magnetic {
    /// The model that answers for a date, if there is one.
    fn model(&self, date: Date) -> Option<MagneticModel>;

    /// What is wrong with a model file of the data directory that is not used.
    fn problem(&self) -> Option<&str>;

    /// The variation at a position on a date.
    fn variation(&self, position: Position, date: Date) -> Result<Variation, MagneticError>;

    /// The true and magnetic courses of a leg at a distance from its start on a date.
    fn course_at(
        &self,
        leg: &Leg,
        distance: Distance,
        date: Date,
    ) -> Result<LegCourse, MagneticError>;
}
