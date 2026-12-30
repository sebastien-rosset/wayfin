//! Limits the crew sets on live values (SPEC-0110): what a client reads of them, and how it changes
//! them.

use std::time::Duration;

use crate::Priority;

/// What is past the limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LimitBound {
    /// Less than this is past.
    Below(f64),
    /// More than this is past.
    Above(f64),
    /// A fall of more than `by` from the highest value of the last `over` is past.
    Falls {
        /// In the value's SI unit.
        by: f64,
        /// In whole seconds, 60 to 21 600.
        over: Duration,
    },
    /// A rise of more than `by` from the lowest value of the last `over` is past.
    Rises {
        /// In the value's SI unit.
        by: f64,
        /// In whole seconds, 60 to 21 600.
        over: Duration,
    },
    /// An angle outside the arc that goes clockwise from `from` to `to` is past; radians.
    Outside {
        /// Where the arc begins.
        from: f64,
        /// Where it ends.
        to: f64,
    },
}

/// One limit, as its document says.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitSetting {
    /// The name of its document.
    pub name: String,
    /// A number of the own vessel, such as `environment.depth.belowKeel`.
    pub path: String,
    /// The limit, in the value's SI unit.
    pub bound: LimitBound,
    /// How urgent: alarm, warning or caution.
    pub priority: Priority,
    /// How long past it before the alert, in whole seconds up to 600.
    pub delay: Duration,
    /// How far back over it ends the alert, in the value's unit. `None` when a limit is set is the
    /// default for its value; a limit that is read says which.
    pub margin: Option<f64>,
    /// Whether the absolute value is compared.
    pub magnitude: bool,
}

/// Why nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LimitRefused {
    /// What is wrong with the limit, each as `field: why`.
    Invalid(Vec<String>),
    /// There is no document of this name.
    NoLimit,
    /// There are 64 documents, which is as many as run.
    TooMany,
    /// The document could not be written or deleted; the text says why.
    NotWritten(String),
    /// The engine has stopped.
    EngineStopped,
}

/// The operations of the *safety* group (ADR-0003) on the limits. A client that holds only
/// [`crate::Engine`] has none:
///
/// ```compile_fail,E0599
/// use engine_api::{Engine, LimitControl};
///
/// fn remove(engine: &dyn Engine) {
///     let _ = engine.remove_limit("shallow");
/// }
/// ```
pub trait LimitControl {
    /// Writes the document of this limit and watches it at once.
    ///
    /// # Errors
    ///
    /// Why nothing was changed.
    fn set_limit(&self, limit: &LimitSetting) -> Result<(), LimitRefused>;

    /// Deletes the document of the limit of this name.
    ///
    /// # Errors
    ///
    /// Why nothing was changed.
    fn remove_limit(&self, name: &str) -> Result<(), LimitRefused>;
}
