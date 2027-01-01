//! Magnetic variation as a client asks for it (SPEC-0148): at any place and date, with no network
//! and no live input; and the fetching of a newer model (SPEC-0174).

use crate::{TimeRefused, When};
use std::fmt;

use geodesy::magnetic::{LegCourse, NoCourse, NoVariation, Variation};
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MagneticError {
    /// A time of the request names no instant (SPEC-0293).
    Time(TimeRefused),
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
            Self::Time(why) => return why.fmt(f),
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
    /// The model that answers for the date of a time, if there is one.
    ///
    /// # Errors
    ///
    /// When the time names no instant.
    fn model(&self, when: &When) -> Result<Option<MagneticModel>, MagneticError>;

    /// What is wrong with a model file of the data directory that is not used.
    fn problem(&self) -> Option<String>;

    /// The variation at a position at a time.
    fn variation(&self, position: Position, when: &When) -> Result<Variation, MagneticError>;

    /// The true and magnetic courses of a leg at a distance from its start at a time.
    fn course_at(
        &self,
        leg: &Leg,
        distance: Distance,
        when: &When,
    ) -> Result<LegCourse, MagneticError>;
}

/// Which of the published models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModelKind {
    /// The World Magnetic Model, of degree 12.
    #[default]
    Standard,
    /// The high resolution one, of degree 133.
    High,
}

/// What an update of a magnetic model did.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelUpdated {
    /// The published model is the one there: nothing was written.
    UpToDate,
    /// The published model was saved.
    Replaced {
        /// The model that was saved.
        saved: MagneticModel,
        /// The model that answers today: not the saved one before its epoch, or beside a finer
        /// one of the same epoch.
        today: MagneticModel,
    },
}

/// Why a magnetic model was not updated. The data directory and the model in force are unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelUpdateError {
    /// The published file could not be fetched, and why.
    Fetch(String),
    /// What came is not the model that was asked for, and why.
    Refused(String),
    /// The published model is older than what it would replace.
    Older,
    /// The file could not be saved, and why.
    NotSaved(String),
}

impl fmt::Display for ModelUpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fetch(why) => write!(f, "the magnetic model could not be fetched: {why}"),
            Self::Refused(why) => write!(f, "what was fetched is refused: {why}"),
            Self::Older => f.write_str("the published magnetic model is older than the one there"),
            Self::NotSaved(why) => write!(f, "the magnetic model could not be saved: {why}"),
        }
    }
}

impl std::error::Error for ModelUpdateError {}

/// Fetching a newer magnetic model: an operation of the **change** group (ADR-0003). Nothing is
/// fetched unless it is asked.
pub trait MagneticUpdate {
    /// Fetches the published model, checks it whole, saves it in the data directory and uses it.
    ///
    /// # Errors
    ///
    /// See [`ModelUpdateError`].
    fn update_magnetic_model(&self, kind: ModelKind) -> Result<ModelUpdated, ModelUpdateError>;
}
